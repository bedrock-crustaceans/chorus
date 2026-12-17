use crate::actor::item::spawn_item;
use crate::block::component::record_player_component::RecordPlayerComponent;
use crate::block_edit::block_use::BlockUsed;
use crate::block_edit::consume_held_item;
use crate::inventory::PlayerInventory;
use crate::inventory::container::BlockContainerChanged;
use crate::item::item_entity::ItemEntity;
use crate::item::item_registry::ItemRegistry;
use crate::item::item_stack::ItemStack;
use crate::level::block_entity::{BlockEntity, BlockEntityAt, BlockEntityOf, BlockEntityPlugin, Destroyed};
use crate::level::{Dimension, DimensionAccess, Dimensions, LevelSoundRequest};
use crate::player::gamemode::Gamemode;
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::{PlayerStage, Players};
use crate::server::ServerState;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Commands, Insert, Query, Res, ResMut};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::{IVec3, Vec3};

pub use chorus_game::world::jukebox::*;

const SOUND_RECORD: &str = "record.play";

pub struct JukeboxPlugin;

impl Plugin for JukeboxPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(BlockEntityPlugin::<RecordPlayerComponent, Record>::new(Record::load, Record::save))
            .add_observer(drop_record)
            .add_systems(Players, use_jukebox.in_set(PlayerStage::Act));
    }
}

fn eject(commands: &mut Commands, server_state: &mut ServerState, record: &Record, position: IVec3, dimension: crate::level::DimensionId) {
    let stack = ItemStack { count: 1, ..record.disc.clone() };
    spawn_item(commands, server_state, ItemEntity::new(stack), position.as_vec3() + Vec3::new(0.5, 1.0, 0.5), dimension);
}

pub fn drop_record(
    destroyed: On<Insert<Destroyed>>,
    records: Query<(&Record, &BlockEntity, &BlockEntityOf)>,
    dimensions: Query<&Dimension>,
    mut server_state: ResMut<ServerState>,
    mut commands: Commands,
) {
    let Ok((record, at, of)) = records.get(destroyed.entity) else { return };
    let Ok(dimension) = dimensions.get(of.0) else { return };
    eject(&mut commands, &mut server_state, record, at.pos, dimension.id());
}

#[allow(clippy::too_many_arguments)]
pub fn use_jukebox(
    mut uses: MessageReader<BlockUsed>,
    blocks: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    level: Dimensions,
    at: BlockEntityAt,
    records: Query<&Record>,
    mut players: Query<(&mut PlayerInventory, &Gamemode)>,
    mut server_state: ResMut<ServerState>,
    mut sounds: MessageWriter<LevelSoundRequest>,
    mut changed: MessageWriter<BlockContainerChanged>,
    mut commands: Commands,
) {
    for message in uses.read() {
        let (dimension, position) = (message.dimension, message.position);
        let is_jukebox = level
            .get_block(dimension, position.into(), 0)
            .is_some_and(|block| blocks.component::<RecordPlayerComponent>(block).is_some());
        let Some(jukebox) = at.get(dimension, position).filter(|_| is_jukebox) else {
            continue;
        };
        let center = position.as_vec3() + Vec3::splat(0.5);
        if let Ok(record) = records.get(jukebox) {
            eject(&mut commands, &mut server_state, record, position, dimension);
            commands.entity(jukebox).remove::<Record>();
        } else if let Ok((mut inventory, gamemode)) = players.get_mut(message.entity) {
            let held = inventory.held_item().clone();
            if items.identifier(held.id).and_then(|name| items.record_signal(name)).is_none() {
                continue;
            }
            commands.entity(jukebox).insert(Record::new(ItemStack { count: 1, ..held }));
            if *gamemode != Gamemode::Creative {
                consume_held_item(&mut inventory);
            }
            sounds.write(LevelSoundRequest {
                dimension,
                name: SOUND_RECORD.into(),
                position: center,
                data: 0,
                source: None,
            });
        } else {
            continue;
        }
        changed.write(BlockContainerChanged { dimension_id: dimension, position });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level::block_entity::{block_entity_at, reconcile_block_entities, stored_nbt, track_block_entity_chunks};
    use crate::level::levels;
    use bevy_ecs::prelude::World;

    const AT: IVec3 = IVec3::new(4, 10, 4);

    fn jukebox_world(record: Option<&str>) -> World {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let mut level = crate::tests::flat_dimension(&blocks);
        let jukebox = blocks.get_block_id("minecraft:jukebox").unwrap();
        assert!(level.set_block(AT.into(), 0, jukebox));
        if let Some(name) = record {
            let mut tag = blocks
                .component::<crate::block::component::block_entity_component::BlockEntityComponent>(jukebox)
                .unwrap()
                .base_tag(AT.x, AT.y, AT.z);
            let mut disc = nbtx::Compound::new();
            disc.insert("Name".into(), nbtx::Value::String(name.into()));
            disc.insert("Count".into(), nbtx::Value::Byte(1));
            disc.insert("Damage".into(), nbtx::Value::Short(0));
            tag.insert("RecordItem".into(), nbtx::Value::Compound(disc));
            crate::tests::store_block_entity(&mut level, AT, tag);
        }
        let mut app = App::new();
        app.add_plugins(BlockEntityPlugin::<RecordPlayerComponent, Record>::new(Record::load, Record::save))
            .add_observer(drop_record);
        let mut world = std::mem::take(app.world_mut());
        crate::tests::spawn_level(&mut world, level);
        world.insert_resource(ItemRegistry::vanilla());
        world.insert_resource(blocks);
        world.insert_resource(ServerState::new());
        track_block_entity_chunks(&mut world);
        world
    }

    #[test]
    fn a_stored_disc_loads_saves_and_drops_when_the_jukebox_goes() {
        let mut world = jukebox_world(Some("minecraft:music_disc_cat"));
        let jukebox = block_entity_at(&world, crate::level::DimensionId(0), AT).expect("the jukebox has a block entity");
        let cat = world.resource::<ItemRegistry>().get("minecraft:music_disc_cat").unwrap();
        assert_eq!(world.get::<Record>(jukebox).map(|record| record.disc.id), Some(cat));
        let saved = stored_nbt(&mut world, jukebox).expect("the jukebox saves");
        assert!(matches!(saved.get("RecordItem".as_bytes()), Some(nbtx::Value::Compound(disc)) if disc.get("Name".as_bytes()) == Some(&nbtx::Value::String("minecraft:music_disc_cat".into()))));

        let air = world.resource::<BlockRegistry>().air();
        assert!(levels::dimension_mut(&mut world, crate::level::DimensionId(0)).unwrap().set_block(AT.into(), 0, air));
        reconcile_block_entities(&mut world);
        let mut dropped = world.query::<&ItemEntity>();
        assert_eq!(dropped.iter(&world).map(|item| item.stack().id).collect::<Vec<_>>(), vec![cat]);
    }

    #[test]
    fn an_empty_jukebox_has_no_record_and_drops_nothing() {
        let mut world = jukebox_world(None);
        let jukebox = block_entity_at(&world, crate::level::DimensionId(0), AT).expect("the jukebox has a block entity");
        assert!(world.get::<Record>(jukebox).is_none());
        let air = world.resource::<BlockRegistry>().air();
        assert!(levels::dimension_mut(&mut world, crate::level::DimensionId(0)).unwrap().set_block(AT.into(), 0, air));
        reconcile_block_entities(&mut world);
        assert_eq!(world.query::<&ItemEntity>().iter(&world).count(), 0);
    }
}
