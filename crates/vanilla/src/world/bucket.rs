use crate::block::BlockId;
use crate::block::component::bucket_component::BucketComponent;
use crate::block::component::fluid_component::FluidComponent;
use crate::block::component::liquid_detection_component::{LiquidDetectionComponent, LiquidType};
use crate::block_edit::is_replaceable;
use crate::block_edit::{BlockAction, BlockActionKind, BlockActionRequest, BlockEdit, BlockEditStage, BlockPlaced, placement_free, resync_block, reviewed_edit_command};
use crate::core::math::enums::block_face::BlockFace;
use crate::entity::components::transform::Transform;
use crate::inventory::{InventoryChanged, PlayerInventory};
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::level::level::Level;
use crate::level::{BlockUpdated, LevelSoundRequest};
use crate::player::chunk_view::ChunkView;
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::player::interaction::InteractionRules;
use crate::player::item_use::{ItemUseKind, ItemUsed};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::schedule::Players;
use crate::world::behavior::BlockUpdates;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Entity, Has, Query, Res, ResMut, Resource};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::SystemParam;
use glam::{IVec3, Vec2, Vec3};
use std::collections::HashSet;

pub const BUCKET_REACH: f32 = 5.0;
const RAY_STEP: f32 = 0.05;

const EVAPORATE_SOUND: &str = "fizz";

#[derive(Clone, Copy, Debug)]
pub struct BucketFluid {
    pub liquid: LiquidType,
    pub source: BlockId,
    pub empty_item: i16,
    pub full_item: i16,
    pub rules: BucketComponent,
}

#[derive(Resource, Default)]
pub struct Buckets {
    fluids: Vec<BucketFluid>,
}

impl Buckets {
    pub fn from_registries(blocks: &BlockRegistry, items: &ItemRegistry) -> Self {
        let mut fluids: Vec<BucketFluid> = Vec::new();
        for permutation in blocks.permutations() {
            let Some(source) = blocks.get_block_id(permutation.get_identifier()) else { continue };
            if fluids.iter().any(|fluid| fluid.source == source) {
                continue;
            }
            let (Some(rules), Some(fluid)) = (blocks.component::<BucketComponent>(source), blocks.component::<FluidComponent>(source)) else {
                continue;
            };
            let (Some(empty_item), Some(full_item)) = (items.get(rules.empty_item), items.get(rules.full_item)) else {
                continue;
            };
            fluids.push(BucketFluid {
                liquid: fluid.liquid_type,
                source,
                empty_item,
                full_item,
                rules: *rules,
            });
        }
        Self { fluids }
    }

    pub fn init(blocks: Res<BlockRegistry>, items: Res<ItemRegistry>, mut commands: Commands) {
        commands.insert_resource(Self::from_registries(&blocks, &items));
    }

    pub fn fluid(&self, liquid: LiquidType) -> Option<&BucketFluid> {
        self.fluids.iter().find(|fluid| fluid.liquid == liquid)
    }

