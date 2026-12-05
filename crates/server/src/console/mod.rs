use std::io::IsTerminal;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};

pub mod complete;
pub mod prompt;

pub use prompt::{ConsoleWriter, print};

pub fn progress_bar(len: u64, template: &str) -> indicatif::ProgressBar {
    let bar = indicatif::ProgressBar::with_draw_target(Some(len), prompt::draw_target());
    if let Ok(style) = indicatif::ProgressStyle::with_template(template) {
        bar.set_style(style.progress_chars("━╸─"));
    }
    bar
}

#[cfg(unix)]
mod unix;
#[cfg(unix)]
use unix as platform;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
use windows as platform;

pub use platform::read_available;

static INTERRUPTED: LazyLock<Arc<AtomicBool>> = LazyLock::new(Arc::default);

pub use crate::logger::{ConsoleLog as ConsoleOutput, capture_layer};

pub fn interrupt() {
    if INTERRUPTED.swap(true, Ordering::SeqCst) {
        prompt::stop();
        std::process::exit(130);
    }
}

pub fn install_interrupt_handler() -> bool {
    use signal_hook::consts::{SIGINT, SIGTERM};
    use signal_hook::flag;
    [SIGINT, SIGTERM]
        .into_iter()
        .all(|signal| flag::register_conditional_shutdown(signal, 130, INTERRUPTED.clone()).is_ok() && flag::register(signal, INTERRUPTED.clone()).is_ok())
}

pub fn interrupted() -> bool {
    INTERRUPTED.load(Ordering::SeqCst)
}

pub fn shutdown() {
    prompt::stop();
}

pub fn banner(name: &str, details: &str) {
    let text = if std::io::stdout().is_terminal() {
        format!("\x1b[1;36m{name}\x1b[0m \x1b[90m{details}\x1b[0m\n")
    } else {
        format!("{name} {details}\n")
    };
    prompt::print(text.as_bytes());
}

pub fn reply(message: &str) {
    let text = if std::io::stdout().is_terminal() { to_ansi(message) } else { strip_formatting(message) };
    prompt::reply(&text);
}

fn ansi_code(code: char) -> Option<&'static str> {
    Some(match code {
        '0' => "\x1b[30m",
        '1' => "\x1b[34m",
        '2' => "\x1b[32m",
        '3' => "\x1b[36m",
        '4' => "\x1b[31m",
        '5' => "\x1b[35m",
        '6' => "\x1b[33m",
        '7' => "\x1b[37m",
        '8' => "\x1b[90m",
        '9' => "\x1b[94m",
        'a' => "\x1b[92m",
        'b' => "\x1b[96m",
        'c' => "\x1b[91m",
        'd' => "\x1b[95m",
        'e' => "\x1b[93m",
        'f' => "\x1b[97m",
        'g' => "\x1b[38;2;221;214;5m",
        'h' => "\x1b[38;2;227;212;209m",
        'i' => "\x1b[38;2;206;202;202m",
        'j' => "\x1b[38;2;68;58;59m",
        'm' => "\x1b[38;2;151;22;7m",
        'n' => "\x1b[38;2;180;104;77m",
        'p' => "\x1b[38;2;222;177;45m",
        'q' => "\x1b[38;2;71;160;54m",
        's' => "\x1b[38;2;44;186;168m",
        't' => "\x1b[38;2;33;73;123m",
        'u' => "\x1b[38;2;154;92;198m",
        'v' => "\x1b[38;2;235;113;20m",
        'l' => "\x1b[1m",
        'o' => "\x1b[3m",
        'r' => "\x1b[0m",
        _ => return None,
    })
}

fn to_ansi(message: &str) -> String {
    let mut out = String::with_capacity(message.len() + 16);
    let mut chars = message.chars();
    while let Some(char) = chars.next() {
        if char != '§' {
            out.push(char);
            continue;
        }
        let Some(code) = chars.next() else { break };
        if let Some(ansi) = ansi_code(code.to_ascii_lowercase()) {
            out.push_str(ansi);
        }
    }
    out.push_str("\x1b[0m");
    out
}

pub fn strip_formatting(message: &str) -> String {
    let mut stripped = String::with_capacity(message.len());
    let mut chars = message.chars();
    while let Some(char) = chars.next() {
        if char == '§' {
            chars.next();
        } else {
            stripped.push(char);
        }
    }
    stripped
}
