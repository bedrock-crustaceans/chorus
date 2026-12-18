use crate::actor::item::spawn_item;
use crate::block::BlockId;
use crate::block::component::banner_component::BannerComponent;
use crate::block::state::block_state::BlockState;
use crate::block_edit::{BlockActionKind, BlockEdit, BlockEditStage, BlockPlaced, RejectReason};
use crate::entity::components::transform::Transform;
use crate::item::item_data::ItemData;
use crate::item::item_entity::ItemEntity;
use crate::item::item_registry::ItemRegistry;
use crate::item::item_stack::ItemStack;
use crate::level::block_entity::{BlockEntity, BlockEntityAt, BlockEntityOf, BlockEntityPlugin, BlockEntitySyncPlugin, Destroyed, DropsWithheld, Stored};
use crate::level::{Dimension, DimensionId};
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::Players;
use crate::server::ServerState;
use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageReader;
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Commands, Component, Has, Insert, Query, Res, ResMut};
use bevy_ecs::schedule::IntoScheduleConfigs;
use chorus_vanilla_data::block_id;
use glam::Vec3;

const BASE: &str = "Base";
const TYPE: &str = "Type";
const CUSTOM_NAME: &str = "CustomName";
const PATTERNS: &str = "Patterns";
const PATTERN: &str = "Pattern";
const COLOR: &str = "Color";
const MAX_LAYERS: usize = 6;
const COLOR_MASK: u32 = 0xF;
const BANNER_ITEM: &str = "minecraft:banner";
const GROUND_SIGN_DIRECTION: &str = "ground_sign_direction";
const FACING_DIRECTION: &str = "facing_direction";
const FACE_DOWN: i32 = 0;
const FACE_UP: i32 = 1;
const ROTATION_STEPS: f32 = 16.0;

#[derive(Clone, Debug, PartialEq)]
pub struct BannerLayer {
    pub pattern: String,
    pub color: i32,
    original: Option<nbtx::Compound>,
}

impl BannerLayer {
    pub fn new(pattern: impl Into<String>, color: i32) -> Self {
        Self {
            pattern: pattern.into(),
            color,
            original: None,
        }
    }

    fn load(tag: &nbtx::Compound) -> Option<Self> {
        let (Some(nbtx::Value::String(pattern)), Some(nbtx::Value::Int(color))) = (tag.get(PATTERN.as_bytes()), tag.get(COLOR.as_bytes())) else {
            return None;
        };
        Some(Self {
            pattern: String::from_utf8_lossy(pattern).into_owned(),
            color: *color,
            original: Some(tag.clone()),
        })
    }

    fn save(&self) -> nbtx::Compound {
        let mut tag = self.original.clone().unwrap_or_default();
        tag.insert(COLOR.into(), nbtx::Value::Int(self.color));
        tag.insert(PATTERN.into(), nbtx::Value::String(self.pattern.as_str().into()));
        tag
    }
}

fn layers(tag: &nbtx::Compound) -> Vec<BannerLayer> {
    match tag.get(PATTERNS.as_bytes()) {
        Some(nbtx::Value::List(nbtx::ValueList::Compound(entries))) => entries.iter().take(MAX_LAYERS).filter_map(BannerLayer::load).collect(),
        _ => Vec::new(),
    }
}

fn int(tag: &nbtx::Compound, key: &str) -> Option<i32> {
    match tag.get(key.as_bytes()) {
        Some(nbtx::Value::Int(value)) => Some(*value),
        _ => None,
    }
}

#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct Banner {
    pub base: i32,
    pub kind: i32,
    pub layers: Vec<BannerLayer>,
    pub name: Option<String>,
}

fn name(tag: &nbtx::Compound) -> Option<String> {
    match tag.get(CUSTOM_NAME.as_bytes()) {
        Some(nbtx::Value::String(value)) => Some(value.to_string()),
        _ => None,
    }
}

impl Banner {
    pub fn load(_: &BannerComponent, stored: &Stored, _: ()) -> Option<Self> {
        let Some(nbt) = stored.nbt else { return Some(Self::default()) };
        Some(Self {
            base: int(nbt, BASE).unwrap_or(0),
            kind: int(nbt, TYPE).unwrap_or(0),
            layers: layers(nbt),
            name: name(nbt),
        })
    }

    pub fn save(&self, tag: &mut nbtx::Compound, _: ()) {
        tag.insert(BASE.into(), nbtx::Value::Int(self.base));
        tag.insert(TYPE.into(), nbtx::Value::Int(self.kind));
        if !self.layers.is_empty() {
            let entries = self.layers.iter().map(BannerLayer::save).collect();
            tag.insert(PATTERNS.into(), nbtx::Value::List(nbtx::ValueList::Compound(entries)));
        }
    }

    pub fn from_item(stack: &ItemStack) -> Self {
        let aux = (stack.meta & COLOR_MASK) as i32;
        let Some(nbtx::Value::Compound(extra)) = stack.data.as_ref().and_then(|data| data.extra.as_ref()) else {
            return Self { base: aux, ..Self::default() };
        };
        Self {
            base: int(extra, BASE).unwrap_or(aux),
            kind: int(extra, TYPE).unwrap_or(0),
            layers: layers(extra),
            name: None,
        }
    }

