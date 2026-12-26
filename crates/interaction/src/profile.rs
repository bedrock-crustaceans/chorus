pub mod vanilla {
    use crate::attack::AttackRules;
    use crate::reach::BlockReach;
    use crate::rewind::RewindRules;
    use std::time::Duration;

    pub const CRITICAL_MULTIPLIER: f32 = 1.5;

    pub fn attack_rules() -> AttackRules {
        AttackRules {
            survival_range: 3.0,
            creative_range: 7.0,
            targeted_range_check: false,
            click_range: 6.0,
            survival_pick_range: 6.7,
            creative_pick_range: 12.0,
            ray_margin: 0.5,
            ray_extension: 1.0,
            min_view_alignment: Some(0.85),
        }
    }

    pub fn rewind_rules() -> RewindRules {
        RewindRules {
            tick_length: Duration::from_millis(50),
            interpolation_ticks: 2.0,
            tolerance_ticks: 1,
        }
    }

    pub fn block_reach() -> BlockReach {
        BlockReach {
            survival: 6.7,
            creative: 12.0,
            use_margin: 0.5,
            pick_margin: 2.0,
            break_scale: 1.5,
        }
    }
}
