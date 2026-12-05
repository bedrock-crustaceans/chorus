use super::complete::{Analysis, Completions};
use crossbeam_channel::{Receiver, Sender, bounded, unbounded};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::{cursor, queue, terminal};
use indicatif::{ProgressDrawTarget, TermLike};
use std::collections::BTreeMap;
use std::io::{StdoutLock, Write, stdout};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

const PROMPT: &str = "\x1b[1;36m❯\x1b[0m ";
const ECHO_PROMPT: &str = "\x1b[90m❯\x1b[0m ";
const PROMPT_WIDTH: usize = 2;
const MAX_HISTORY: usize = 100;
const BAR_REFRESH_HZ: u8 = 10;
const STOP_WAIT: Duration = Duration::from_millis(200);

static SHOWN: AtomicBool = AtomicBool::new(false);
static NEXT_BAR: AtomicU64 = AtomicU64::new(0);

enum Request {
    Print(Vec<u8>),
    Reply(String),
    Completions(Completions),
    Bar(u64, BarEdit),
    CloseBar(u64),
    Refresh,
}

enum BarEdit {
    Up(usize),
    Down(usize),
    Line(String),
    Text(String),
    ClearLine,
}

#[derive(Default)]
struct Prompt {
    running: bool,
    visible: bool,
    completions: Option<Completions>,
    bars: BTreeMap<u64, Frame>,
    cycle: Option<Cycle>,
    line: Vec<char>,
    cursor: usize,
    history: Vec<String>,
    browsing: Option<usize>,
    draft: Vec<char>,
    pinned: usize,
    cursor_row: usize,
    panel: Vec<String>,
    scroll: usize,
}

struct Cycle {
    start: usize,
    candidates: Vec<String>,
    selected: Option<usize>,
}

pub enum Input {
    Line(String),
    Interrupt,
}

impl Prompt {
    fn shown(&self) -> bool {
        self.running && self.visible
    }

    fn apply(&mut self, request: Request, out: &mut impl Write) {
        match request {
            Request::Print(bytes) if self.shown() => {
                self.clear(out);
                for line in bytes.split_inclusive(|&byte| byte == b'\n') {
                    let _ = out.write_all(line.strip_suffix(b"\n").unwrap_or(line));
                    if line.ends_with(b"\n") {
                        let _ = out.write_all(b"\r\n");
                    }
                }
                self.draw(out);
            }
            Request::Print(bytes) => {
                let _ = out.write_all(&bytes);
            }
            Request::Reply(text) if self.shown() => {
                self.clear(out);
                self.panel.extend(text.lines().map(str::to_owned));
                self.draw(out);
            }
            Request::Reply(text) => {
                let _ = writeln!(out, "{text}");
            }
            Request::Completions(completions) => {
                self.completions = Some(completions);
                self.redraw(out);
            }
            Request::Bar(id, edit) => self.bars.entry(id).or_default().edit(edit),
            Request::CloseBar(id) => {
                self.bars.remove(&id);
                self.redraw(out);
            }
            Request::Refresh => self.redraw(out),
        }
    }

    fn clear(&mut self, out: &mut impl Write) {
        if !self.visible {
            return;
        }
        let up = self.pinned + self.cursor_row;
        if up > 0 {
            let _ = queue!(out, cursor::MoveUp(up as u16));
        }
        let _ = queue!(out, cursor::MoveToColumn(0), terminal::Clear(terminal::ClearType::FromCursorDown));
        self.pinned = 0;
        self.cursor_row = 0;
    }

