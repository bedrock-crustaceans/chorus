mod async_sink;

use crate::core::config::LogConfig;

use bedrock::protocol::ProtoVersion;
use bevy_ecs::prelude::Resource;
use bevy_ecs::system::Res;
use chrono::Local;
use std::sync::Mutex;

use tracing::level_filters::LevelFilter;
use tracing::{Event, Level, Subscriber};
use tracing_appender::rolling;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::layer::Layer;
use tracing_subscriber::registry::{LookupSpan, Registry};
use tracing_subscriber::{
    EnvFilter,
    fmt::{self, FmtContext, FormatEvent, FormatFields},
    layer::SubscriberExt,
};

fn plain_tag(tags: &str) -> String {
    if tags.is_empty() { String::new() } else { format!("{tags} ") }
}

struct PrettyFormatter {
    with_target: bool,
}

fn level_color(level: Level) -> &'static str {
    match level {
        Level::ERROR => "\x1b[1;31m",
        Level::WARN => "\x1b[1;33m",
        Level::INFO => "\x1b[1;32m",
        Level::DEBUG => "\x1b[1;35m",
        Level::TRACE => "\x1b[1;90m",
    }
}

impl<S, N> FormatEvent<S, N> for PrettyFormatter
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(&self, ctx: &FmtContext<'_, S, N>, mut writer: Writer<'_>, event: &Event<'_>) -> std::fmt::Result {
        let meta = event.metadata();
        let time = Local::now().format("%H:%M:%S");
        let level = *meta.level();
        let mut message = String::new();
        ctx.field_format().format_fields(Writer::new(&mut message), event)?;
        let tags: Vec<&str> = ctx.event_scope().map(|scope| scope.from_root().map(|span| span.name()).collect()).unwrap_or_default();
        let tags = tags.join(":");

        if writer.has_ansi_escapes() {
            let tag = if tags.is_empty() { String::new() } else { format!("\x1b[36m{tags}\x1b[0m ") };
            let tint = match level {
                Level::ERROR => "\x1b[31m",
                Level::WARN => "\x1b[33m",
                _ => "",
            };
            write!(writer, "\x1b[90m{time}\x1b[0m {}{level:>5}\x1b[0m {tag}{tint}{message}\x1b[0m", level_color(level))?;
        } else if self.with_target {
            write!(writer, "{time} {level} [{}] {}{message}", meta.target(), plain_tag(&tags))?;
        } else {
            write!(writer, "{time} {level} {}{message}", plain_tag(&tags))?;
        }

        writeln!(writer)
    }
}

fn env_filter(log: &LogConfig) -> EnvFilter {
    let filter = EnvFilter::builder()
        .with_default_directive(LevelFilter::INFO.into())
        .parse_lossy(log.level.clone())
        .add_directive("reqwest=warn".parse().unwrap())
        .add_directive("hyper=warn".parse().unwrap())
        .add_directive("h2=warn".parse().unwrap());
    #[cfg(feature = "profile")]
    let filter = filter.add_directive("bevy_ecs=warn".parse().unwrap());
    filter
}

pub fn setup_logger(log: Res<LogConfig>) {
    let (subscriber, guards) = build_subscriber(&log);
    if tracing::subscriber::set_global_default(subscriber).is_ok() {
        *GUARDS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(guards);
    }
    crate::console::banner(
        &format!("Chorus v{}", env!("CARGO_PKG_VERSION")),
        &format!("{} ({})", crate::network::BedrockProtocol::GAME_VERSION, crate::network::BedrockProtocol::PROTOCOL_VERSION),
    );
}

static GUARDS: Mutex<Option<LogGuards>> = Mutex::new(None);

pub struct LogGuards {
    console: async_sink::AsyncSink,
    file: Option<async_sink::AsyncSink>,
}

impl Drop for LogGuards {
    fn drop(&mut self) {
        self.console.flush();
        if let Some(file) = &self.file {
            file.flush();
        }
    }
}

pub fn flush() {
    GUARDS.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).take();
}

const CONSOLE_BUFFERED_LINES: usize = 8192;
const FILE_BUFFERED_LINES: usize = 8192;

