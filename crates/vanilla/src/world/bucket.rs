use crate::block::BlockId;
use crate::block::component::bucket_component::BucketComponent;
use crate::block::component::liquid_component::{LiquidComponent, liquid_of};
use crate::block::component::liquid_detection_component::{LiquidDetectionComponent, LiquidType};
use crate::block::component::solid_component::SolidComponent;
use crate::block_edit::{BlockAction, BlockActionKind, BlockActionRequest, BlockEdit, BlockEditStage, BlockPlaced, placement_free, resync_block, reviewed_edit_command};
use crate::block_edit::{is_replaceable, player_feet};
use crate::core::math::enums::block_face::BlockFace;
use crate::entity::components::transform::Transform;
use crate::inventory::PlayerInventory;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::level::{BlockUpdated, LevelSoundRequest};
use crate::level::{DimensionAccess, DimensionAccessMut, Dimensions, DimensionsMut};
use crate::player::chunk_view::ChunkView;
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::player::interaction::InteractionRules;
use crate::player::movement::AuthoritativeMovement;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::schedule::Players;
use crate::world::behavior::BlockUpdates;
use atomicow::CowArc;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Entity, Has, Query, Res, ResMut, Resource};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::SystemParam;
use glam::{IVec3, Vec3};
use std::collections::HashSet;

const EVAPORATE_SOUND: &str = "fizz";

#[derive(Clone, Debug)]
pub struct BucketFluid {
    pub liquid: LiquidType,
    pub source: BlockId,
    pub empty_item: i16,
    pub full_item: i16,
    pub rules: BucketComponent,
}

#[derive(Clone, Debug)]
pub struct BucketSolid {
    pub block: BlockId,
    pub full_item: i16,
    pub rules: BucketComponent,
}

#[derive(Resource, Default)]
pub struct Buckets {
    fluids: Vec<BucketFluid>,
    solids: Vec<BucketSolid>,
}

impl Buckets {
    pub fn from_registries(blocks: &BlockRegistry, items: &ItemRegistry) -> Self {
        let mut fluids: Vec<BucketFluid> = Vec::new();
        let mut solids: Vec<BucketSolid> = Vec::new();
        for permutation in blocks.permutations() {
            let Some(source) = blocks.get_block_id(permutation.get_identifier()) else { continue };
            if fluids.iter().any(|fluid| fluid.source == source) || solids.iter().any(|solid| solid.block == source) {
                continue;
            }
            let Some(rules) = blocks.component::<BucketComponent>(source) else {
                continue;
            };
            let (Some(empty_item), Some(full_item)) = (items.get(&rules.empty_item), items.get(&rules.full_item)) else {
                continue;
            };
            match blocks.component::<LiquidComponent>(source) {
                Some(fluid) => fluids.push(BucketFluid {
                    liquid: fluid.liquid_type.clone(),
                    source,
                    empty_item,
                    full_item,
                    rules: rules.clone(),
                }),
                None => solids.push(BucketSolid {
                    block: source,
                    full_item,
                    rules: rules.clone(),
                }),
            }
        }
        Self { fluids, solids }
    }

    pub fn init(blocks: Res<BlockRegistry>, items: Res<ItemRegistry>, mut commands: Commands) {
        commands.insert_resource(Self::from_registries(&blocks, &items));
    }

    pub fn fluid(&self, liquid: &LiquidType) -> Option<&BucketFluid> {
        self.fluids.iter().find(|fluid| fluid.liquid == *liquid)
    }

    pub fn solid(&self, block: BlockId) -> Option<&BucketSolid> {
        self.solids.iter().find(|solid| solid.block == block)
    }

