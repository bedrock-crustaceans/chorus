use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct Cooldowns {
    until: HashMap<u32, u64>,
}

impl Cooldowns {
    pub fn start(&mut self, kind: u32, tick: u64, duration: u64) {
        self.until.insert(kind, tick + duration);
    }

    pub fn is_active(&self, kind: u32, tick: u64) -> bool {
        self.until.get(&kind).is_some_and(|&end| tick < end)
    }

    pub fn remaining(&self, kind: u32, tick: u64) -> u64 {
        self.until.get(&kind).map_or(0, |&end| end.saturating_sub(tick))
    }

    pub fn prune(&mut self, tick: u64) {
        self.until.retain(|_, end| tick < *end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cooldown_expires_after_its_duration() {
        let mut cooldowns = Cooldowns::default();
        cooldowns.start(1, 100, 20);
        assert!(cooldowns.is_active(1, 119));
        assert!(!cooldowns.is_active(1, 120));
        assert_eq!(cooldowns.remaining(1, 110), 10);
    }

    #[test]
    fn kinds_are_independent() {
        let mut cooldowns = Cooldowns::default();
        cooldowns.start(1, 0, 10);
        assert!(!cooldowns.is_active(2, 5));
    }

    #[test]
    fn pruning_drops_expired_entries() {
        let mut cooldowns = Cooldowns::default();
        cooldowns.start(1, 0, 10);
        cooldowns.prune(50);
        assert_eq!(cooldowns.remaining(1, 0), 0);
    }
}
