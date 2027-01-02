use crate::block::state::block_state::BlockState;
use crate::block_edit::{BlockAction, RejectReason, consume_placed_items};
use crate::level::{DimensionId, levels};
use crate::placement_tests::{Harness, TARGET, UP, harness};
use crate::player::gamemode::Gamemode;
use crate::registry::block_registry::BlockRegistry;
use bevy_ecs::system::RunSystemOnce;
use chorus_game::inventory::PlayerInventory;
use glam::IVec3;

const NORTH: i32 = 2;
const ABOVE: IVec3 = IVec3::new(TARGET.x, TARGET.y + 1, TARGET.z);

fn holding(identifier: &str) -> Harness {
    let mut harness = harness();
    let stack = harness.creative_stack(identifier);
    harness.hold(stack);
    harness
}

fn state_at(harness: &Harness, position: IVec3, name: &str) -> Option<BlockState> {
    let block = levels::dimension(&harness.world, DimensionId(0))?.get_block(position.into(), 0)?;
    harness.world.resource::<BlockRegistry>().get_permutation(block)?.get_state_value(name).cloned()
}

#[test]
fn two_slabs_in_one_cell_become_a_double_slab_and_cost_two() {
    let mut harness = holding("minecraft:oak_slab");
    harness.world.entity_mut(harness.player).insert(Gamemode::Survival);
    harness.click(TARGET, UP);
    harness.click(ABOVE, UP);
    assert_eq!(harness.identifier_at(ABOVE), "minecraft:oak_double_slab");
    assert_eq!(harness.identifier_at(ABOVE + IVec3::Y), "minecraft:air");
    harness.world.run_system_once(consume_placed_items).unwrap();
    assert_eq!(harness.world.get::<PlayerInventory>(harness.player).unwrap().held_item().count, 62);
}

#[test]
fn a_slab_clicked_from_beside_fills_up_its_cell() {
    let mut harness = holding("minecraft:oak_slab");
    harness.click(TARGET, UP);
    harness.set(ABOVE + IVec3::Z, "minecraft:stone");
    harness.click(ABOVE + IVec3::Z, NORTH);
    assert_eq!(harness.identifier_at(ABOVE), "minecraft:oak_double_slab");
}

#[test]
fn candles_and_snow_stack_in_their_cell() {
    for (item, state) in [("minecraft:candle", "candles"), ("minecraft:snow_layer", "height"), ("minecraft:pink_petals", "growth")] {
        let mut harness = holding(item);
        harness.set(TARGET, "minecraft:grass_block");
        harness.click(TARGET, UP);
        harness.click(ABOVE, UP);
        harness.click(ABOVE, UP);
        assert_eq!(state_at(&harness, ABOVE, state), Some(BlockState::Int(2)), "{item}: {:?}", harness.rejections());
        assert_eq!(harness.identifier_at(ABOVE + IVec3::Y), "minecraft:air", "{item}");
    }
}

#[test]
fn a_tall_plant_places_both_halves_or_nothing() {
    let mut harness = holding("minecraft:sunflower");
    harness.set(TARGET, "minecraft:grass_block");
    harness.click(TARGET, UP);
    assert_eq!(state_at(&harness, ABOVE, "upper_block_bit"), Some(BlockState::Bool(false)));
    assert_eq!(state_at(&harness, ABOVE + IVec3::Y, "upper_block_bit"), Some(BlockState::Bool(true)));

    let mut harness = holding("minecraft:sunflower");
    harness.set(TARGET, "minecraft:grass_block");
    harness.set(ABOVE + IVec3::Y, "minecraft:stone");
    harness.click(TARGET, UP);
    assert_eq!(harness.identifier_at(ABOVE), "minecraft:air");
    assert_eq!(harness.rejections(), vec![(ABOVE, RejectReason::Obstructed)]);
}

#[test]
fn stairs_placed_by_a_player_climb_away_from_them() {
    let mut harness = holding("minecraft:oak_stairs");
    harness.click(TARGET, UP);
    assert_eq!(state_at(&harness, ABOVE, "weirdo_direction"), Some(BlockState::Int(2)));
}

#[test]
fn a_waterlogged_block_keeps_its_water_and_gives_it_back() {
    use crate::block::component::liquid_component::liquid_of;
    let wet = |harness: &Harness, layer: usize| {
        let block = levels::dimension(&harness.world, DimensionId(0)).unwrap().get_block(ABOVE.into(), layer).unwrap();
        liquid_of(harness.world.resource::<BlockRegistry>(), block).is_some()
    };
    for (item, keeps) in [("minecraft:oak_fence", true), ("minecraft:tube_coral_fan", true), ("minecraft:stone", false)] {
        let mut harness = holding(item);
        harness.set(ABOVE, "minecraft:water");
        harness.click(TARGET, UP);
        assert_eq!(harness.identifier_at(ABOVE), item, "{:?}", harness.rejections());
        assert_eq!(wet(&harness, 1), keeps, "{item}");
        harness.act(BlockAction::FinishBreak, ABOVE);
        assert_eq!(wet(&harness, 0), keeps, "{item}");
        assert!(!wet(&harness, 1), "{item}");
    }
}

#[test]
fn breaking_one_half_of_a_tall_plant_takes_the_other() {
    for half in [ABOVE, ABOVE + IVec3::Y] {
        let mut harness = holding("minecraft:sunflower");
        harness.set(TARGET, "minecraft:grass_block");
        harness.click(TARGET, UP);
        harness.act(BlockAction::FinishBreak, half);
        assert_eq!(harness.identifier_at(ABOVE), "minecraft:air");
        assert_eq!(harness.identifier_at(ABOVE + IVec3::Y), "minecraft:air");
    }
}

#[test]
fn a_rail_placed_by_a_player_bends_the_track_beside_it() {
    let mut harness = holding("minecraft:rail");
    harness.click(TARGET, UP);
    harness.set(TARGET + IVec3::X, "minecraft:stone");
    harness.click(TARGET + IVec3::X, UP);
    assert_eq!(state_at(&harness, ABOVE, "rail_direction"), Some(BlockState::Int(1)));
    harness.set(TARGET + IVec3::Z, "minecraft:stone");
    harness.click(TARGET + IVec3::Z, UP);
    assert_eq!(state_at(&harness, ABOVE, "rail_direction"), Some(BlockState::Int(6)));
}