    pub fn held_action(&self, stack: &ItemStack) -> Option<BucketAction> {
        if stack.is_empty() {
            return None;
        }
        if let Some(fluid) = self.fluids.iter().find(|fluid| fluid.full_item == stack.id) {
            return Some(BucketAction::Empty(fluid.liquid));
        }
        self.fluids.iter().any(|fluid| fluid.empty_item == stack.id).then_some(BucketAction::Fill(None))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cell {
    Open,
    Solid,
    Liquid { kind: LiquidType, depth: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BucketAction {
    Fill(Option<LiquidType>),
    Empty(LiquidType),
}

#[derive(Message, Clone, Debug)]
pub struct BucketRequest {
    pub entity: Entity,
    pub dimension: DimensionId,
    pub position: IVec3,
    pub action: BucketAction,
}

pub fn look_direction(rotation: Vec2) -> Vec3 {
    let (pitch, yaw) = (rotation.x.to_radians(), rotation.y.to_radians());
    Vec3::new(-yaw.sin() * pitch.cos(), -pitch.sin(), yaw.cos() * pitch.cos())
}

pub fn ray_cells(origin: Vec3, direction: Vec3, reach: f32) -> Vec<IVec3> {
    let direction = direction.normalize_or_zero();
    let mut cells: Vec<IVec3> = Vec::new();
    let mut travelled = 0.0;
    while travelled <= reach {
        let cell = (origin + direction * travelled).floor().as_ivec3();
        if cells.last() != Some(&cell) {
            cells.push(cell);
        }
        travelled += RAY_STEP;
    }
    cells
}

fn cell_at(level: &Level, registry: &BlockRegistry, dimension: DimensionId, position: IVec3) -> Cell {
    let Some(block) = level.get_block(dimension, position.into(), 0) else {
        return Cell::Solid;
    };
    if let Some(liquid) = level.dimension(dimension).and_then(|dimension| crate::world::fluid::liquid_at(dimension, registry, position)) {
        return Cell::Liquid {
            kind: liquid.flow.liquid,
            depth: liquid.depth,
        };
    }
    let washed_away = registry.component::<LiquidDetectionComponent>(block).is_some_and(LiquidDetectionComponent::broken_by_any);
    if block == registry.air() || washed_away || is_replaceable(registry, block) {
        Cell::Open
    } else {
        Cell::Solid
    }
}

fn is_source_of(cell: Cell, kind: Option<LiquidType>) -> bool {
    matches!(cell, Cell::Liquid { kind: held, depth: 0 } if kind.is_none_or(|kind| held == kind))
}

pub fn ray_source(level: &Level, registry: &BlockRegistry, dimension: DimensionId, cells: &[IVec3]) -> Option<IVec3> {
    for &position in cells {
        let cell = cell_at(level, registry, dimension, position);
        if is_source_of(cell, None) {
            return Some(position);
        }
        if cell == Cell::Solid {
            return None;
        }
    }
    None
}

pub fn ray_free_cell(level: &Level, registry: &BlockRegistry, dimension: DimensionId, cells: &[IVec3]) -> Option<IVec3> {
    let mut previous = None;
    for &position in cells {
        if cell_at(level, registry, dimension, position) == Cell::Solid {
            return previous;
        }
        previous = Some(position);
    }
    None
}

fn can_hold(level: &Level, registry: &BlockRegistry, dimension: DimensionId, position: IVec3, kind: LiquidType) -> bool {
    placement_free(level, registry, dimension, position) && !matches!(cell_at(level, registry, dimension, position), Cell::Liquid { kind: held, .. } if held != kind)
}

type BucketUser = (&'static Transform, &'static PlayerInventory, &'static ChunkView, &'static Gamemode, Has<Dead>);

pub fn request_bucket_use(
    mut actions: MessageReader<BlockActionRequest>,
    mut uses: MessageReader<ItemUsed>,
    players: Query<BucketUser>,
    level: Res<Level>,
    registry: Res<BlockRegistry>,
    buckets: Res<Buckets>,
    rules: Res<InteractionRules>,
    mut commands: Commands,
) {
    let clicks = actions
        .read()
        .filter(|action| matches!(action.action, BlockAction::Place))
        .map(|action| (action.entity, Some((action.position, action.face))))
        .collect::<Vec<_>>();
    let clicking: HashSet<_> = clicks.iter().map(|(entity, _)| *entity).collect();
    let air_uses = uses
        .read()
        .filter(|message| message.kind == ItemUseKind::Start && !clicking.contains(&message.entity))
        .map(|message| (message.entity, None));
    let mut seen = HashSet::new();
    for (entity, clicked) in clicks.into_iter().chain(air_uses).collect::<Vec<_>>() {
        if !seen.insert((entity, clicked.map(|(position, face)| (position.to_array(), face)))) {
            continue;
        }
        let Ok((transform, inventory, view, gamemode, dead)) = players.get(entity) else {
            continue;
        };
        if dead || !gamemode.allows_editing() {
            continue;
        }
        let Some(action) = buckets.held_action(inventory.held_item()) else {
            continue;
        };
        let dimension = view.dimension();
        let cells = ray_cells(transform.position, look_direction(transform.rotation), BUCKET_REACH);
        let target = match (action, clicked) {
            (BucketAction::Fill(_), Some((position, _))) if is_source_of(cell_at(&level, &registry, dimension, position), None) => Some(position),
            (BucketAction::Fill(_), _) => ray_source(&level, &registry, dimension, &cells),
            (BucketAction::Empty(kind), Some((position, face))) => {
                let beside = BlockFace::from_index(face as usize).ok().map(|face| position + face.get_unit_vec().as_ivec3());
                [Some(position), beside]
                    .into_iter()
                    .flatten()
                    .find(|&candidate| can_hold(&level, &registry, dimension, candidate, kind))
            }
            (BucketAction::Empty(_), None) => ray_free_cell(&level, &registry, dimension, &cells),
        };
        let Some(position) = target.filter(|&position| rules.block_reach.contains(transform.position, position.as_vec3(), *gamemode == Gamemode::Creative)) else {
            continue;
        };
        let (action, kind, block) = match (action, cell_at(&level, &registry, dimension, position)) {
            (BucketAction::Fill(_), Cell::Liquid { kind, depth: 0 }) if buckets.fluid(kind).is_some() => {
                let Some(block) = level.get_block(dimension, position.into(), 0) else { continue };
                (BucketAction::Fill(Some(kind)), BlockActionKind::Break, block)
            }
            (BucketAction::Fill(_), _) => continue,
            (BucketAction::Empty(kind), _) => {
                let Some(fluid) = buckets.fluid(kind) else { continue };
                (BucketAction::Empty(kind), BlockActionKind::Place, fluid.source)
            }
        };
        let (target, face) = clicked.unwrap_or((position, BlockFace::Up as i32));
        let edit = BlockEdit::new(entity, kind, dimension, position, block, face).targeting(target).holding(inventory.held_item().clone());
        let request = BucketRequest { entity, dimension, position, action };
        commands.queue(reviewed_edit_command(edit, move |world, _| {
            world.write_message(request);
        }));
    }
}

fn stack_of(id: i16) -> ItemStack {
    ItemStack { id, count: 1, ..ItemStack::default() }
}

fn exchange_held(inventory: &mut PlayerInventory, replacement: ItemStack, items: &ItemRegistry) -> bool {
    let slot = inventory.held_slot() as usize;
    let Some(mut held) = inventory.main().get(slot).cloned() else {
        return false;
    };
    if held.count <= 1 {
        return inventory.main_mut().set(slot, replacement);
    }
    let replacement_id = replacement.id;
    if inventory.main().first_empty().is_none() {
        return false;
    }
    held.count -= 1;
    inventory.main_mut().set(slot, held) && inventory.main_mut().add(replacement, items.max_stack_size(replacement_id))
}

#[derive(SystemParam)]
pub struct ApplyBucketRequestsParams<'w, 's> {
    requests: MessageReader<'w, 's, BucketRequest>,
    players: Query<'w, 's, (&'static mut PlayerInventory, &'static Gamemode)>,
    level: ResMut<'w, Level>,
    registry: Res<'w, BlockRegistry>,
    items: Res<'w, ItemRegistry>,
    buckets: Res<'w, Buckets>,
    block_writer: MessageWriter<'w, BlockUpdated>,
    sound_writer: MessageWriter<'w, LevelSoundRequest>,
    place_writer: MessageWriter<'w, BlockPlaced>,
    changed: MessageWriter<'w, InventoryChanged>,
    updates: ResMut<'w, BlockUpdates>,
}

pub fn apply_bucket_requests(params: ApplyBucketRequestsParams) {
    let ApplyBucketRequestsParams {
        mut requests,
        mut players,
        mut level,
        registry,
        items,
        buckets,
        mut block_writer,
        mut sound_writer,
        mut place_writer,
        mut changed,
        mut updates,
    } = params;
    for request in requests.read() {
        let position = request.position;
        let dimension = request.dimension;
        let Ok((mut inventory, gamemode)) = players.get_mut(request.entity) else {
            continue;
        };
        let survival = *gamemode == Gamemode::Survival;
        let current = level.get_block(dimension, position.into(), 0);
        let valid = gamemode.allows_editing() && buckets.held_action(inventory.held_item()).is_some_and(|held| same_family(held, request.action));
        if !valid {
            resync_block(&level, dimension, position, &mut block_writer);
            continue;
        }

        match request.action {
            BucketAction::Fill(None) => resync_block(&level, dimension, position, &mut block_writer),
            BucketAction::Fill(Some(kind)) => {
                let is_source = is_source_of(cell_at(&level, &registry, dimension, position), Some(kind));
                let (air, Some(fluid)) = (registry.air(), buckets.fluid(kind)) else {
                    continue;
                };
                if !is_source || (survival && !exchange_held(&mut inventory, stack_of(fluid.full_item), &items)) {
                    resync_block(&level, dimension, position, &mut block_writer);
                    continue;
                }
                if survival {
                    changed.write(InventoryChanged { entity: request.entity });
                }
                if level.set_block(dimension, position.into(), 0, air, &mut block_writer) {
                    updates.notify(dimension, position);
                }
                sound_writer.write(LevelSoundRequest {
                    dimension,
                    name: fluid.rules.fill_sound,
                    position: position.as_vec3() + Vec3::splat(0.5),
                    data: -1,
                    source: None,
                });
            }
            BucketAction::Empty(kind) => {
                let Some(fluid) = buckets.fluid(kind) else {
                    continue;
                };
                let block = fluid.source;
                if current == Some(block) || !can_hold(&level, &registry, dimension, position, kind) || (survival && !exchange_held(&mut inventory, stack_of(fluid.empty_item), &items)) {
                    resync_block(&level, dimension, position, &mut block_writer);
                    continue;
                }
                if survival {
                    changed.write(InventoryChanged { entity: request.entity });
                }
                if fluid.rules.evaporates && level.dimension(dimension).is_some_and(|dimension| dimension.definition().ultrawarm) {
                    resync_block(&level, dimension, position, &mut block_writer);
                    sound_writer.write(LevelSoundRequest {
                        dimension,
                        name: EVAPORATE_SOUND,
                        position: position.as_vec3() + Vec3::splat(0.5),
                        data: -1,
                        source: None,
                    });
                    continue;
                }
                if level.set_block(dimension, position.into(), 0, block, &mut block_writer) {
                    updates.notify(dimension, position);
                }
                sound_writer.write(LevelSoundRequest {
                    dimension,
                    name: fluid.rules.empty_sound,
                    position: position.as_vec3() + Vec3::splat(0.5),
                    data: -1,
                    source: None,
                });
                place_writer.write(BlockPlaced {
                    entity: request.entity,
                    position,
                    block_id: block,
                    face: 1,
                    consumed_slot: None,
                });
            }
        }
    }
}

fn same_family(held: BucketAction, requested: BucketAction) -> bool {
    match (held, requested) {
        (BucketAction::Fill(_), BucketAction::Fill(_)) => true,
        (held, requested) => held == requested,
    }
}

pub struct BucketPlugin;

impl Plugin for BucketPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Buckets>()
            .add_message::<BucketRequest>()
            .add_systems(bevy_app::Startup, Buckets::init)
            .add_systems(Players, (request_bucket_use, apply_bucket_requests).chain().in_set(BlockEditStage::Done));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look_direction_follows_yaw_and_pitch() {
        let ahead = look_direction(Vec2::new(0.0, 0.0));
        assert!((ahead - Vec3::Z).length() < 1e-5);
        let east = look_direction(Vec2::new(0.0, -90.0));
        assert!((east - Vec3::X).length() < 1e-5);
        let down = look_direction(Vec2::new(90.0, 0.0));
        assert!((down - Vec3::NEG_Y).length() < 1e-5);
    }

    #[test]
    fn buckets_come_from_the_fluid_blocks() {
        use bevy_ecs::prelude::World;
        use bevy_ecs::system::RunSystemOnce;
        use chorus_vanilla_data::tick::liquid;

        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        let items = world.remove_resource::<ItemRegistry>().expect("item registry inserted");
        let buckets = Buckets::from_registries(&blocks, &items);
        let id = |name: &str| items.get(name).unwrap();
        let held = |name: &str| buckets.held_action(&stack_of(id(name)));

        assert_eq!(held("minecraft:bucket"), Some(BucketAction::Fill(None)));
        assert_eq!(held("minecraft:water_bucket"), Some(BucketAction::Empty(liquid::WATER)));
        assert_eq!(held("minecraft:lava_bucket"), Some(BucketAction::Empty(liquid::LAVA)));
        assert_eq!(held("minecraft:stone"), None);
        let water = buckets.fluid(liquid::WATER).unwrap();
        assert_eq!(water.source, blocks.get_block_id("minecraft:water").unwrap());
        assert!(water.rules.evaporates && !buckets.fluid(liquid::LAVA).unwrap().rules.evaporates);
    }

    #[test]
    fn rays_list_each_cell_once_in_order_up_to_the_reach() {
        let cells = ray_cells(Vec3::new(0.5, 1.5, 0.5), Vec3::X, 3.0);
        assert_eq!(cells, vec![IVec3::new(0, 1, 0), IVec3::new(1, 1, 0), IVec3::new(2, 1, 0), IVec3::new(3, 1, 0)]);
    }

    mod veto {
        use super::*;
        use crate::block_edit::{BlockEditRejected, RejectReason};
        use crate::tests::flat_level;
        use bevy_ecs::message::Messages;
        use bevy_ecs::observer::On;
        use bevy_ecs::prelude::World;
        use bevy_ecs::system::RunSystemOnce;

        const FLOOR: IVec3 = IVec3::new(1, 9, 1);
        const CELL: IVec3 = IVec3::new(1, 10, 1);

        #[derive(Resource, Default)]
        struct Seen(Vec<(BlockActionKind, BlockId, i16, IVec3)>);

        struct Harness {
            world: World,
            player: Entity,
        }

        fn harness() -> Harness {
            let mut blocks = BlockRegistry::new();
            blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
            let mut level = flat_level(&blocks);
            level.dimension_mut(DimensionId(0)).unwrap().set_block(FLOOR.into(), 0, blocks.get_block_id("minecraft:stone").unwrap());
            let mut world = World::new();
            world.run_system_once(ItemRegistry::init).expect("item registry loads");
            let buckets = Buckets::from_registries(&blocks, world.resource::<ItemRegistry>());
            world.insert_resource(buckets);
            world.insert_resource(blocks);
            world.insert_resource(level);
            world.insert_resource(InteractionRules::default());
            world.init_resource::<BlockUpdates>();
            world.init_resource::<Seen>();
            world.init_resource::<Messages<BlockActionRequest>>();
            world.init_resource::<Messages<ItemUsed>>();
            world.init_resource::<Messages<BucketRequest>>();
            world.init_resource::<Messages<BlockUpdated>>();
            world.init_resource::<Messages<LevelSoundRequest>>();
            world.init_resource::<Messages<BlockPlaced>>();
            world.init_resource::<Messages<InventoryChanged>>();
            world.init_resource::<Messages<BlockEditRejected>>();
            let player = world
                .spawn((Transform::at(Vec3::new(1.5, 11.6, 0.5)), PlayerInventory::default(), ChunkView::default(), Gamemode::Survival))
                .id();
            world.add_observer(|edit: On<BlockEdit>, mut seen: ResMut<Seen>| {
                seen.0.push((edit.kind, edit.block_id, edit.item.id, edit.position));
            });
            Harness { world, player }
        }

        impl Harness {
            fn item(&self, name: &str) -> i16 {
                self.world.resource::<ItemRegistry>().get(name).expect(name)
            }

            fn block(&self, name: &str) -> BlockId {
                self.world.resource::<BlockRegistry>().get_block_id(name).expect(name)
            }

            fn hold(&mut self, name: &str) {
                let stack = stack_of(self.item(name));
                self.world.get_mut::<PlayerInventory>(self.player).unwrap().main_mut().set(0, stack);
            }

            fn held(&self) -> i16 {
                self.world.get::<PlayerInventory>(self.player).unwrap().held_item().id
            }

            fn set(&mut self, position: IVec3, name: &str) {
                let block = self.block(name);
                self.world.resource_mut::<Level>().dimension_mut(DimensionId(0)).unwrap().set_block(position.into(), 0, block);
            }

            fn at(&self, position: IVec3) -> BlockId {
                self.world.resource::<Level>().get_block(DimensionId(0), position.into(), 0).expect("loaded")
            }

            fn click(&mut self, position: IVec3) {
                self.world.write_message(BlockActionRequest {
                    entity: self.player,
                    action: BlockAction::Place,
                    position,
                    face: BlockFace::Up as i32,
                    slot: Some(0),
                    predicted: true,
                });
                self.world.run_system_once(request_bucket_use).expect("bucket requests run");
                self.world.run_system_once(apply_bucket_requests).expect("bucket requests apply");
            }

            fn rejections(&mut self) -> Vec<(IVec3, BlockActionKind, RejectReason)> {
                self.world
                    .resource_mut::<Messages<BlockEditRejected>>()
                    .drain()
                    .map(|rejection| (rejection.position, rejection.kind, rejection.reason))
                    .collect()
            }
        }

        fn cancel_edits(mut edit: On<BlockEdit>) {
            edit.cancel();
        }

        #[test]
        fn an_unvetoed_empty_places_the_fluid_and_empties_the_bucket() {
            let mut harness = harness();
            harness.hold("minecraft:water_bucket");
            harness.click(FLOOR);
            let water = harness.block("minecraft:water");
            assert_eq!(harness.at(CELL), water);
            assert_eq!(harness.held(), harness.item("minecraft:bucket"));
            assert_eq!(harness.world.resource::<Seen>().0, vec![(BlockActionKind::Place, water, harness.item("minecraft:water_bucket"), CELL)]);
            assert_eq!(harness.world.resource::<Messages<BlockPlaced>>().len(), 1);
            assert!(harness.rejections().is_empty());
        }

        #[test]
        fn a_vetoed_empty_keeps_the_level_and_the_full_bucket() {
            let mut harness = harness();
            harness.hold("minecraft:water_bucket");
            harness.world.add_observer(cancel_edits);
            harness.click(FLOOR);
            assert_eq!(harness.at(CELL), harness.world.resource::<BlockRegistry>().air());
            assert_eq!(harness.held(), harness.item("minecraft:water_bucket"));
            assert!(harness.world.resource::<Messages<BlockPlaced>>().is_empty());
            assert!(harness.world.resource::<Messages<LevelSoundRequest>>().is_empty());
            assert_eq!(harness.rejections(), vec![(CELL, BlockActionKind::Place, RejectReason::Vetoed)]);
        }

        #[test]
        fn an_unvetoed_fill_takes_the_source_and_fills_the_bucket() {
            let mut harness = harness();
            harness.set(CELL, "minecraft:water");
            harness.hold("minecraft:bucket");
            harness.click(CELL);
            let water = harness.block("minecraft:water");
            assert_eq!(harness.at(CELL), harness.world.resource::<BlockRegistry>().air());
            assert_eq!(harness.held(), harness.item("minecraft:water_bucket"));
            assert_eq!(harness.world.resource::<Seen>().0, vec![(BlockActionKind::Break, water, harness.item("minecraft:bucket"), CELL)]);
            assert!(harness.rejections().is_empty());
        }

        #[test]
        fn a_vetoed_fill_keeps_the_source_and_the_empty_bucket() {
            let mut harness = harness();
            harness.set(CELL, "minecraft:water");
            harness.hold("minecraft:bucket");
            harness.world.add_observer(cancel_edits);
            harness.click(CELL);
            assert_eq!(harness.at(CELL), harness.block("minecraft:water"));
            assert_eq!(harness.held(), harness.item("minecraft:bucket"));
            assert!(harness.world.resource::<Messages<LevelSoundRequest>>().is_empty());
            assert_eq!(harness.rejections(), vec![(CELL, BlockActionKind::Break, RejectReason::Vetoed)]);
        }
    }
}
