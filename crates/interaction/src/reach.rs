use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockReach {
    pub survival: f32,
    pub creative: f32,
    pub use_margin: f32,
    pub pick_margin: f32,
    pub break_scale: f32,
}

impl BlockReach {
    pub fn pick_range(&self, creative: bool) -> f32 {
        if creative { self.creative } else { self.survival }
    }

    pub fn max_distance(&self, creative: bool) -> f32 {
        self.pick_range(creative) + self.use_margin
    }

    pub fn break_distance(&self, creative: bool) -> f32 {
        self.pick_range(creative) * self.break_scale
    }

    pub fn contains(&self, actor: Vec3, block_corner: Vec3, creative: bool) -> bool {
        actor.distance(block_corner) <= self.max_distance(creative)
    }

    pub fn allows_pick(&self, actor: Vec3, block_corner: Vec3, creative: bool) -> bool {
        actor.distance(block_corner) <= self.pick_range(creative) + self.pick_margin
    }

    pub fn allows_break(&self, actor: Vec3, block_corner: Vec3, creative: bool) -> bool {
        let range = self.break_distance(creative);
        actor.distance_squared(block_corner) < range * range
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survival_reaches_less_than_creative() {
        let reach = crate::profile::vanilla::block_reach();
        let actor = Vec3::ZERO;
        let block = Vec3::new(10.0, 0.0, 0.0);
        assert!(!reach.contains(actor, block, false));
        assert!(reach.contains(actor, block, true));
    }

    #[test]
    fn item_use_reaches_the_pick_range_plus_the_margin() {
        let reach = crate::profile::vanilla::block_reach();
        assert!(reach.contains(Vec3::ZERO, Vec3::new(7.2, 0.0, 0.0), false));
        assert!(!reach.contains(Vec3::ZERO, Vec3::new(7.3, 0.0, 0.0), false));
        assert!(reach.contains(Vec3::ZERO, Vec3::new(12.5, 0.0, 0.0), true));
        assert!(!reach.contains(Vec3::ZERO, Vec3::new(12.6, 0.0, 0.0), true));
    }

    #[test]
    fn picking_reaches_two_blocks_past_the_pick_range() {
        let reach = crate::profile::vanilla::block_reach();
        assert!(reach.allows_pick(Vec3::ZERO, Vec3::new(8.6, 0.0, 0.0), false));
        assert!(!reach.allows_pick(Vec3::ZERO, Vec3::new(8.8, 0.0, 0.0), false));
        assert!(reach.allows_pick(Vec3::ZERO, Vec3::new(13.9, 0.0, 0.0), true));
        assert!(!reach.allows_pick(Vec3::ZERO, Vec3::new(14.1, 0.0, 0.0), true));
    }

    #[test]
    fn breaking_stays_strictly_inside_the_pick_range() {
        let reach = crate::profile::vanilla::block_reach();
        assert!(reach.allows_break(Vec3::ZERO, Vec3::new(10.0, 0.0, 0.0), false));
        assert!(!reach.allows_break(Vec3::ZERO, Vec3::new(10.1, 0.0, 0.0), false));
        assert!(reach.allows_break(Vec3::ZERO, Vec3::new(17.9, 0.0, 0.0), true));
        assert!(!reach.allows_break(Vec3::ZERO, Vec3::new(18.1, 0.0, 0.0), true));
    }
}
