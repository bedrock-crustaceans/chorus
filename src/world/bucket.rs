use crate::block::component::bucket_component::BucketComponent;
use crate::block::component::fluid_component::FluidComponent;
use crate::block::component::liquid_detection_component::{LiquidDetectionComponent, LiquidType};
use crate::core::math::enums::block_face::BlockFace;
use crate::entity::components::transform::Transform;
use crate::item::item_stack::ItemStack;
use crate::level::level::Level;
use crate::level::{BlockUpdatedMessage, LevelSoundMessage};
use crate::player::chunk_view::ChunkView;
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::player::item_use::{ItemUseKind, ItemUseMessage};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::schedule::{PlayerStage, Players};
use crate::server_auth::block::is_replaceable;
use crate::server_auth::block::{BlockAction, BlockActionMessage, BlockPlaceMessage, placement_free, resync_block};
use crate::server_auth::interaction::InteractionRules;
use crate::server_auth::inventory::PlayerInventory;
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
    pub source: i32,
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
    pub dimension: i32,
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

fn cell_at(level: &Level, registry: &BlockRegistry, dimension: i32, position: IVec3) -> Cell {
    let Some(block) = level.get_block(dimension, position.x, position.y, position.z, 0) else {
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

pub fn ray_source(level: &Level, registry: &BlockRegistry, dimension: i32, cells: &[IVec3]) -> Option<IVec3> {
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

pub fn ray_free_cell(level: &Level, registry: &BlockRegistry, dimension: i32, cells: &[IVec3]) -> Option<IVec3> {
    let mut previous = None;
    for &position in cells {
        if cell_at(level, registry, dimension, position) == Cell::Solid {
            return previous;
        }
        previous = Some(position);
    }
    None
}

fn can_hold(level: &Level, registry: &BlockRegistry, dimension: i32, position: IVec3, kind: LiquidType) -> bool {
    placement_free(level, registry, dimension, position) && !matches!(cell_at(level, registry, dimension, position), Cell::Liquid { kind: held, .. } if held != kind)
}

type BucketUser = (&'static Transform, &'static PlayerInventory, &'static ChunkView, &'static Gamemode, Has<Dead>);

pub fn request_bucket_use(
    mut actions: MessageReader<BlockActionMessage>,
    mut uses: MessageReader<ItemUseMessage>,
    players: Query<BucketUser>,
    level: Res<Level>,
    registry: Res<BlockRegistry>,
    buckets: Res<Buckets>,
    rules: Res<InteractionRules>,
    mut requests: MessageWriter<BucketRequest>,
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
        let dimension = view.dimension;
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
        let action = match (action, cell_at(&level, &registry, dimension, position)) {
            (BucketAction::Fill(_), Cell::Liquid { kind, depth: 0 }) if buckets.fluid(kind).is_some() => BucketAction::Fill(Some(kind)),
            (BucketAction::Fill(_), _) => continue,
            (empty, _) => empty,
        };
        requests.write(BucketRequest { entity, dimension, position, action });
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
    block_writer: MessageWriter<'w, BlockUpdatedMessage>,
    sound_writer: MessageWriter<'w, LevelSoundMessage>,
    place_writer: MessageWriter<'w, BlockPlaceMessage>,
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
        let current = level.get_block(dimension, position.x, position.y, position.z, 0);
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
                if level.set_block(dimension, position.x, position.y, position.z, 0, air, &mut block_writer) {
                    updates.notify(dimension, position);
                }
                sound_writer.write(LevelSoundMessage {
                    dimension_id: dimension,
                    name: fluid.rules.fill_sound,
                    position: position.as_vec3() + Vec3::splat(0.5),
                    data: -1,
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
                if fluid.rules.evaporates && level.dimension(dimension).is_some_and(|dimension| dimension.definition().ultrawarm) {
                    resync_block(&level, dimension, position, &mut block_writer);
                    sound_writer.write(LevelSoundMessage {
                        dimension_id: dimension,
                        name: EVAPORATE_SOUND,
                        position: position.as_vec3() + Vec3::splat(0.5),
                        data: -1,
                    });
                    continue;
                }
                if level.set_block(dimension, position.x, position.y, position.z, 0, block, &mut block_writer) {
                    updates.notify(dimension, position);
                }
                sound_writer.write(LevelSoundMessage {
                    dimension_id: dimension,
                    name: fluid.rules.empty_sound,
                    position: position.as_vec3() + Vec3::splat(0.5),
                    data: -1,
                });
                place_writer.write(BlockPlaceMessage {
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
            .add_message::<ItemUseMessage>()
            .add_systems(bevy_app::Startup, Buckets::init.after(BlockRegistry::init).after(ItemRegistry::init))
            .add_systems(
                Players,
                (request_bucket_use, apply_bucket_requests)
                    .chain()
                    .in_set(PlayerStage::Edit)
                    .after(crate::server_auth::block::consume_placed_items),
            );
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
        use crate::block::tick::vanilla::liquid;
        use bevy_ecs::prelude::World;
        use bevy_ecs::system::RunSystemOnce;

        let mut blocks = BlockRegistry::new();
        blocks.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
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
}
