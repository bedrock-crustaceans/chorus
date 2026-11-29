use std::collections::{HashMap, VecDeque};
use std::fmt::Write;
use std::time::Duration;

pub const WINDOW: usize = 200;
pub const SLOW_TICK: Duration = Duration::from_millis(50);
pub const TOP: usize = 8;
pub const TICK_SCHEDULE: &str = "Tick";
pub const FRAME_SCHEDULE: &str = "Main";

#[derive(Default, Debug, Clone)]
pub struct Series {
    samples: VecDeque<Duration>,
}

impl Series {
    pub fn push(&mut self, sample: Duration) {
        if self.samples.len() == WINDOW {
            self.samples.pop_front();
        }
        self.samples.push_back(sample);
    }

    pub fn count(&self) -> usize {
        self.samples.len()
    }

    pub fn total(&self) -> Duration {
        self.samples.iter().sum()
    }

    pub fn max(&self) -> Duration {
        self.samples.iter().copied().max().unwrap_or_default()
    }

    pub fn average(&self) -> Duration {
        self.total().checked_div(self.samples.len() as u32).unwrap_or_default()
    }

    pub fn percentile(&self, percent: usize) -> Duration {
        if self.samples.is_empty() {
            return Duration::ZERO;
        }
        let mut sorted: Vec<Duration> = self.samples.iter().copied().collect();
        sorted.sort_unstable();
        let rank = (sorted.len() * percent).div_ceil(100).clamp(1, sorted.len());
        sorted[rank - 1]
    }

    pub fn over(&self, limit: Duration) -> usize {
        self.samples.iter().filter(|sample| **sample > limit).count()
    }
}

#[derive(Default, Debug)]
pub struct Stats {
    systems: HashMap<String, Series>,
    schedules: HashMap<String, Series>,
    stages: HashMap<&'static str, Series>,
}

impl Stats {
    pub fn record_system(&mut self, name: &str, elapsed: Duration) {
        series(&mut self.systems, name).push(elapsed);
    }

    pub fn record_schedule(&mut self, name: &str, elapsed: Duration) {
        series(&mut self.schedules, name).push(elapsed);
    }

    pub fn record_stage(&mut self, name: &'static str, elapsed: Duration) {
        self.stages.entry(name).or_default().push(elapsed);
    }

    pub fn report(&self) -> Report {
        let rows: Vec<Row> = self.systems.iter().map(|(name, series)| Row::new(name, series)).collect();
        let tick = self.schedules.get(TICK_SCHEDULE).cloned().unwrap_or_default();
        let frame = self.schedules.get(FRAME_SCHEDULE).cloned().unwrap_or_default();
        let mut stages: Vec<(&'static str, Duration, Duration)> = self.stages.iter().map(|(name, series)| (*name, series.average(), series.max())).collect();
        stages.sort_by_key(|(name, _, _)| *name);
        Report {
            top_total: top(&rows, |row| row.total),
            top_max: top(&rows, |row| row.max),
            ticks: tick.count(),
            tick_average: tick.average(),
            tick_worst: tick.max(),
            ticks_over_limit: tick.over(SLOW_TICK),
            frame_average: frame.average(),
            frame_worst: frame.max(),
            stages,
        }
    }
}

fn series<'a>(map: &'a mut HashMap<String, Series>, name: &str) -> &'a mut Series {
    if !map.contains_key(name) {
        map.insert(name.to_owned(), Series::default());
    }
    map.get_mut(name).expect("inserted above")
}

fn top(rows: &[Row], key: impl Fn(&Row) -> Duration) -> Vec<Row> {
    let mut sorted: Vec<Row> = rows.to_vec();
    sorted.sort_by_key(|row| std::cmp::Reverse(key(row)));
    sorted.truncate(TOP);
    sorted
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub name: String,
    pub count: usize,
    pub total: Duration,
    pub max: Duration,
    pub p99: Duration,
}