    fn draw(&mut self, out: &mut impl Write) {
        if !self.visible {
            return;
        }
        let analysis = self.analysis();
        let mut pinned: Vec<String> = self.bars.values().flat_map(Frame::pinned).collect();
        pinned.extend(self.panel_view(pinned.len()));
        for line in &pinned {
            let _ = write!(out, "{line}\x1b[0m\r\n");
        }
        self.pinned = pinned.len();
        let line: String = self.line.iter().collect();
        let ghost = self.ghost(&analysis).unwrap_or_default();
        let _ = write!(out, "{PROMPT}{line}\x1b[90m{ghost}\x1b[0m");
        let width = terminal::size().map_or(80, |(width, _)| width as usize).max(1);
        let length = PROMPT_WIDTH + self.line.len() + ghost.chars().count();
        if length.is_multiple_of(width) {
            let _ = write!(out, "\r\n");
        }
        let target = PROMPT_WIDTH + self.cursor;
        let up = length / width - target / width;
        if up > 0 {
            let _ = queue!(out, cursor::MoveUp(up as u16));
        }
        let _ = queue!(out, cursor::MoveToColumn((target % width) as u16));
        self.cursor_row = target / width;
    }

    fn panel_view(&mut self, reserved: usize) -> Vec<String> {
        let (width, height) = terminal::size().map_or((80, 24), |(width, height)| (width as usize, height as usize));
        let lines: Vec<String> = self.panel.iter().flat_map(|line| wrap(line, width.saturating_sub(1).max(1))).collect();
        let room = height.saturating_sub(reserved + 2).max(2);
        if lines.len() <= room {
            self.scroll = 0;
            return lines;
        }
        let shown = room - 1;
        self.scroll = self.scroll.min(lines.len() - shown);
        let mut view = lines[self.scroll..self.scroll + shown].to_vec();
        view.push(format!(
            "\x1b[90m{}-{} of {} lines, pgup/pgdn to scroll, esc to dismiss\x1b[0m",
            self.scroll + 1,
            self.scroll + shown,
            lines.len()
        ));
        view
    }

    fn analysis(&self) -> Analysis {
        let before: String = self.line[..self.cursor].iter().collect();
        match self.completions.as_ref() {
            Some(completions) if !before.trim().is_empty() => completions.analyze(&before),
            _ => Analysis::default(),
        }
    }

    fn ghost(&self, analysis: &Analysis) -> Option<String> {
        let typed = self.cursor - analysis.start;
        if self.cursor != self.line.len() || typed == 0 {
            return None;
        }
        let candidate = analysis.candidates.iter().find(|candidate| candidate.chars().count() > typed)?;
        Some(candidate.chars().skip(typed).collect())
    }

    fn replace_token(&mut self, start: usize, text: &str, finish: bool) {
        self.line.splice(start..self.cursor, text.chars());
        self.cursor = start + text.chars().count();
        if finish && self.line.get(self.cursor) != Some(&' ') {
            self.line.insert(self.cursor, ' ');
        }
        if finish {
            self.cursor += 1;
        }
    }

    fn complete(&mut self, forward: bool) {
        if let Some(cycle) = &mut self.cycle {
            let count = cycle.candidates.len();
            let selected = match (cycle.selected, forward) {
                (None, true) => 0,
                (None, false) => count - 1,
                (Some(index), true) => (index + 1) % count,
                (Some(index), false) => (index + count - 1) % count,
            };
            cycle.selected = Some(selected);
            let (start, candidate) = (cycle.start, cycle.candidates[selected].clone());
            self.replace_token(start, &candidate, false);
            return;
        }
        let analysis = self.analysis();
        let typed = self.cursor - analysis.start;
        match analysis.candidates.as_slice() {
            [] => {}
            [only] => self.replace_token(analysis.start, only, true),
            many => {
                let common = common_prefix(many);
                if common.chars().count() > typed {
                    self.replace_token(analysis.start, &common, false);
                } else {
                    self.cycle = Some(Cycle {
                        start: analysis.start,
                        candidates: many.to_vec(),
                        selected: None,
                    });
                    self.complete(forward);
                }
            }
        }
    }

    fn redraw(&mut self, out: &mut impl Write) {
        self.clear(out);
        self.draw(out);
    }

    fn recall(&mut self, index: Option<usize>) {
        if self.browsing.is_none() {
            self.draft = self.line.clone();
        }
        self.browsing = index;
        self.line = match index {
            Some(index) => self.history[index].chars().collect(),
            None => std::mem::take(&mut self.draft),
        };
        self.cursor = self.line.len();
    }

