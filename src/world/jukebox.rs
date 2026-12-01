use crate::Tick;
use crate::actor::item::spawn_item;
use crate::block::component::redstone_component::{RedstoneComponent, RedstoneDevice};
use crate::item::item_entity::ItemEntity;
use crate::item::item_registry::ItemRegistry;
use crate::item::item_stack::ItemStack;
use crate::level::BlockUpdatedMessage;
use crate::level::LevelSoundMessage;
use crate::level::level::Level;
use crate::player::gamemode::Gamemode;
use crate::redstone::inventory::ContainerChangedMessage;
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::GameSet;
use crate::server::ServerState;
use crate::server_auth::block::consume_held_item;
use crate::server_auth::inventory::PlayerInventory;
use crate::world::block_entity::BlockEntitySystems;
use crate::world::container::BlockEntityChangedMessage;
use crate::world::interaction::BlockUseMessage;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Query, Res, ResMut};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::{IVec3, Vec3};
use nbtx::{Compound, Value};

pub const RECORD_KEY: &str = "RecordItem";

const SOUND_RECORD: &str = "record.play";

pub struct JukeboxPlugin;

impl Plugin for JukeboxPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<BlockUseMessage>()
            .add_message::<LevelSoundMessage>()
            .add_message::<ContainerChangedMessage>()
            .add_message::<BlockEntityChangedMessage>()
            .add_message::<BlockUpdatedMessage>()
            .add_systems(Tick, use_jukebox.in_set(GameSet::Actors).after(BlockEntitySystems));
    }
}

pub fn record_in(tag: &Compound) -> Option<&str> {
    match tag.get(RECORD_KEY.as_bytes()) {
        Some(Value::Compound(record)) => match record.get("Name".as_bytes()) {
            Some(Value::String(name)) => std::str::from_utf8(name.as_ref()).ok(),
            _ => None,
        },
        _ => None,
    }
}

fn jukebox_tag(position: IVec3, record: Option<&str>) -> Value {
    let mut tag = Compound::new();
    tag.insert("id".into(), Value::String("Jukebox".into()));
    tag.insert("x".into(), Value::Int(position.x));
    tag.insert("y".into(), Value::Int(position.y));
    tag.insert("z".into(), Value::Int(position.z));
    tag.insert("isMovable".into(), Value::Byte(1));
    if let Some(name) = record {
        let mut stored = Compound::new();
        stored.insert("Name".into(), Value::String(name.into()));
        stored.insert("Count".into(), Value::Byte(1));
        stored.insert("Damage".into(), Value::Short(0));
        tag.insert(RECORD_KEY.into(), Value::Compound(stored));
    }
    Value::Compound(tag)
}

fn stored_record(level: &Level, dimension: i32, position: IVec3) -> Option<String> {
    match level.get_block_entity(dimension, position.x, position.y, position.z) {
        Some(Value::Compound(tag)) => record_in(tag).map(str::to_owned),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn use_jukebox(
    mut uses: MessageReader<BlockUseMessage>,
    blocks: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    mut level: ResMut<Level>,
    mut players: Query<(&mut PlayerInventory, &Gamemode)>,
    mut server_state: ResMut<ServerState>,
    mut sounds: MessageWriter<LevelSoundMessage>,
    mut changed: MessageWriter<ContainerChangedMessage>,
    mut entity_changed: MessageWriter<BlockEntityChangedMessage>,
    mut commands: Commands,
) {
    for message in uses.read() {
        let (dimension, position) = (message.dimension, message.position);
        let is_jukebox = level
            .get_block(dimension, position.x, position.y, position.z, 0)
            .is_some_and(|block| blocks.component::<RedstoneComponent>(block).is_some_and(|component| component.device == RedstoneDevice::Jukebox));
        if !is_jukebox {
            continue;
        }
        let center = position.as_vec3() + Vec3::splat(0.5);
        if let Some(record) = stored_record(&level, dimension, position) {
            level.set_block_entity(dimension, position.x, position.y, position.z, jukebox_tag(position, None));
            if let Some(id) = items.get(&record) {
                let stack = ItemStack {
                    id,
                    count: 1,
                    meta: 0,
                    block_runtime_id: 0,
                    data: None,
                };
                spawn_item(&mut commands, &mut server_state, ItemEntity::new(stack), center + Vec3::Y * 0.5, dimension);
            }
        } else if let Ok((mut inventory, gamemode)) = players.get_mut(message.entity) {
            let Some(name) = items.identifier(inventory.held_item().id).filter(|name| items.record_signal(name).is_some()).map(str::to_owned) else {
                continue;
            };
            level.set_block_entity(dimension, position.x, position.y, position.z, jukebox_tag(position, Some(&name)));
            if *gamemode != Gamemode::Creative {
                consume_held_item(&mut inventory);
            }
            sounds.write(LevelSoundMessage {
                dimension_id: dimension,
                name: SOUND_RECORD,
                position: center,
                data: 0,
            });
        } else {
            continue;
        }
        changed.write(ContainerChangedMessage { dimension_id: dimension, position });
        entity_changed.write(BlockEntityChangedMessage { dimension_id: dimension, position });
    }
}
