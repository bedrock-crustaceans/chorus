use crate::session::state::SessionState;
use chorus_core::config::{BudgetConfig, LimitAction, NetworkLimitsConfig};
use std::collections::HashMap;
use std::fmt::{Display, Formatter};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expiry {
    LoginTimeout,
    Idle,
}

impl Expiry {
    pub fn reason(self) -> &'static str {
        match self {
            Expiry::LoginTimeout | Expiry::Idle => "disconnect.timeout",
        }
    }
}

/// Why received data closes a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Violation {
    OversizedBatch,
    Budget,
    PacketRate(&'static str),
}

impl Violation {
    pub fn reason(self) -> &'static str {
        match self {
            Violation::OversizedBatch => "disconnect.overflow",
            Violation::Budget | Violation::PacketRate(_) => "disconnect.spam",
        }
    }
}

impl Display for Violation {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            Violation::OversizedBatch => f.write_str("it sent an oversized batch"),
            Violation::Budget => f.write_str("it exceeded its packet budget"),
            Violation::PacketRate(name) => write!(f, "it sent too many {name}s"),
        }
    }
}

pub fn expiry(state: &SessionState, in_state: Duration, since_packet: Duration, login_timeout: Option<Duration>, idle_timeout: Option<Duration>) -> Option<Expiry> {
    let (elapsed, limit, expiry) = match state {
        SessionState::Play => (since_packet, idle_timeout, Expiry::Idle),
        SessionState::Resource => (since_packet, login_timeout, Expiry::LoginTimeout),
        SessionState::Negotiating | SessionState::Setup => (in_state, login_timeout, Expiry::LoginTimeout),
    };
    limit.filter(|limit| elapsed > *limit).map(|_| expiry)
}

#[derive(Clone, Copy, Debug)]
pub struct TokenBucket {
    capacity: f64,
    rate: f64,
    tokens: f64,
    updated: Instant,
}

impl TokenBucket {
    pub fn new(rate: u32, burst: u32, now: Instant) -> Self {
        Self {
            capacity: burst as f64,
            rate: rate as f64,
            tokens: burst as f64,
            updated: now,
        }
    }

    pub fn try_take(&mut self, amount: usize, now: Instant) -> bool {
        if self.capacity == 0.0 {
            return true;
        }

        let elapsed = now.saturating_duration_since(self.updated).as_secs_f64();
        self.updated = now;
        self.tokens = (self.tokens + elapsed * self.rate).min(self.capacity);

        let amount = amount as f64;
        if self.tokens < amount {
            return false;
        }
        self.tokens -= amount;
        true
    }
}

#[derive(Clone, Copy, Debug)]
pub struct PacketBudget {
    packets: TokenBucket,
    bytes: TokenBucket,
}

impl PacketBudget {
    pub fn new(config: &BudgetConfig, now: Instant) -> Self {
        Self {
            packets: TokenBucket::new(config.packets_per_second, config.packet_burst, now),
            bytes: TokenBucket::new(config.bytes_per_second, config.byte_burst, now),
        }
    }

    pub fn charge(&mut self, packets: usize, bytes: usize, now: Instant) -> bool {
        let packets_ok = self.packets.try_take(packets, now);
        let bytes_ok = self.bytes.try_take(bytes, now);
        packets_ok && bytes_ok
    }
}

/// One bucket per packet type that has a limit, created when the type first arrives.
#[derive(Clone, Debug, Default)]
pub struct PacketTypeBudget {
    buckets: HashMap<u16, Option<(TokenBucket, LimitAction)>>,
}

impl PacketTypeBudget {
    /// Counts a packet and returns the action to take when it is over the limit.
    pub fn charge(&mut self, id: u16, name: &str, limits: &NetworkLimitsConfig, now: Instant) -> Option<LimitAction> {
        let (bucket, action) = self
            .buckets
            .entry(id)
            .or_insert_with(|| {
                let rate = limits.packet_rate(name)?;
                Some((TokenBucket::new(rate.per_second, rate.burst, now), rate.action.unwrap_or_default()))
            })
            .as_mut()?;
        (!bucket.try_take(1, now)).then_some(*action)
    }
}