    fn handle(&mut self, key: KeyEvent, out: &mut impl Write) -> Option<Input> {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        if !matches!(key.code, KeyCode::Tab | KeyCode::BackTab) {
            self.cycle = None;
        }
        match key.code {
            KeyCode::Char('c') if control => return Some(Input::Interrupt),
            KeyCode::Tab => self.complete(true),
            KeyCode::Esc => {
                self.panel.clear();
                self.scroll = 0;
            }
            KeyCode::PageUp => self.scroll = self.scroll.saturating_sub(terminal::size().map_or(10, |(_, height)| height as usize / 2)),
            KeyCode::PageDown => self.scroll += terminal::size().map_or(10, |(_, height)| height as usize / 2),
            KeyCode::BackTab => self.complete(false),
            KeyCode::Right if self.cursor == self.line.len() => {
                let analysis = self.analysis();
                if let Some(ghost) = self.ghost(&analysis) {
                    self.line.extend(ghost.chars());
                    self.cursor = self.line.len();
                }
            }
            KeyCode::Char('u') if control => {
                self.line.drain(..self.cursor);
                self.cursor = 0;
            }
            KeyCode::Char(char) if !control => {
                self.line.insert(self.cursor, char);
                self.cursor += 1;
            }
            KeyCode::Backspace if self.cursor > 0 => {
                self.cursor -= 1;
                self.line.remove(self.cursor);
            }
            KeyCode::Delete if self.cursor < self.line.len() => {
                self.line.remove(self.cursor);
            }
            KeyCode::Left => self.cursor = self.cursor.saturating_sub(1),
            KeyCode::Right => self.cursor = (self.cursor + 1).min(self.line.len()),
            KeyCode::Home => self.cursor = 0,
            KeyCode::End => self.cursor = self.line.len(),
            KeyCode::Up if !self.history.is_empty() => {
                let index = self.browsing.map_or(self.history.len() - 1, |index| index.saturating_sub(1));
                self.recall(Some(index));
            }
            KeyCode::Down if self.browsing.is_some() => {
                let next = self.browsing.map(|index| index + 1).filter(|&index| index < self.history.len());
                self.recall(next);
            }
            KeyCode::Enter => {
                let line: String = std::mem::take(&mut self.line).into_iter().collect();
                self.cursor = 0;
                self.browsing = None;
                self.draft.clear();
                self.clear(out);
                if !line.trim().is_empty() {
                    self.panel = vec![format!("{ECHO_PROMPT}\x1b[1m{}\x1b[0m", line.trim())];
                    self.scroll = 0;
                }
                self.draw(out);
                let line = line.trim().to_owned();
                if line.is_empty() {
                    return None;
                }
                if self.history.last() != Some(&line) {
                    self.history.push(line.clone());
                }
                if self.history.len() > MAX_HISTORY {
                    self.history.remove(0);
                }
                return Some(Input::Line(line));
            }
            _ => {}
        }
        self.redraw(out);
        None
    }
}

struct Console {
    requests: Sender<Request>,
    pending: Receiver<Request>,
    give: Sender<Prompt>,
    take: Receiver<Prompt>,
}

fn console() -> &'static Console {
    static CONSOLE: OnceLock<Console> = OnceLock::new();
    CONSOLE.get_or_init(|| {
        let (requests, pending) = unbounded();
        let (give, take) = bounded(1);
        let _ = give.send(Prompt::default());
        Console { requests, pending, give, take }
    })
}

impl Console {
    fn submit(&self, request: Request) {
        let _ = self.requests.send(request);
        self.serve(|_, _| ());
    }

