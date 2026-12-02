use crate::player::brush::{BrushRules, BrushableBlock};
use crate::registry::item_registry::ItemRegistry;
use bevy_ecs::prelude::{Res, ResMut};
use std::collections::{HashMap, HashSet};

const BRUSH: &str = "minecraft:brush";
const BRUSHING_SOUND: &str = "brush";
const COMPLETED_SOUND: &str = "brush_completed";
const DESTROY_BLOCK_NO_SOUND_EVENT: i32 = 2021;
const PROGRESS_STATE: &str = "brushed_progress";

pub fn vanilla_brush_rules() -> BrushRules {
    BrushRules {
        items: HashSet::new(),
        blocks: HashMap::from([
            ("minecraft:suspicious_sand", BrushableBlock { completed: "minecraft:sand" }),
            ("minecraft:suspicious_gravel", BrushableBlock { completed: "minecraft:gravel" }),
        ]),
        strokes_to_finish: 10,
        stroke_interval: 10,
        decay_after: 40,
        decay_strokes: 2,
        decay_interval: 10,
        decay_poll: 20,
        use_ticks: 200,
        sound_interval: 8,
        brushing_sound: BRUSHING_SOUND,
        completed_sound: COMPLETED_SOUND,
        completed_event: DESTROY_BLOCK_NO_SOUND_EVENT,
        durability: 1,
        progress_state: PROGRESS_STATE,
        stage_thresholds: vec![0, 2, 5],
        carried_states: vec!["hanging"],
    }
}

pub fn register_brush_items(items: Res<ItemRegistry>, mut rules: ResMut<BrushRules>) {
    rules.items.extend(items.get(BRUSH));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vanilla_brushing_matches_the_decompiled_constants() {
        let rules = vanilla_brush_rules();
        assert_eq!((rules.strokes_to_finish, rules.stroke_interval, rules.decay_after), (10, 10, 40));
        assert_eq!((rules.decay_strokes, rules.decay_interval, rules.sound_interval), (2, 10, 8));
        assert_eq!((rules.use_ticks, rules.durability, rules.completed_event), (200, 1, 2021));
        assert_eq!(rules.blocks["minecraft:suspicious_sand"].completed, "minecraft:sand");
        assert_eq!(rules.blocks["minecraft:suspicious_gravel"].completed, "minecraft:gravel");
        assert_eq!([0, 1, 2, 3, 5, 6].map(|strokes| rules.stage(strokes)), [0, 1, 1, 2, 2, 3]);
    }
}
