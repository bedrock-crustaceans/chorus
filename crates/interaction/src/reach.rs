use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlockReach {
    pub survival: f32,
    pub creative: f32,
    pub slack: f32,
}

impl BlockReach {
    pub fn max_distance(&self, creative: bool) -> f32 {
        (if creative { self.creative } else { self.survival }) + self.slack
    }

    pub fn contains(&self, actor: Vec3, block_corner: Vec3, creative: bool) -> bool {
        actor.distance(block_corner) <= self.max_distance(creative)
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
    fn the_limit_includes_the_slack() {
        let reach = crate::profile::vanilla::block_reach();
        assert!(reach.contains(Vec3::ZERO, Vec3::new(8.7, 0.0, 0.0), false));
        assert!(!reach.contains(Vec3::ZERO, Vec3::new(8.8, 0.0, 0.0), false));
    }
}