    fn serve<R>(&self, work: impl FnOnce(&mut Prompt, &mut StdoutLock<'static>) -> R) -> Option<R> {
        let prompt = self.take.try_recv().ok()?;
        let mut held = Held { console: self, prompt: Some(prompt) };
        let prompt = held.prompt.as_mut()?;
        let mut out = stdout().lock();
        self.apply_pending(prompt, &mut out);
        let result = work(prompt, &mut out);
        let _ = out.flush();
        Some(result)
    }

    fn apply_pending(&self, prompt: &mut Prompt, out: &mut impl Write) {
        while let Ok(request) = self.pending.try_recv() {
            prompt.apply(request, out);
        }
    }

    fn give_back(&self, mut prompt: Prompt) {
        loop {
            let _ = self.give.send(prompt);
            if self.pending.is_empty() {
                return;
            }
            let Ok(next) = self.take.try_recv() else { return };
            prompt = next;
            let mut out = stdout().lock();
            self.apply_pending(&mut prompt, &mut out);
            let _ = out.flush();
        }
    }
}

struct Held<'a> {
    console: &'a Console,
    prompt: Option<Prompt>,
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        let Some(prompt) = self.prompt.take() else { return };
        if std::thread::panicking() {
            let _ = self.console.give.send(prompt);
        } else {
            self.console.give_back(prompt);
        }
    }
}

pub fn start(visible: bool) -> std::io::Result<()> {
    terminal::enable_raw_mode()?;
    let console = console();
    let Ok(prompt) = console.take.recv_timeout(STOP_WAIT) else { return Ok(()) };
    let mut held = Held { console, prompt: Some(prompt) };
    if let Some(prompt) = held.prompt.as_mut() {
        prompt.running = true;
        prompt.visible = visible;
        let mut out = stdout().lock();
        prompt.draw(&mut out);
        let _ = out.flush();
    }
    SHOWN.store(visible, Ordering::Release);
    Ok(())
}

pub fn stop() {
    SHOWN.store(false, Ordering::Release);
    let console = console();
    let Ok(prompt) = console.take.recv_timeout(STOP_WAIT) else {
        let _ = terminal::disable_raw_mode();
        return;
    };
    let mut held = Held { console, prompt: Some(prompt) };
    let Some(prompt) = held.prompt.as_mut().filter(|prompt| prompt.running) else { return };
    let mut out = stdout().lock();
    console.apply_pending(prompt, &mut out);
    prompt.clear(&mut out);
    prompt.running = false;
    prompt.visible = false;
    let _ = out.flush();
    let _ = terminal::disable_raw_mode();
}