fn build_subscriber(log: &LogConfig) -> (impl Subscriber + Send + Sync + 'static, LogGuards) {
    let console = async_sink::AsyncSink::spawn(CONSOLE_BUFFERED_LINES, crate::console::print);
    let console_layer = fmt::layer()
        .event_format(PrettyFormatter { with_target: false })
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stdout()))
        .with_writer(console.clone());
    #[cfg(feature = "profile")]
    let console_layer = console_layer.map_writer(|writer| crate::profiler::Timed::new(crate::profiler::LogSink::Console, writer));

    let mut file_sink = None;
    let file_layer = if log.to_file && std::fs::create_dir_all(&log.directory).is_ok() {
        let file_path = format!("{}.log", Local::now().format("%Y-%m-%d_%H-%M-%S"));

        let mut appender = rolling::never(log.directory.display().to_string(), file_path);

        let sink = async_sink::AsyncSink::spawn(FILE_BUFFERED_LINES, move |bytes| {
            let _ = std::io::Write::write_all(&mut appender, bytes);
        });
        file_sink = Some(sink.clone());
        #[cfg(feature = "profile")]
        let sink = crate::profiler::Timed::new(crate::profiler::LogSink::File, sink);
        Some(fmt::layer().with_writer(sink).with_ansi(false).event_format(PrettyFormatter { with_target: true }))
    } else {
        None
    };

    let registry = tracing_subscriber::registry()
        .with(console_layer.with_filter(env_filter(log)))
        .with(file_layer.map(|layer| layer.with_filter(env_filter(log))));
    #[cfg(feature = "profile")]
    let registry = registry.with(crate::profiler::layer());
    (registry, LogGuards { console, file: file_sink })
}

#[derive(Resource, Clone)]
pub struct ConsoleLog {
    sender: crossbeam_channel::Sender<String>,
    receiver: crossbeam_channel::Receiver<String>,
}

impl Default for ConsoleLog {
    fn default() -> Self {
        let (sender, receiver) = crossbeam_channel::unbounded();
        Self { sender, receiver }
    }
}

impl ConsoleLog {
    pub fn push(&self, line: String) {
        let _ = self.sender.send(line);
    }

    pub fn drain(&self) -> impl Iterator<Item = String> + '_ {
        self.receiver.try_iter()
    }
}

pub struct SinkWriter {
    sender: crossbeam_channel::Sender<String>,
    pending: String,
}

impl std::io::Write for SinkWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.pending.push_str(&String::from_utf8_lossy(buf));
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for SinkWriter {
    fn drop(&mut self) {
        if !self.pending.is_empty() {
            let _ = self.sender.send(std::mem::take(&mut self.pending));
        }
    }
}

impl<'a> MakeWriter<'a> for ConsoleLog {
    type Writer = SinkWriter;

    fn make_writer(&'a self) -> Self::Writer {
        SinkWriter {
            sender: self.sender.clone(),
            pending: String::new(),
        }
    }
}

pub fn capture_layer(app: &mut bevy_app::App) -> Option<Box<dyn Layer<Registry> + Send + Sync + 'static>> {
    app.init_resource::<ConsoleLog>();
    let log = app.world().resource::<ConsoleLog>().clone();
    Some(Box::new(fmt::layer().event_format(PrettyFormatter { with_target: false }).with_ansi(true).with_writer(log)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn burst_line(index: usize) -> String {
        format!(
            "  tick {index} step=1 error_h=0.123 error_y=+0.000 client_move_h=0.456 server_move_h=0.321 client_move_y=+0.000 server_move_y=+0.000 medium=Air ground=false pose=Standing action=Corrected extra padding to reach typical width of a line"
        )
    }

    fn measure(level: &str, to_file: bool, lines_per_tick: usize, ticks: usize) -> (Duration, Duration, Duration) {
        let directory = std::env::temp_dir().join(format!("chorus-logcost-{}", std::process::id()));
        let log = LogConfig {
            level: level.to_owned(),
            to_file,
            directory,
        };
        let (subscriber, _guards) = build_subscriber(&log);
        let mut samples = Vec::with_capacity(ticks);
        tracing::subscriber::with_default(subscriber, || {
            for tick in 0..ticks {
                let started = Instant::now();
                for line in 0..lines_per_tick {
                    tracing::debug!("{}", burst_line(line + tick));
                }
                samples.push(started.elapsed());
            }
        });
        samples.sort_unstable();
        let total: Duration = samples.iter().sum();
        (total / ticks as u32, samples[ticks * 99 / 100], samples[ticks - 1])
    }

    #[test]
    #[ignore]
    fn logging_cost_of_a_correction_streak() {
        for (label, level, to_file) in [("filtered out", "info", true), ("debug, file and console", "debug", true), ("debug, console only", "debug", false)] {
            let (average, p99, worst) = measure(level, to_file, 15, 400);
            let result = format!(
                "{label}: per tick (15 lines) avg {average:?} p99 {p99:?} max {worst:?}
"
            );
            match std::env::var_os("LOGCOST_OUT") {
                Some(path) => {
                    use std::io::Write;
                    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
                    file.write_all(result.as_bytes()).unwrap();
                }
                None => print!("{result}"),
            }
        }
    }
}