    pub fn held_action(&self, stack: &ItemStack) -> Option<BucketAction> {
        if stack.is_empty() {
            return None;
        }
        if let Some(fluid) = self.fluids.iter().find(|fluid| fluid.full_item == stack.id) {
            return Some(BucketAction::Empty(fluid.liquid.clone()));
        }
        self.fluids.iter().any(|fluid| fluid.empty_item == stack.id).then_some(BucketAction::Fill)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Cell {
    Open,
    Solid,
    Liquid { kind: LiquidType, depth: u8 },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BucketAction {
    Fill,
    Empty(LiquidType),
}

#[derive(Message, Clone, Debug)]
pub struct BucketRequest {
    pub entity: Entity,
    pub dimension: DimensionId,
    pub position: IVec3,
    pub action: BucketAction,
}

const LIQUID_LAYER: usize = 1;

fn liquid_layer(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3) -> usize {
    let held = level.get_block(dimension, position.into(), LIQUID_LAYER).is_some_and(|block| block != registry.air());
    usize::from(held)
}

fn liquid_block(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3) -> Option<BlockId> {
    level.get_block(dimension, position.into(), liquid_layer(level, registry, dimension, position))
}

fn cell_at(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3) -> Cell {
    let Some(block) = level.get_block(dimension, position.into(), 0) else {
        return Cell::Solid;
    };
    if let Some(liquid) = liquid_block(level, registry, dimension, position).and_then(|held| liquid_of(registry, held)) {
        return Cell::Liquid {
            kind: liquid.component.liquid_type.clone(),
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

const BELOW_AND_BESIDE: [IVec3; 5] = [IVec3::NEG_Y, IVec3::NEG_Z, IVec3::Z, IVec3::NEG_X, IVec3::X];

fn is_solid_block(registry: &BlockRegistry, block: BlockId) -> bool {
    registry.component::<SolidComponent>(block).is_none_or(|component| component.solid)
}

fn is_still(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3, kind: &LiquidType) -> bool {
    matches!(cell_at(level, registry, dimension, position), Cell::Liquid { kind: held, depth: 0 } if held == *kind)
}

fn is_solid_cell(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3) -> bool {
    level.get_block(dimension, position.into(), 0).is_some_and(|block| is_solid_block(registry, block))
}

fn walled_or_still(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3, kind: &LiquidType) -> bool {
    let Some(block) = liquid_block(level, registry, dimension, position) else {
        return false;
    };
    match liquid_of(registry, block) {
        Some(liquid) => liquid.component.liquid_type == *kind && liquid.depth == 0,
        None => is_solid_block(registry, block),
    }
}

fn is_enclosed(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3, kind: &LiquidType) -> bool {
    let above = position + IVec3::Y;
    (is_still(level, registry, dimension, above, kind) || is_solid_cell(level, registry, dimension, above))
        && BELOW_AND_BESIDE.iter().all(|offset| walled_or_still(level, registry, dimension, position + *offset, kind))
}

struct Scoop {
    full_item: i16,
    sound: CowArc<'static, str>,
    removes: bool,
    layer: usize,
}

fn scoop_at(level: &dyn DimensionAccess, registry: &BlockRegistry, buckets: &Buckets, dimension: DimensionId, position: IVec3) -> Option<Scoop> {
    if let Cell::Liquid { kind, depth: 0 } = cell_at(level, registry, dimension, position) {
        let fluid = buckets.fluid(&kind)?;
        let retained = fluid.rules.keeps_enclosed_source && is_enclosed(level, registry, dimension, position, &kind);
        return Some(Scoop {
            full_item: fluid.full_item,
            sound: fluid.rules.fill_sound.clone(),
            removes: !retained,
            layer: liquid_layer(level, registry, dimension, position),
        });
    }
    let block = level.get_block(dimension, position.into(), 0)?;
    let solid = buckets.solid(block)?;
    Some(Scoop {
        full_item: solid.full_item,
        sound: solid.rules.fill_sound.clone(),
        removes: true,
        layer: 0,
    })
}

fn waterlogs(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3, kind: &LiquidType) -> bool {
    level
        .get_block(dimension, position.into(), 0)
        .is_some_and(|block| liquid_of(registry, block).is_none() && registry.component::<LiquidDetectionComponent>(block).is_some_and(|detection| detection.can_contain(kind)))
}

fn can_hold(level: &dyn DimensionAccess, registry: &BlockRegistry, dimension: DimensionId, position: IVec3, kind: &LiquidType) -> bool {
    placement_free(level, registry, dimension, position) && !matches!(cell_at(level, registry, dimension, position), Cell::Liquid { kind: held, .. } if held != *kind)
}

type BucketUser = (
    &'static Transform,
    &'static PlayerInventory,
    &'static ChunkView,
    &'static Gamemode,
    Has<Dead>,
    Option<&'static AuthoritativeMovement>,
);

pub fn request_bucket_use(
    mut actions: MessageReader<BlockActionRequest>,
    players: Query<BucketUser>,
    level: Dimensions,
    registry: Res<BlockRegistry>,
    buckets: Res<Buckets>,
    rules: Res<InteractionRules>,
    mut commands: Commands,
) {
    let clicks = actions
        .read()
        .filter(|action| matches!(action.action, BlockAction::Place))
        .map(|action| (action.entity, action.position, action.face, action.sequence))
        .collect::<Vec<_>>();
    let mut seen = HashSet::new();
    for (entity, clicked, face, sequence) in clicks {
        if !seen.insert((entity, clicked.to_array(), face)) {
            continue;
        }
        let Ok((transform, inventory, view, gamemode, dead, movement)) = players.get(entity) else {
            continue;
        };
        if dead || !gamemode.allows_editing() {
            continue;
        }
        let Some(action) = buckets.held_action(inventory.held_item()) else {
            continue;
        };
        let dimension = view.dimension();
        let target = match &action {
            BucketAction::Fill => Some(clicked).filter(|&position| scoop_at(&level, &registry, &buckets, dimension, position).is_some()),
            BucketAction::Empty(kind) => {
                let beside = BlockFace::from_index(face as usize).ok().map(|face| clicked + face.get_unit_vec().as_ivec3());
                [Some(clicked), beside]
                    .into_iter()
                    .flatten()
                    .find(|&candidate| waterlogs(&level, &registry, dimension, candidate, kind) || can_hold(&level, &registry, dimension, candidate, kind))
            }
        };
        let reaches = rules.block_reach.contains(player_feet(transform, movement), clicked.as_vec3(), *gamemode == Gamemode::Creative);
        let Some(position) = target.filter(|_| reaches) else {
            continue;
        };
        let (kind, block) = match &action {
            BucketAction::Fill => {
                let Some(block) = liquid_block(&level, &registry, dimension, position) else { continue };
                (BlockActionKind::Break, block)
            }
            BucketAction::Empty(kind) => {
                let Some(fluid) = buckets.fluid(kind) else { continue };
                (BlockActionKind::Place, fluid.source)
            }
        };
        let edit = BlockEdit::new(entity, kind, dimension, position, block, face)
            .targeting(clicked)
            .sequenced(sequence)
            .holding(inventory.held_item().clone());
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
    level: DimensionsMut<'w, 's>,
    registry: Res<'w, BlockRegistry>,
    items: Res<'w, ItemRegistry>,
    buckets: Res<'w, Buckets>,
    block_writer: MessageWriter<'w, BlockUpdated>,
    sound_writer: MessageWriter<'w, LevelSoundRequest>,
    place_writer: MessageWriter<'w, BlockPlaced>,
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
        let valid = gamemode.allows_editing() && buckets.held_action(inventory.held_item()).is_some_and(|held| held == request.action);
        if !valid {
            resync_block(&level, dimension, position, &mut block_writer);
            continue;
        }

        match &request.action {
            BucketAction::Fill => {
                let Some(scoop) = scoop_at(&level, &registry, &buckets, dimension, position) else {
                    resync_block(&level, dimension, position, &mut block_writer);
                    continue;
                };
                if survival && !exchange_held(&mut inventory, stack_of(scoop.full_item), &items) {
                    resync_block(&level, dimension, position, &mut block_writer);
                    continue;
                }
                if scoop.removes && level.set_block(dimension, position.into(), scoop.layer, registry.air(), &mut block_writer) {
                    updates.notify(dimension, position);
                }
                sound_writer.write(LevelSoundRequest {
                    dimension,
                    name: scoop.sound,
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
                let held = inventory.held_item().clone();
                let waterlogging = waterlogs(&level, &registry, dimension, position, kind);
                let blocked = !waterlogging && (current == Some(block) || !can_hold(&level, &registry, dimension, position, kind));
                if blocked || (survival && !exchange_held(&mut inventory, stack_of(fluid.empty_item), &items)) {
                    resync_block(&level, dimension, position, &mut block_writer);
                    continue;
                }
                if fluid.rules.evaporates && level.dimension(dimension).is_some_and(|dimension| dimension.definition().ultrawarm) {
                    resync_block(&level, dimension, position, &mut block_writer);
                    sound_writer.write(LevelSoundRequest {
                        dimension,
                        name: EVAPORATE_SOUND.into(),
                        position: position.as_vec3() + Vec3::splat(0.5),
                        data: -1,
                        source: None,
                    });
                    continue;
                }
                if level.set_block(dimension, position.into(), usize::from(waterlogging) * LIQUID_LAYER, block, &mut block_writer) {
                    updates.notify(dimension, position);
                }
                sound_writer.write(LevelSoundRequest {
                    dimension,
                    name: fluid.rules.empty_sound.clone(),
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
                    item: held,
                });
            }
        }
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
    use crate::level::levels;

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

        assert_eq!(held("minecraft:bucket"), Some(BucketAction::Fill));
        assert_eq!(held("minecraft:water_bucket"), Some(BucketAction::Empty(liquid::WATER)));
        assert_eq!(held("minecraft:lava_bucket"), Some(BucketAction::Empty(liquid::LAVA)));
        assert_eq!(held("minecraft:stone"), None);
        let water = buckets.fluid(&liquid::WATER).unwrap();
        assert_eq!(water.source, blocks.get_block_id("minecraft:water").unwrap());
        assert!(water.rules.evaporates && !buckets.fluid(&liquid::LAVA).unwrap().rules.evaporates);
    }

    mod veto {
        use super::*;
        use crate::block::state::block_state::BlockState;
        use crate::block_edit::{BlockEditRejected, RejectReason};
        use crate::tests::flat_dimension;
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
            let mut level = flat_dimension(&blocks);
            level.set_block(FLOOR.into(), 0, blocks.get_block_id("minecraft:stone").unwrap());
            let mut world = World::new();
            world.run_system_once(ItemRegistry::init).expect("item registry loads");
            let buckets = Buckets::from_registries(&blocks, world.resource::<ItemRegistry>());
            world.insert_resource(buckets);
            world.insert_resource(blocks);
            crate::tests::spawn_level(&mut world, level);
            world.insert_resource(InteractionRules::default());
            world.init_resource::<BlockUpdates>();
            world.init_resource::<Seen>();
            world.init_resource::<Messages<BlockActionRequest>>();
            world.init_resource::<Messages<BucketRequest>>();
            world.init_resource::<Messages<BlockUpdated>>();
            world.init_resource::<Messages<LevelSoundRequest>>();
            world.init_resource::<Messages<BlockPlaced>>();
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
                levels::dimension_mut(&mut self.world, DimensionId(0)).unwrap().set_block(position.into(), 0, block);
            }

            fn at(&self, position: IVec3) -> BlockId {
                levels::dimension(&self.world, DimensionId(0))
                    .and_then(|dimension| dimension.get_block(position.into(), 0))
                    .expect("loaded")
            }

            fn click(&mut self, position: IVec3) {
                self.world.write_message(BlockActionRequest {
                    entity: self.player,
                    action: BlockAction::Place,
                    position,
                    face: BlockFace::Up as i32,
                    slot: Some(0),
                    predicted: true,
                    click_position: Vec3::ZERO,
                    target_block: None,
                    sequence: 0,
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
        fn filling_only_takes_the_clicked_block_and_never_a_source_further_along_a_ray() {
            let mut harness = harness();
            harness.set(CELL, "minecraft:water");
            harness.hold("minecraft:bucket");
            harness.click(FLOOR);
            assert_eq!(harness.at(CELL), harness.block("minecraft:water"));
            assert_eq!(harness.held(), harness.item("minecraft:bucket"));
            assert!(harness.world.resource::<Seen>().0.is_empty());
        }

        #[test]
        fn a_click_beyond_the_use_reach_does_nothing() {
            let mut harness = harness();
            harness.hold("minecraft:water_bucket");
            harness.world.get_mut::<Transform>(harness.player).unwrap().position = Vec3::new(1.5, 21.6, 0.5);
            harness.click(FLOOR);
            assert_eq!(harness.at(CELL), harness.world.resource::<BlockRegistry>().air());
            assert_eq!(harness.held(), harness.item("minecraft:water_bucket"));
        }

        fn enclose(harness: &mut Harness, liquid: &str) {
            for offset in BELOW_AND_BESIDE {
                harness.set(CELL + offset, liquid);
            }
            harness.set(CELL + IVec3::Y, liquid);
            harness.set(CELL, liquid);
        }

        #[test]
        fn a_water_source_enclosed_by_still_water_is_kept_and_still_fills_the_bucket() {
            let mut harness = harness();
            enclose(&mut harness, "minecraft:water");
            harness.hold("minecraft:bucket");
            harness.click(CELL);
            assert_eq!(harness.at(CELL), harness.block("minecraft:water"));
            assert_eq!(harness.held(), harness.item("minecraft:water_bucket"));
            assert_eq!(harness.world.resource::<Messages<LevelSoundRequest>>().len(), 1);
        }

        #[test]
        fn a_water_source_walled_by_solid_blocks_or_still_water_is_kept() {
            let mut harness = harness();
            enclose(&mut harness, "minecraft:water");
            harness.set(CELL + IVec3::Y, "minecraft:stone");
            harness.set(CELL + IVec3::X, "minecraft:stone");
            harness.set(CELL + IVec3::NEG_Z, "minecraft:stone");
            harness.hold("minecraft:bucket");
            harness.click(CELL);
            assert_eq!(harness.at(CELL), harness.block("minecraft:water"));
            assert_eq!(harness.held(), harness.item("minecraft:water_bucket"));
        }

        #[test]
        fn a_water_source_open_on_one_side_or_above_is_taken() {
            for opening in [IVec3::X, IVec3::NEG_Y, IVec3::Y] {
                let mut harness = harness();
                enclose(&mut harness, "minecraft:water");
                harness.set(CELL + opening, "minecraft:air");
                harness.hold("minecraft:bucket");
                harness.click(CELL);
                assert_eq!(harness.at(CELL), harness.world.resource::<BlockRegistry>().air());
                assert_eq!(harness.held(), harness.item("minecraft:water_bucket"));
            }
        }

        #[test]
        fn a_water_source_beside_flowing_water_is_taken() {
            let mut harness = harness();
            enclose(&mut harness, "minecraft:water");
            let flowing = harness
                .world
                .resource::<BlockRegistry>()
                .get_block_id_with_states("minecraft:flowing_water", &[("liquid_depth", BlockState::Int(3))])
                .unwrap();
            levels::dimension_mut(&mut harness.world, DimensionId(0)).unwrap().set_block((CELL + IVec3::X).into(), 0, flowing);
            harness.hold("minecraft:bucket");
            harness.click(CELL);
            assert_eq!(harness.at(CELL), harness.world.resource::<BlockRegistry>().air());
        }

        #[test]
        fn an_enclosed_lava_source_is_still_taken() {
            let mut harness = harness();
            enclose(&mut harness, "minecraft:lava");
            harness.hold("minecraft:bucket");
            harness.click(CELL);
            assert_eq!(harness.at(CELL), harness.world.resource::<BlockRegistry>().air());
            assert_eq!(harness.held(), harness.item("minecraft:lava_bucket"));
        }

        #[test]
        fn powder_snow_is_taken_into_a_powder_snow_bucket() {
            let mut harness = harness();
            harness.set(CELL, "minecraft:powder_snow");
            harness.hold("minecraft:bucket");
            harness.click(CELL);
            assert_eq!(harness.at(CELL), harness.world.resource::<BlockRegistry>().air());
            assert_eq!(harness.held(), harness.item("minecraft:powder_snow_bucket"));
        }

        fn layer_at(harness: &Harness, position: IVec3, layer: usize) -> BlockId {
            crate::level::levels::dimension(&harness.world, DimensionId(0))
                .and_then(|dimension| dimension.get_block(position.into(), layer))
                .expect("loaded")
        }

        fn set_layer(harness: &mut Harness, position: IVec3, layer: usize, name: &str) {
            let block = harness.block(name);
            levels::dimension_mut(&mut harness.world, DimensionId(0)).unwrap().set_block(position.into(), layer, block);
        }

        #[test]
        fn a_water_bucket_on_a_waterloggable_block_fills_its_liquid_layer() {
            let mut harness = harness();
            harness.set(CELL, "minecraft:acacia_slab");
            harness.hold("minecraft:water_bucket");
            harness.click(CELL);
            assert_eq!(layer_at(&harness, CELL, 0), harness.block("minecraft:acacia_slab"));
            assert_eq!(layer_at(&harness, CELL, 1), harness.block("minecraft:water"));
            assert_eq!(harness.at(CELL + IVec3::Y), harness.world.resource::<BlockRegistry>().air());
            assert_eq!(harness.held(), harness.item("minecraft:bucket"));
            let layers: Vec<usize> = harness.world.resource_mut::<Messages<BlockUpdated>>().drain().map(|update| update.layer).collect();
            assert_eq!(layers, vec![1]);
        }

        #[test]
        fn a_lava_bucket_never_waterlogs_and_goes_beside_the_block() {
            let mut harness = harness();
            harness.set(CELL, "minecraft:acacia_slab");
            harness.hold("minecraft:lava_bucket");
            harness.click(CELL);
            assert_eq!(layer_at(&harness, CELL, 1), harness.world.resource::<BlockRegistry>().air());
            assert_eq!(harness.at(CELL + IVec3::Y), harness.block("minecraft:lava"));
        }

        #[test]
        fn a_bucket_takes_the_water_from_a_waterlogged_block() {
            let mut harness = harness();
            harness.set(CELL, "minecraft:acacia_slab");
            set_layer(&mut harness, CELL, 1, "minecraft:water");
            harness.hold("minecraft:bucket");
            harness.click(CELL);
            assert_eq!(layer_at(&harness, CELL, 0), harness.block("minecraft:acacia_slab"));
            assert_eq!(layer_at(&harness, CELL, 1), harness.world.resource::<BlockRegistry>().air());
            assert_eq!(harness.held(), harness.item("minecraft:water_bucket"));
            assert_eq!(
                harness.world.resource::<Seen>().0,
                vec![(BlockActionKind::Break, harness.block("minecraft:water"), harness.item("minecraft:bucket"), CELL)]
            );
        }

        #[test]
        fn a_non_liquid_block_is_not_taken() {
            let mut harness = harness();
            harness.hold("minecraft:bucket");
            harness.click(FLOOR);
            assert_eq!(harness.at(FLOOR), harness.block("minecraft:stone"));
            assert_eq!(harness.held(), harness.item("minecraft:bucket"));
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