impl Row {
    fn new(name: &str, series: &Series) -> Self {
        Self {
            name: short_name(name),
            count: series.count(),
            total: series.total(),
            max: series.max(),
            p99: series.percentile(99),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Report {
    pub top_total: Vec<Row>,
    pub top_max: Vec<Row>,
    pub ticks: usize,
    pub tick_average: Duration,
    pub tick_worst: Duration,
    pub ticks_over_limit: usize,
    pub frame_average: Duration,
    pub frame_worst: Duration,
    pub stages: Vec<(&'static str, Duration, Duration)>,
}

fn ms(duration: Duration) -> String {
    format!("{:.2}", duration.as_secs_f64() * 1000.0)
}

impl Report {
    pub fn render(&self) -> String {
        let mut out = String::new();
        let _ = write!(
            out,
            "tick profile over last {} ticks: tick avg {} ms, worst {} ms, {} over {} ms; frame avg {} ms, worst {} ms",
            self.ticks,
            ms(self.tick_average),
            ms(self.tick_worst),
            self.ticks_over_limit,
            SLOW_TICK.as_millis(),
            ms(self.frame_average),
            ms(self.frame_worst),
        );
        for (name, average, worst) in &self.stages {
            let _ = write!(out, "\n  {name} per frame: avg {} ms, worst {} ms", ms(*average), ms(*worst));
        }
        let _ = write!(out, "\n  by total:");
        for row in &self.top_total {
            let _ = write!(out, "\n    {} total {} ms, max {} ms, p99 {} ms, runs {}", row.name, ms(row.total), ms(row.max), ms(row.p99), row.count);
        }
        let _ = write!(out, "\n  by max:");
        for row in &self.top_max {
            let _ = write!(out, "\n    {} max {} ms, total {} ms, p99 {} ms, runs {}", row.name, ms(row.max), ms(row.total), ms(row.p99), row.count);
        }
        out
    }
}

pub fn short_name(full: &str) -> String {
    let (path, generics) = match full.find('<') {
        Some(at) => (&full[..at], "<..>"),
        None => (full, ""),
    };
    let segments: Vec<&str> = path.split("::").collect();
    let from = segments.len().saturating_sub(2);
    format!("{}{generics}", segments[from..].join("::"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn millis(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn window_keeps_only_the_most_recent_samples() {
        let mut series = Series::default();
        for value in 0..(WINDOW as u64 + 50) {
            series.push(millis(value));
        }
        assert_eq!(series.count(), WINDOW);
        assert_eq!(series.max(), millis(WINDOW as u64 + 49));
        assert_eq!(series.samples.front().copied(), Some(millis(50)));
    }

    #[test]
    fn percentile_uses_nearest_rank() {
        let mut series = Series::default();
        for value in 1..=100 {
            series.push(millis(value));
        }
        assert_eq!(series.percentile(99), millis(99));
        assert_eq!(series.percentile(50), millis(50));
        assert_eq!(series.percentile(100), millis(100));
        assert_eq!(Series::default().percentile(99), Duration::ZERO);
    }

    #[test]
    fn top_rows_are_ranked_by_total_and_by_max_separately() {
        let mut stats = Stats::default();
        for _ in 0..10 {
            stats.record_system("a::steady", millis(5));
        }
        stats.record_system("a::spiky", millis(1));
        stats.record_system("a::spiky", millis(40));
        let report = stats.report();
        assert_eq!(report.top_total[0].name, "a::steady");
        assert_eq!(report.top_max[0].name, "a::spiky");
        assert_eq!(report.top_max[0].max, millis(40));
    }

    #[test]
    fn top_is_bounded() {
        let mut stats = Stats::default();
        for index in 0..20 {
            stats.record_system(&format!("m::system_{index}"), millis(index));
        }
        let report = stats.report();
        assert_eq!(report.top_total.len(), TOP);
        assert_eq!(report.top_total[0].name, "m::system_19");
    }

    #[test]
    fn slow_ticks_are_counted_in_the_window() {
        let mut stats = Stats::default();
        stats.record_schedule(TICK_SCHEDULE, millis(10));
        stats.record_schedule(TICK_SCHEDULE, millis(80));
        stats.record_schedule(TICK_SCHEDULE, millis(60));
        let report = stats.report();
        assert_eq!(report.ticks, 3);
        assert_eq!(report.ticks_over_limit, 2);
        assert_eq!(report.tick_worst, millis(80));
    }

    #[test]
    fn names_are_shortened_to_module_and_function() {
        assert_eq!(short_name("chorus::server_auth::movement::reported::step"), "reported::step");
        assert_eq!(short_name("chorus::a::run<chorus::b::Foo>"), "a::run<..>");
        assert_eq!(short_name("solo"), "solo");
    }

    #[test]
    fn render_mentions_every_section() {
        let mut stats = Stats::default();
        stats.record_system("m::f", millis(3));
        stats.record_schedule(TICK_SCHEDULE, millis(7));
        stats.record_stage("log file", millis(1));
        let text = stats.report().render();
        assert!(text.contains("tick avg 7.00 ms"));
        assert!(text.contains("log file"));
        assert!(text.contains("m::f total 3.00 ms"));
    }
}