pub fn read() -> Vec<Input> {
    console()
        .serve(|prompt, out| {
            let mut inputs = Vec::new();
            if !prompt.running {
                return inputs;
            }
            while event::poll(Duration::ZERO).unwrap_or(false) {
                match event::read() {
                    Ok(Event::Key(key)) if key.kind != KeyEventKind::Release => inputs.extend(prompt.handle(key, out)),
                    Ok(Event::Paste(text)) => {
                        for char in text.chars().filter(|char| !char.is_control()) {
                            prompt.line.insert(prompt.cursor, char);
                            prompt.cursor += 1;
                        }
                        prompt.redraw(out);
                    }
                    Ok(Event::Resize(..)) => prompt.redraw(out),
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
            inputs
        })
        .unwrap_or_default()
}

pub fn print(bytes: &[u8]) {
    console().submit(Request::Print(bytes.to_vec()));
}

pub fn set_completions(completions: Completions) {
    console().submit(Request::Completions(completions));
}

pub fn reply(text: &str) {
    console().submit(Request::Reply(text.to_owned()));
}

fn common_prefix(values: &[String]) -> String {
    let first: Vec<char> = values[0].chars().collect();
    let length = values[1..].iter().fold(first.len(), |length, value| {
        first.iter().zip(value.chars()).take(length).take_while(|(a, b)| a.eq_ignore_ascii_case(b)).count()
    });
    first[..length].iter().collect()
}

fn wrap(line: &str, width: usize) -> Vec<String> {
    let mut rows = vec![String::new()];
    let mut style = String::new();
    let mut used = 0;
    let mut chars = line.chars().peekable();
    while let Some(char) = chars.next() {
        if char == '\x1b' {
            let mut sequence = String::from(char);
            for next in chars.by_ref() {
                sequence.push(next);
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
            style = if sequence == "\x1b[0m" { String::new() } else { format!("{style}{sequence}") };
            rows.last_mut().expect("rows is never empty").push_str(&sequence);
            continue;
        }
        if used == width {
            rows.push(style.clone());
            used = 0;
        }
        rows.last_mut().expect("rows is never empty").push(char);
        used += 1;
    }
    rows
}

pub fn draw_target() -> ProgressDrawTarget {
    if !SHOWN.load(Ordering::Acquire) {
        return ProgressDrawTarget::hidden();
    }
    let id = NEXT_BAR.fetch_add(1, Ordering::Relaxed);
    ProgressDrawTarget::term_like_with_hz(Box::new(Capture(id)), BAR_REFRESH_HZ)
}

#[derive(Debug, Default)]
struct Frame {
    lines: Vec<String>,
    row: usize,
}

impl Frame {
    fn line(&mut self) -> &mut String {
        if self.lines.len() <= self.row {
            self.lines.resize(self.row + 1, String::new());
        }
        &mut self.lines[self.row]
    }

    fn edit(&mut self, edit: BarEdit) {
        match edit {
            BarEdit::Up(rows) => self.row = self.row.saturating_sub(rows),
            BarEdit::Down(rows) => self.row += rows,
            BarEdit::Line(text) => {
                self.line().push_str(&text);
                self.row += 1;
            }
            BarEdit::Text(text) => self.line().push_str(&text),
            BarEdit::ClearLine => self.line().clear(),
        }
    }

    fn pinned(&self) -> impl Iterator<Item = String> + '_ {
        let end = self.lines.iter().rposition(|line| !line.trim_end().is_empty()).map_or(0, |index| index + 1);
        self.lines[..end].iter().map(|line| line.trim_end().to_owned())
    }
}

#[derive(Debug)]
struct Capture(u64);

impl Capture {
    fn edit(&self, edit: BarEdit) -> std::io::Result<()> {
        console().submit(Request::Bar(self.0, edit));
        Ok(())
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        console().submit(Request::CloseBar(self.0));
    }
}

impl TermLike for Capture {
    fn width(&self) -> u16 {
        terminal::size().map_or(80, |(width, _)| width.saturating_sub(1))
    }

    fn move_cursor_up(&self, n: usize) -> std::io::Result<()> {
        self.edit(BarEdit::Up(n))
    }

    fn move_cursor_down(&self, n: usize) -> std::io::Result<()> {
        self.edit(BarEdit::Down(n))
    }

    fn move_cursor_right(&self, _: usize) -> std::io::Result<()> {
        Ok(())
    }

    fn move_cursor_left(&self, _: usize) -> std::io::Result<()> {
        Ok(())
    }

    fn write_line(&self, s: &str) -> std::io::Result<()> {
        self.edit(BarEdit::Line(s.replace('\r', "")))
    }

    fn write_str(&self, s: &str) -> std::io::Result<()> {
        self.edit(BarEdit::Text(s.replace('\r', "")))
    }

    fn clear_line(&self) -> std::io::Result<()> {
        self.edit(BarEdit::ClearLine)
    }

    fn flush(&self) -> std::io::Result<()> {
        console().submit(Request::Refresh);
        Ok(())
    }
}

#[derive(Default)]
pub struct ConsoleWriter(Vec<u8>);

impl Write for ConsoleWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for ConsoleWriter {
    fn drop(&mut self) {
        if !self.0.is_empty() {
            print(&self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_print_raw_until_shown_and_bars_pin_until_closed() {
        let mut prompt = Prompt::default();
        let mut out = Vec::new();
        prompt.apply(Request::Print(b"hello\n".to_vec()), &mut out);
        prompt.apply(Request::Reply(String::from("done")), &mut out);
        assert_eq!(out, b"hello\ndone\n");

        prompt.apply(Request::Bar(3, BarEdit::Line(String::from("progress  "))), &mut out);
        prompt.apply(Request::Bar(3, BarEdit::Line(String::new())), &mut out);
        prompt.apply(Request::Bar(1, BarEdit::Text(String::from("first"))), &mut out);
        let pinned: Vec<String> = prompt.bars.values().flat_map(Frame::pinned).collect();
        assert_eq!(pinned, ["first", "progress"]);
        prompt.apply(Request::CloseBar(1), &mut out);
        assert_eq!(prompt.bars.len(), 1);
    }
}
