use bevy_ecs::prelude::Component;
use facet::Facet;

pub const ENCHANT_SEED_KEY: &str = "chorus:enchant_seed";

#[derive(Component, Facet, Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnchantSeed(pub i32);

impl EnchantSeed {
    pub fn random() -> Self {
        Self(rand::random())
    }

    pub fn reroll(&mut self) {
        *self = Self::random();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reroll_picks_a_new_seed() {
        let mut seed = EnchantSeed(7);
        seed.reroll();
        assert_ne!(seed, EnchantSeed(7));
    }
}
