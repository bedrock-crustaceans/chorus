mod stats;

use bevy_app::{App, Plugin};
use chorus_core::schedule::OverloadHook;
use std::io::Write;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use tracing::field::{Field, Visit};
use tracing::span::Attributes;
use tracing::{Id, Level, Subscriber, warn};
use tracing_subscriber::filter::{Filtered, Targets};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::{Context, Layer};
use tracing_subscriber::registry::LookupSpan;

pub use stats::{Report, Row, Series, Stats, short_name};

const LOG_LABELS: [&str; 2] = ["log console", "log file"];
static LOG_NANOS: [AtomicU64; 2] = [AtomicU64::new(0), AtomicU64::new(0)];

fn stats() -> MutexGuard<'static, Stats> {
    static STATS: OnceLock<Mutex<Stats>> = OnceLock::new();
    STATS.get_or_init(Mutex::default).lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn report() -> Report {
    stats().report()
}

fn warn_breakdown() {
    warn!("{}", report().render());
}

pub struct ProfilerPlugin;

impl Plugin for ProfilerPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(OverloadHook(warn_breakdown));
    }
}

#[derive(Clone, Copy)]
enum Kind {
    System,
    Commands,
    Schedule,
}

struct SpanInfo {
    kind: Kind,
    name: String,
}

struct Entered(Instant);

#[derive(Default)]
struct NameVisitor(Option<String>);

impl Visit for NameVisitor {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "name" {
            self.0 = Some(value.to_owned());
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "name" && self.0.is_none() {
            self.0 = Some(format!("{value:?}"));
        }
    }
}

pub struct ProfileLayer;

impl<S> Layer<S> for ProfileLayer
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, attributes: &Attributes<'_>, id: &Id, context: Context<'_, S>) {
        let kind = match attributes.metadata().name() {
            "system" => Kind::System,
            "system_commands" => Kind::Commands,
            "schedule" => Kind::Schedule,
            _ => return,
        };
        let mut visitor = NameVisitor::default();
        attributes.record(&mut visitor);
        let Some(name) = visitor.0 else { return };
        if let Some(span) = context.span(id) {
            span.extensions_mut().insert(SpanInfo { kind, name });
        }
    }

    fn on_enter(&self, id: &Id, context: Context<'_, S>) {
        let Some(span) = context.span(id) else { return };
        if span.extensions().get::<SpanInfo>().is_some() {
            span.extensions_mut().replace(Entered(Instant::now()));
        }
    }

    fn on_exit(&self, id: &Id, context: Context<'_, S>) {
        let Some(span) = context.span(id) else { return };
        let Some(Entered(started)) = span.extensions_mut().remove::<Entered>() else { return };
        let elapsed = started.elapsed();
        let extensions = span.extensions();
        let Some(info) = extensions.get::<SpanInfo>() else { return };
        let mut stats = stats();
        match info.kind {
            Kind::System => stats.record_system(&info.name, elapsed),
            Kind::Commands => stats.record_system(&format!("apply:{}", info.name), elapsed),
            Kind::Schedule => {
                stats.record_schedule(&info.name, elapsed);
                if info.name == stats::FRAME_SCHEDULE {
                    for (label, nanos) in LOG_LABELS.iter().zip(&LOG_NANOS) {
                        stats.record_stage(label, Duration::from_nanos(nanos.swap(0, Ordering::Relaxed)));
                    }
                }
            }
        }
    }
}

pub fn layer<S>() -> Filtered<ProfileLayer, Targets, S>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    ProfileLayer.with_filter(Targets::new().with_target("bevy_ecs", Level::INFO))
}

#[derive(Clone, Copy)]
pub enum LogSink {
    Console = 0,
    File = 1,
}

pub struct Timed<M> {
    inner: M,
    sink: LogSink,
}

impl<M> Timed<M> {
    pub fn new(sink: LogSink, inner: M) -> Self {
        Self { inner, sink }
    }
}

pub struct TimedWriter<W: Write> {
    inner: Option<W>,
    spent: Duration,
    sink: LogSink,
}

impl<'a, M: MakeWriter<'a>> MakeWriter<'a> for Timed<M> {
    type Writer = TimedWriter<M::Writer>;

    fn make_writer(&'a self) -> Self::Writer {
        let started = Instant::now();
        let inner = self.inner.make_writer();
        TimedWriter {
            inner: Some(inner),
            spent: started.elapsed(),
            sink: self.sink,
        }
    }
}

impl<W: Write> Write for TimedWriter<W> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let started = Instant::now();
        let result = self.inner.as_mut().map_or(Ok(buf.len()), |inner| inner.write(buf));
        self.spent += started.elapsed();
        result
    }

    fn flush(&mut self) -> std::io::Result<()> {
        let started = Instant::now();
        let result = self.inner.as_mut().map_or(Ok(()), Write::flush);
        self.spent += started.elapsed();
        result
    }
}

impl<W: Write> Drop for TimedWriter<W> {
    fn drop(&mut self) {
        let started = Instant::now();
        drop(self.inner.take());
        let total = self.spent + started.elapsed();
        LOG_NANOS[self.sink as usize].fetch_add(total.as_nanos() as u64, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::schedule::{Schedule, ScheduleLabel, SingleThreadedExecutor};
    use bevy_ecs::world::World;
    use tracing_subscriber::layer::SubscriberExt;

    #[derive(ScheduleLabel, Clone, Debug, PartialEq, Eq, Hash)]
    struct Tick;

    fn slow_system() {
        std::thread::sleep(Duration::from_millis(5));
    }

    #[test]
    fn bevy_system_and_schedule_spans_are_recorded() {
        let subscriber = tracing_subscriber::registry().with(layer());
        tracing::subscriber::with_default(subscriber, || {
            let mut world = World::new();
            let mut schedule = Schedule::new(Tick);
            schedule.set_executor(SingleThreadedExecutor::new());
            schedule.add_systems(slow_system);
            world.add_schedule(schedule);
            for _ in 0..3 {
                world.run_schedule(Tick);
            }
        });
        let report = report();
        let row = report.top_total.iter().find(|row| row.name.ends_with("slow_system")).expect("system recorded");
        assert_eq!(row.count, 3);
        assert!(row.max >= Duration::from_millis(5));
    }
}
