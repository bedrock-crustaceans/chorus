use crate::block::component::door_component::DoorComponent;
use crate::block_edit::{BlockEditStage, BlockPlaced, placement_free, resync_block};
use crate::entity::components::transform::Transform;
use crate::level::block_tick::{ScheduledTickPlugin, TickCtx};
use crate::level::{BlockUpdated, DimensionId};
use crate::level::{DimensionAccessMut, DimensionsMut};
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::Players;
use crate::world::behavior::BlockUpdates;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Query, Res, ResMut};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::IVec3;

pub use chorus_game::world::door::*;

pub fn break_without_door_half(tick: &mut TickCtx, _: &DoorComponent) {
    let (pos, block, registry) = (tick.pos(), tick.id(), tick.registry());
    let Some(state) = DoorState::read(registry, block) else {
        return;
    };
    let partner = pos + if state.upper { IVec3::NEG_Y } else { IVec3::Y };
    let intact = tick
        .at(partner, 0)
        .is_some_and(|other| registry.same_block_type(block, other) && DoorState::read(registry, other).is_some_and(|other| other.upper != state.upper));
    if !intact {
        let air = tick.air();
        tick.set(pos, 0, air);
    }
}

pub fn complete_door_placement(
    mut reader: MessageReader<BlockPlaced>,
    players: Query<(&Transform, &DimensionId)>,
    mut level: DimensionsMut,
    registry: Res<BlockRegistry>,
    mut updates: ResMut<BlockUpdates>,
    mut block_writer: MessageWriter<BlockUpdated>,
) {
    for message in reader.read() {
        if !is_door(&registry, message.block_id) {
            continue;
        }
        let Ok((transform, dimension)) = players.get(message.entity) else { continue };
        let dimension = *dimension;
        let lower_position = message.position;
        let upper_position = lower_position + IVec3::Y;
        let direction = placed_direction(transform.rotation.y);
        let hinge = hinge_for(&level, &registry, dimension, lower_position, direction);
        let lower = DoorState {
            direction,
            upper: false,
            hinge: false,
            open: false,
        };
        let upper = DoorState { upper: true, hinge, ..lower };
        let (Some(lower_id), Some(upper_id)) = (lower.block_id(&registry, message.block_id), upper.block_id(&registry, message.block_id)) else {
            continue;
        };

        if !placement_free(&level, &registry, dimension, upper_position) {
            level.set_block(dimension, lower_position.into(), 0, registry.air(), &mut block_writer);
            updates.notify(dimension, lower_position);
            resync_block(&level, dimension, upper_position, &mut block_writer);
            continue;
        }
        level.set_block(dimension, lower_position.into(), 0, lower_id, &mut block_writer);
        level.set_block(dimension, upper_position.into(), 0, upper_id, &mut block_writer);
        updates.notify(dimension, lower_position);
        updates.notify(dimension, upper_position);
    }
}

pub struct DoorPlugin;