    pub fn to_item(&self, item: i16) -> ItemStack {
        let mut extra = nbtx::Compound::new();
        extra.insert(TYPE.into(), nbtx::Value::Int(self.kind));
        if !self.layers.is_empty() {
            let entries = self.layers.iter().map(BannerLayer::save).collect();
            extra.insert(PATTERNS.into(), nbtx::Value::List(nbtx::ValueList::Compound(entries)));
        }
        ItemStack {
            id: item,
            count: 1,
            meta: self.base as u32 & COLOR_MASK,
            block_runtime_id: 0,
            data: None,
        }
        .with_data(Some(ItemData {
            extra: Some(nbtx::Value::Compound(extra)),
            custom_name: self.name.clone(),
            ..ItemData::default()
        }))
    }
}

pub struct BannerPlugin;

impl Plugin for BannerPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            BlockEntityPlugin::<BannerComponent, Banner>::new(Banner::load, Banner::save),
            BlockEntitySyncPlugin::<Banner>::default(),
        ))
        .add_observer(orient_banners)
        .add_observer(drop_banner)
        .add_systems(Players, carry_item_patterns.in_set(BlockEditStage::Done));
    }
}

pub fn standing_rotation(yaw: f32) -> i32 {
    ((yaw + 180.0) * ROTATION_STEPS / 360.0 + 0.5).floor() as i32 & 15
}

fn oriented(blocks: &BlockRegistry, face: i32, yaw: f32) -> Option<BlockId> {
    match face {
        FACE_DOWN => None,
        FACE_UP => blocks.get_block_id_with_states(block_id::STANDING_BANNER, &[(GROUND_SIGN_DIRECTION, BlockState::Int(standing_rotation(yaw)))]),
        side => blocks.get_block_id_with_states(block_id::WALL_BANNER, &[(FACING_DIRECTION, BlockState::Int(side))]),
    }
}

pub fn orient_banners(mut edit: On<BlockEdit>, blocks: Res<BlockRegistry>, players: Query<&Transform>) {
    if edit.kind != BlockActionKind::Place || blocks.component::<BannerComponent>(edit.block_id).is_none() {
        return;
    }
    let Ok(transform) = players.get(edit.entity) else { return };
    match oriented(&blocks, edit.face, transform.rotation.y) {
        Some(block) => edit.block_id = block,
        None => edit.reject(RejectReason::Unsupported),
    }
}

pub fn carry_item_patterns(mut placed: MessageReader<BlockPlaced>, blocks: Res<BlockRegistry>, players: Query<&DimensionId>, at: BlockEntityAt, mut banners: Query<&mut Banner>) {
    for message in placed.read() {
        if blocks.component::<BannerComponent>(message.block_id).is_none() {
            continue;
        }
        let Ok(&dimension) = players.get(message.entity) else { continue };
        let Some(entity) = at.get(dimension, message.position) else { continue };
        if let Ok(mut banner) = banners.get_mut(entity) {
            *banner = Banner::from_item(&message.item);
        }
    }
}