pub fn budget_for(limits: &NetworkLimitsConfig, state: &SessionState) -> BudgetConfig {
    match state {
        SessionState::Negotiating => limits.login,
        SessionState::Resource | SessionState::Setup => limits.setup,
        SessionState::Play => limits.play,
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct OutgoingBudget {
    queued: usize,
}

impl OutgoingBudget {
    pub fn add(&mut self, bytes: usize, max: usize) -> bool {
        self.queued = self.queued.saturating_add(bytes);
        max == 0 || self.queued <= max
    }

    pub fn clear(&mut self) {
        self.queued = 0;
    }

    pub fn queued(&self) -> usize {
        self.queued
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(value: u64) -> Duration {
        Duration::from_secs(value)
    }

    #[test]
    fn bucket_allows_a_burst_then_refuses() {
        let start = Instant::now();
        let mut bucket = TokenBucket::new(10, 100, start);

        assert!(bucket.try_take(100, start));
        assert!(!bucket.try_take(1, start));
    }

    #[test]
    fn bucket_refills_at_its_rate_up_to_capacity() {
        let start = Instant::now();
        let mut bucket = TokenBucket::new(10, 100, start);
        assert!(bucket.try_take(100, start));

        assert!(!bucket.try_take(51, start + secs(5)));
        assert!(bucket.try_take(50, start + secs(5)));
        assert!(!bucket.try_take(101, start + secs(1000)));
        assert!(bucket.try_take(100, start + secs(1000)));
    }

    #[test]
    fn bucket_sustains_its_steady_rate() {
        let start = Instant::now();
        let mut bucket = TokenBucket::new(500, 1000, start);

        for tick in 0..2000 {
            assert!(bucket.try_take(25, start + Duration::from_millis(50 * tick)));
        }
    }

    #[test]
    fn bucket_with_zero_burst_is_unlimited() {
        let start = Instant::now();
        let mut bucket = TokenBucket::new(0, 0, start);

        assert!(bucket.try_take(usize::MAX / 2, start));
    }

    #[test]
    fn budget_fails_when_either_bucket_is_empty() {
        let start = Instant::now();
        let mut budget = PacketBudget::new(&BudgetConfig::new(10, 10, 1000, 1000), start);

        assert!(budget.charge(5, 500, start));
        assert!(!budget.charge(1, 501, start));
        assert!(!budget.charge(6, 1, start));
    }

    #[test]
    fn default_play_budget_covers_a_normal_client() {
        let start = Instant::now();
        let limits = NetworkLimitsConfig::default();
        let mut budget = PacketBudget::new(&limits.play, start);

        for tick in 0..2400u64 {
            assert!(budget.charge(2, 400, start + Duration::from_millis(50 * tick)));
        }
    }

    #[test]
    fn play_budget_trips_on_a_flood() {
        let start = Instant::now();
        let limits = NetworkLimitsConfig::default();
        let mut budget = PacketBudget::new(&limits.play, start);

        let tripped = (0..10_000).any(|_| !budget.charge(1, 50, start));
        assert!(tripped);
    }

    #[test]
    fn outgoing_budget_trips_past_the_cap_and_clears() {
        let mut budget = OutgoingBudget::default();

        assert!(budget.add(60, 100));
        assert!(budget.add(40, 100));
        assert!(!budget.add(1, 100));
        assert_eq!(budget.queued(), 101);

        budget.clear();
        assert_eq!(budget.queued(), 0);
        assert!(budget.add(100, 100));
    }

    #[test]
    fn outgoing_budget_with_zero_cap_is_unlimited() {
        let mut budget = OutgoingBudget::default();

        assert!(budget.add(usize::MAX, 0));
        assert!(budget.add(usize::MAX, 0));
    }

    #[test]
    fn negotiating_and_setup_expire_on_time_in_state() {
        let limit = Some(secs(60));

        for state in [SessionState::Negotiating, SessionState::Setup] {
            assert_eq!(expiry(&state, secs(61), secs(0), limit, None), Some(Expiry::LoginTimeout));
            assert_eq!(expiry(&state, secs(60), secs(500), limit, None), None);
        }
    }

    #[test]
    fn resource_expires_on_silence_not_time_in_state() {
        let limit = Some(secs(60));

        assert_eq!(expiry(&SessionState::Resource, secs(600), secs(1), limit, None), None);
        assert_eq!(expiry(&SessionState::Resource, secs(600), secs(61), limit, None), Some(Expiry::LoginTimeout));
    }

    #[test]
    fn play_expires_on_silence_only() {
        let idle = Some(secs(120));

        assert_eq!(expiry(&SessionState::Play, secs(10_000), secs(119), Some(secs(1)), idle), None);
        assert_eq!(expiry(&SessionState::Play, secs(0), secs(121), Some(secs(1)), idle), Some(Expiry::Idle));
    }

    #[test]
    fn disabled_timeouts_never_expire() {
        assert_eq!(expiry(&SessionState::Negotiating, secs(10_000), secs(10_000), None, None), None);
        assert_eq!(expiry(&SessionState::Play, secs(10_000), secs(10_000), None, None), None);
    }
}