impl Plugin for DoorPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(ScheduledTickPlugin::<DoorComponent>::new(break_without_door_half))
            .add_systems(Players, complete_door_placement.in_set(BlockEditStage::Done));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::BlockId;
    use crate::block::support;
    use crate::block_edit::BlockDestroyed;
    use crate::level::levels;
    use crate::tests::flat_dimension;
    use crate::world::behavior::{BlockBehaviorPlugin, run_neighbor_updates};
    use bevy_ecs::message::Messages;
    use bevy_ecs::prelude::Entity;
    use bevy_ecs::system::RunSystemOnce;
    use glam::Vec3;

    const LOWER: IVec3 = IVec3::new(1, 10, 1);
    const UPPER: IVec3 = IVec3::new(1, 11, 1);
    const DIMENSION: DimensionId = DimensionId(0);

    struct Harness {
        app: App,
        player: Entity,
    }

    fn harness() -> Harness {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let mut level = flat_dimension(&blocks);
        let stone = blocks.get_block_id("minecraft:stone").unwrap();
        for x in 0..4 {
            for z in 0..4 {
                level.dimension_mut(DIMENSION).unwrap().set_block(IVec3::new(x, 9, z).into(), 0, stone);
            }
        }
        let mut app = App::new();
        app.insert_resource(blocks)
            .add_message::<BlockPlaced>()
            .add_message::<BlockUpdated>()
            .add_message::<BlockDestroyed>()
            .add_plugins((BlockBehaviorPlugin, ScheduledTickPlugin::<DoorComponent>::new(break_without_door_half)));
        let world = app.world_mut();
        crate::tests::spawn_level(world, level);
        let player = world.spawn((Transform::at(Vec3::new(1.5, 10.0, 3.5)), DIMENSION)).id();
        Harness { app, player }
    }

    impl Harness {
        fn block(&self, name: &str) -> BlockId {
            self.app.world().resource::<BlockRegistry>().get_block_id(name).expect(name)
        }

        fn set(&mut self, position: IVec3, name: &str) {
            let block = self.block(name);
            levels::dimension_mut(self.app.world_mut(), DIMENSION).unwrap().set_block(position.into(), 0, block);
        }

        fn at(&self, position: IVec3) -> BlockId {
            levels::dimension(self.app.world(), DIMENSION)
                .and_then(|dimension| dimension.get_block(position.into(), 0))
                .expect("loaded")
        }

        fn state(&self, position: IVec3) -> Option<DoorState> {
            DoorState::read(self.app.world().resource::<BlockRegistry>(), self.at(position))
        }

        fn place(&mut self, yaw: f32) {
            self.set(LOWER, "minecraft:wooden_door");
            self.app.world_mut().get_mut::<Transform>(self.player).unwrap().rotation.y = yaw;
            let block_id = self.at(LOWER);
            self.app.world_mut().write_message(BlockPlaced {
                entity: self.player,
                position: LOWER,
                block_id,
                face: 1,
                consumed_slot: None,
                item: crate::item::item_stack::ItemStack::air(),
            });
            self.app.world_mut().run_system_once(complete_door_placement).expect("door placement runs");
        }

        fn door(&mut self, position: IVec3, state: DoorState) {
            let registry = self.app.world().resource::<BlockRegistry>();
            let id = state.block_id(registry, self.block("minecraft:wooden_door")).unwrap();
            levels::dimension_mut(self.app.world_mut(), DIMENSION).unwrap().set_block(position.into(), 0, id);
        }

        fn react(&mut self) {
            run_neighbor_updates(self.app.world_mut());
        }
    }

    fn lower_state(direction: i32) -> DoorState {
        DoorState {
            direction,
            upper: false,
            hinge: false,
            open: false,
        }
    }

    #[test]
    fn placing_creates_both_halves_facing_the_player_with_the_hinge_on_the_upper_half() {
        let mut harness = harness();
        harness.place(0.0);
        assert_eq!(harness.state(LOWER), Some(lower_state(1)));
        assert_eq!(harness.state(UPPER), Some(DoorState { upper: true, ..lower_state(1) }));
        assert!(harness.app.world().resource::<Messages<BlockUpdated>>().len() >= 2);
    }

    #[test]
    fn the_direction_follows_the_players_yaw_in_quarter_turns() {
        for (yaw, direction) in [(0.0, 1), (90.0, 2), (180.0, 3), (270.0, 0), (-90.0, 0), (44.0, 1), (46.0, 2)] {
            let mut harness = harness();
            harness.place(yaw);
            assert_eq!(harness.state(LOWER).map(|state| state.direction), Some(direction), "yaw {yaw}");
            assert_eq!(harness.state(UPPER).map(|state| state.direction), Some(direction), "yaw {yaw}");
        }
    }

    fn hinge_with(setup: impl FnOnce(&mut Harness)) -> bool {
        let mut harness = harness();
        setup(&mut harness);
        harness.place(0.0);
        harness.state(UPPER).unwrap().hinge
    }

    #[test]
    fn the_hinge_goes_to_the_side_with_more_solid_neighbours() {
        let left = LOWER + IVec3::X;
        let right = LOWER + IVec3::NEG_X;
        assert!(!hinge_with(|_| {}));
        assert!(hinge_with(|harness| harness.set(right, "minecraft:stone")));
        assert!(!hinge_with(|harness| harness.set(left, "minecraft:stone")));
        assert!(hinge_with(|harness| {
            harness.set(left, "minecraft:stone");
            harness.set(right, "minecraft:stone");
            harness.set(right + IVec3::Y, "minecraft:stone");
        }));
        assert!(!hinge_with(|harness| {
            harness.set(left, "minecraft:stone");
            harness.set(left + IVec3::Y, "minecraft:stone");
            harness.set(right, "minecraft:stone");
        }));
    }

    #[test]
    fn a_neighbouring_door_pulls_the_hinge_to_the_far_side_unless_both_sides_have_one() {
        let left = LOWER + IVec3::X;
        let right = LOWER + IVec3::NEG_X;
        assert!(hinge_with(|harness| harness.door(left, lower_state(1))));
        assert!(hinge_with(|harness| harness.door(left + IVec3::Y, DoorState { upper: true, ..lower_state(1) })));
        assert!(!hinge_with(|harness| harness.door(right, lower_state(1))));
        assert!(!hinge_with(|harness| {
            harness.door(left, lower_state(1));
            harness.door(right, lower_state(1));
        }));
    }

    #[test]
    fn a_door_needs_two_free_cells_below_the_build_limit() {
        let mut harness = harness();
        let registry = harness.app.world().resource::<BlockRegistry>();
        let level = levels::dimension(harness.app.world(), DIMENSION).unwrap();
        assert!(door_placeable(level, registry, DIMENSION, LOWER));
        assert!(!door_placeable(level, registry, DIMENSION, IVec3::new(1, 319, 1)));
        assert!(door_placeable(level, registry, DIMENSION, IVec3::new(1, 318, 1)));
        harness.set(UPPER, "minecraft:stone");
        let registry = harness.app.world().resource::<BlockRegistry>();
        let level = levels::dimension(harness.app.world(), DIMENSION).unwrap();
        assert!(!door_placeable(level, registry, DIMENSION, LOWER));
    }

    #[test]
    fn a_lower_half_needs_support_below_and_the_upper_half_does_not() {
        let mut harness = harness();
        let door = harness.block("minecraft:wooden_door");
        let registry = harness.app.world().resource::<BlockRegistry>();
        let upper = DoorState { upper: true, ..lower_state(0) }.block_id(registry, door).unwrap();
        let supported = |harness: &Harness, block: BlockId| {
            let level = levels::dimension(harness.app.world(), DIMENSION).unwrap();
            support::is_supported(harness.app.world().resource::<BlockRegistry>(), block, LOWER, |cell| level.get_block(cell.into(), 0))
        };
        assert!(supported(&harness, door));
        assert!(supported(&harness, upper));
        harness.set(LOWER + IVec3::NEG_Y, "minecraft:air");
        assert!(!supported(&harness, door));
        assert!(supported(&harness, upper));
        for ground in ["minecraft:farmland", "minecraft:grass_path"] {
            harness.set(LOWER + IVec3::NEG_Y, ground);
            assert!(supported(&harness, door), "{ground}");
        }
    }

    #[test]
    fn breaking_either_half_removes_the_other() {
        for broken in [LOWER, UPPER] {
            let mut harness = harness();
            harness.place(0.0);
            harness.process_break(broken);
            let air = harness.app.world().resource::<BlockRegistry>().air();
            assert_eq!(harness.at(LOWER), air, "broken {broken}");
            assert_eq!(harness.at(UPPER), air, "broken {broken}");
        }
    }

    #[test]
    fn an_intact_door_survives_neighbour_updates() {
        let mut harness = harness();
        harness.place(0.0);
        harness.app.world_mut().resource_mut::<BlockUpdates>().notify(DIMENSION, LOWER);
        harness.app.world_mut().resource_mut::<BlockUpdates>().notify(DIMENSION, UPPER);
        harness.react();
        assert!(harness.state(LOWER).is_some_and(|state| !state.upper));
        assert!(harness.state(UPPER).is_some_and(|state| state.upper));
    }

    impl Harness {
        fn process_break(&mut self, position: IVec3) {
            self.set(position, "minecraft:air");
            self.app.world_mut().resource_mut::<BlockUpdates>().notify(DIMENSION, position);
            self.react();
        }
    }
}