pub fn drop_banner(
    destroyed: On<Insert<Destroyed>>,
    banners: Query<(&Banner, &BlockEntity, &BlockEntityOf, Has<DropsWithheld>)>,
    dimensions: Query<&Dimension>,
    items: Res<ItemRegistry>,
    mut server_state: ResMut<ServerState>,
    mut commands: Commands,
) {
    let Ok((banner, at, of, withheld)) = banners.get(destroyed.entity) else { return };
    if withheld {
        return;
    }
    let Ok(dimension) = dimensions.get(of.0) else { return };
    let Some(item) = items.get(BANNER_ITEM) else { return };
    spawn_item(
        &mut commands,
        &mut server_state,
        ItemEntity::new(banner.to_item(item)),
        at.pos.as_vec3() + Vec3::splat(0.5),
        dimension.id(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::prelude::World;

    fn layers_of(banner: &Banner) -> Vec<(String, i32)> {
        banner.layers.iter().map(|layer| (layer.pattern.clone(), layer.color)).collect()
    }

    #[test]
    fn the_standing_rotation_follows_the_player_yaw_in_sixteen_steps() {
        assert_eq!(standing_rotation(0.0), 8);
        assert_eq!(standing_rotation(180.0), 0);
        assert_eq!(standing_rotation(-90.0), 4);
        assert_eq!(standing_rotation(90.0), 12);
    }

    #[test]
    fn an_item_carries_its_base_colour_type_and_patterns_to_the_placed_banner_and_back() {
        let banner = Banner {
            base: 9,
            kind: 1,
            layers: vec![BannerLayer::new("bs", 15), BannerLayer::new("cre", 2)],
            name: None,
        };
        let item = banner.to_item(7);
        assert_eq!((item.id, item.count, item.meta), (7, 1, 9));
        let placed = Banner::from_item(&item);
        assert_eq!((placed.base, placed.kind), (9, 1));
        assert_eq!(layers_of(&placed), layers_of(&banner));
    }

    #[test]
    fn a_plain_item_places_a_banner_coloured_by_its_aux_value() {
        let plain = ItemStack {
            id: 7,
            count: 1,
            meta: 5,
            ..ItemStack::air()
        };
        assert_eq!(Banner::from_item(&plain), Banner { base: 5, ..Banner::default() });
    }

    #[test]
    fn a_banner_keeps_at_most_six_valid_layers_and_skips_malformed_ones() {
        let mut tag = nbtx::Compound::new();
        let mut entries: Vec<nbtx::Compound> = (0..8).map(|index| BannerLayer::new(format!("p{index}"), index).save()).collect();
        entries.insert(0, nbtx::Compound::new());
        tag.insert(PATTERNS.into(), nbtx::Value::List(nbtx::ValueList::Compound(entries)));
        assert_eq!(layers(&tag).len(), 5);
    }

    fn banner_broken(withheld: bool) -> (World, Vec<ItemStack>) {
        use crate::level::block_entity::{block_entity_at, reconcile_block_entities, track_block_entity_chunks};
        use crate::level::levels;
        use crate::tests::{flat_dimension, spawn_level, store_block_entity};
        use bevy_ecs::system::RunSystemOnce;
        use glam::IVec3;

        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let (banner_block, air) = (blocks.get_block_id(block_id::STANDING_BANNER).unwrap(), blocks.air());
        let position = IVec3::new(3, 4, 3);
        let mut dimension = flat_dimension(&blocks);
        assert!(dimension.set_block(position.into(), 0, banner_block));
        let stored = Banner {
            base: 14,
            kind: 0,
            layers: vec![BannerLayer::new("ts", 6)],
            name: None,
        };
        let mut tag = nbtx::Compound::new();
        stored.save(&mut tag, ());
        tag.insert("CustomName".into(), nbtx::Value::String("Flag".into()));
        tag.insert("id".into(), nbtx::Value::String("Banner".into()));
        tag.insert("x".into(), nbtx::Value::Int(position.x));
        tag.insert("y".into(), nbtx::Value::Int(position.y));
        tag.insert("z".into(), nbtx::Value::Int(position.z));
        store_block_entity(&mut dimension, position, tag);

        let mut app = bevy_app::App::new();
        app.add_plugins(BlockEntityPlugin::<BannerComponent, Banner>::new(Banner::load, Banner::save));
        let mut world = std::mem::take(app.world_mut());
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        world.insert_resource(blocks);
        world.insert_resource(ServerState::new());
        world.add_observer(drop_banner);
        spawn_level(&mut world, dimension);
        track_block_entity_chunks(&mut world);
        let entity = block_entity_at(&world, DimensionId(0), position).unwrap();
        if withheld {
            world.entity_mut(entity).insert(DropsWithheld);
        }

        assert!(levels::dimension_mut(&mut world, DimensionId(0)).unwrap().set_block(position.into(), 0, air));
        reconcile_block_entities(&mut world);
        world.flush();

        let dropped = world.query::<&ItemEntity>().iter(&world).map(|item| item.stack().clone()).collect();
        (world, dropped)
    }

    #[test]
    fn a_broken_banner_drops_an_item_with_its_base_colour_and_patterns() {
        let (world, dropped) = banner_broken(false);
        let item = world.resource::<ItemRegistry>().get(BANNER_ITEM).unwrap();
        assert_eq!(dropped.len(), 1);
        assert_eq!((dropped[0].id, dropped[0].meta), (item, 14));
        assert_eq!(dropped[0].data.as_ref().and_then(|data| data.custom_name.as_deref()), Some("Flag"));
        let carried = Banner::from_item(&dropped[0]);
        assert_eq!((carried.base, carried.kind, layers_of(&carried)), (14, 0, vec![("ts".to_string(), 6)]));
    }

    #[test]
    fn a_banner_broken_with_its_drops_withheld_drops_nothing() {
        let (_, dropped) = banner_broken(true);
        assert!(dropped.is_empty());
    }

    #[test]
    fn the_clicked_face_chooses_a_standing_or_a_wall_banner() {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let state = |block: BlockId, key: &str| blocks.get_permutation(block).and_then(|permutation| permutation.get_state_value(key).cloned());
        assert!(oriented(&blocks, FACE_DOWN, 0.0).is_none());
        let standing = oriented(&blocks, FACE_UP, 0.0).expect("a standing banner");
        assert_eq!(blocks.get_permutation(standing).map(|permutation| permutation.get_identifier()), Some(block_id::STANDING_BANNER));
        assert_eq!(state(standing, GROUND_SIGN_DIRECTION), Some(BlockState::Int(8)));
        let wall = oriented(&blocks, 3, 0.0).expect("a wall banner");
        assert_eq!(blocks.get_permutation(wall).map(|permutation| permutation.get_identifier()), Some(block_id::WALL_BANNER));
        assert_eq!(state(wall, FACING_DIRECTION), Some(BlockState::Int(3)));
    }
}
