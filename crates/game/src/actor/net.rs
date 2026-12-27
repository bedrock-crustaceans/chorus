use crate::actor::item::ItemStackChanged;
use crate::actor::kind::{ActorFlag, ActorKind, ActorRegistry};
use crate::actor::orb::{ExperienceCollected, ExperienceOrb, ExperienceOrbChanged};
use crate::actor::properties::ActorProperties;
use crate::actor::storage::ActorIdentifier;
use crate::actor::viewers::{ActorBurningChanged, ActorHidden, ActorRemoved, ActorShown, ActorSwung, Audience, NetworkOffset, UnlistedFor, View, ViewAttempt, Viewers, ViewsChanged, is_listed_for};
use crate::command::permission::CommandPermission;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::item::ItemTaken;
use crate::item::item_entity::ItemEntity;
use crate::item::item_stack::ItemStack;
use crate::network::handler::play::PlayerConnectionChanged;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::player::identity::PlayerIdentity;
use crate::player::item_use::{ConsumingReported, ItemConsuming};
use crate::player::{ArmorChanged, NametagVisibility, PLAYER_EYE_HEIGHT, PlayerEmotes, PlayerFlags, SyncedEquipment, SyncedVisibleEffects};

use crate::inventory::{ARMOR_SIZE, PlayerInventory};
use crate::player::effect::sync::visible_effects_item;
use crate::player::skin::PlayerAppearance;
use crate::protocol::ProtoVersionPackets;
use crate::protocol::codec::ProtoCodec;
use crate::protocol::{BedrockProtocol, PacketReceived};
use crate::world::tnt::PrimedTnt;
use bedrock::protocol::v662::enums::BuildPlatform;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v662::packets::AddItemActorPacket;
use bedrock::protocol::v662::packets::AttributeEntry;
use bedrock::protocol::v662::packets::EmoteListPacket;
use bedrock::protocol::v662::packets::LevelEventPacket;
use bedrock::protocol::v662::packets::RemoveActorPacket;
use bedrock::protocol::v662::packets::SetActorDataPacket;
use bedrock::protocol::v662::packets::TakeItemActorPacket;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v662::types::ActorUniqueID;
use bedrock::protocol::v662::types::BlockPos;
use bedrock::protocol::v662::types::DataItem;
use bedrock::protocol::v662::types::PropertySyncData;
use bedrock::protocol::v671::packets::UpdatePlayerGameTypePacket;
use bedrock::protocol::v729::packets::EmotePacket;
use bedrock::protocol::v766::enums::LevelEvent;
use bedrock::protocol::v776::types::SerializedAbilitiesData;
use bedrock::protocol::v776::types::SerializedAbilitiesLayer;
use bedrock::protocol::v776::types::SerializedLayer;
use bedrock::protocol::v800::types::Color;
use bedrock::protocol::v898::packets::AnimatePacketAction;
use bedrock::protocol::v924::enums::ActorDataIDs;
use bedrock::protocol::v975::enums::ActorEvent;
use bedrock::protocol::v975::packets::MobEquipmentPacket;
use bedrock::protocol::v1001::packets::MobArmorEquipmentPacket;
use bedrock::protocol::v2168::enums::ActorFlags;
use bedrock::protocol::v2168::enums::DataItemType;
use bedrock::protocol::v2225::packets::AddActorPacket;
use bedrock::protocol::v2225::packets::AddPlayerListEntry;
use bedrock::protocol::v2225::packets::AddPlayerPacket;
use bedrock::protocol::v2225::packets::AnimatePacket;
use bedrock::protocol::v2225::packets::PlayerListEntry;
use bedrock::protocol::v2225::packets::PlayerListPacket;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::message::{MessageCursor, MessageReader, MessageWriter, Messages};
use bevy_ecs::prelude::{Changed, Entity, EntityRef, Has, Local, Query, QueryState, Res, With, Without, World};
use bevy_ecs::schedule::{IntoScheduleConfigs, ScheduleConfigs};
use bevy_ecs::system::ScheduleSystem;
use glam::Vec3;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

const MAX_EMOTE_LIST: usize = 32;
const MAX_EMOTE_DURATION: u32 = 1200;

type ActorEventPacket = <BedrockProtocol as ProtoVersionPackets>::ActorEventPacket;

pub fn send_to_viewers(viewers: &Viewers, sessions: &mut Query<&mut Session>, packet: &BedrockProtocol) {
    for &viewer in &viewers.0 {
        if let Ok(mut session) = sessions.get_mut(viewer) {
            session.send(packet.clone());
        }
    }
}

fn remove_packet(unique_id: i64) -> BedrockProtocol {
    BedrockProtocol::RemoveActorPacket(
        RemoveActorPacket {
            target_actor_id: ActorUniqueID(unique_id),
        }
        .into(),
    )
}

pub(crate) fn angle(degrees: f32) -> i8 {
    (degrees.rem_euclid(360.0) / 360.0 * 256.0) as i32 as i8
}

pub fn send_actor_hidden(mut reader: MessageReader<ActorHidden>, mut sessions: Query<&mut Session>) {
    for hidden in reader.read() {
        if let Ok(mut session) = sessions.get_mut(hidden.viewer) {
            session.send(remove_packet(hidden.unique_id));
        }
    }
}

pub fn send_actor_removed(mut reader: MessageReader<ActorRemoved>, mut sessions: Query<&mut Session>) {
    for removed in reader.read() {
        let packet = remove_packet(removed.unique_id);
        for &viewer in &removed.viewers {
            if let Ok(mut session) = sessions.get_mut(viewer) {
                session.send(packet.clone());
            }
        }
    }
}

pub fn send_item_taken(mut reader: MessageReader<ItemTaken>, viewers: Query<&Viewers>, mut sessions: Query<&mut Session>) {
    for taken in reader.read() {
        let Ok(viewers) = viewers.get(taken.item_entity) else {
            continue;
        };
        let packet = BedrockProtocol::TakeItemActorPacket(
            TakeItemActorPacket {
                item_runtime_id: ActorRuntimeID(taken.item_runtime_id),
                actor_runtime_id: ActorRuntimeID(taken.player_runtime_id),
            }
            .into(),
        );
        send_to_viewers(viewers, &mut sessions, &packet);
    }
}

pub fn send_item_stack_sizes(mut reader: MessageReader<ItemStackChanged>, viewers: Query<&Viewers>, mut sessions: Query<&mut Session>) {
    for changed in reader.read() {
        let Ok(viewers) = viewers.get(changed.item_entity) else {
            continue;
        };
        let packet = BedrockProtocol::ActorEventPacket(
            ActorEventPacket {
                target_runtime_id: ActorRuntimeID(changed.runtime_id),
                event_id: ActorEvent::UpdateStackSize,
                data: changed.count as i32,
                fire_at_position: None,
            }
            .into(),
        );
        send_to_viewers(viewers, &mut sessions, &packet);
    }
}

fn list_entry(identity: &PlayerIdentity, actor: &ActorId, appearance: &PlayerAppearance) -> PlayerListEntry<BedrockProtocol> {
    PlayerListEntry::Add(AddPlayerListEntry {
        uuid: identity.uuid(),
        target_actor_id: ActorUniqueID(actor.unique_id),
        player_name: identity.name().to_owned(),
        xbl_xuid: identity.xuid().to_owned(),
        play_fab_id: appearance.play_fab_id.clone(),
        platform_chat_id: String::new(),
        build_platform: BuildPlatform::Unknown(-1),
        serialized_skin: appearance.skin.clone(),
        is_teacher: false,
        is_host: false,
        is_sub_client: false,
        color: Color::deserialize(&mut [0u8; 4].as_slice()).expect("four bytes make a colour"),
    })
}

fn list_packet(entries: Vec<PlayerListEntry<BedrockProtocol>>) -> BedrockProtocol {
    BedrockProtocol::PlayerListPacket(PlayerListPacket { entries }.into())
}

pub fn player_list_systems() -> ScheduleConfigs<ScheduleSystem> {
    (send_player_lists_on_quit, review_player_lists, send_player_lists_on_join).chain()
}

pub fn send_player_lists_on_join(
    mut joins: MessageReader<PlayerConnectionChanged>,
    players: Query<(Entity, &PlayerIdentity, &ActorId, &PlayerAppearance, Option<&UnlistedFor>)>,
    mut sessions: Query<&mut Session>,
) {
    for message in joins.read() {
        let PlayerConnectionChanged::Joined { entity, .. } = message else { continue };
        let Ok((_, identity, actor, appearance, unlisted)) = players.get(*entity) else { continue };
        if !is_open(&sessions, *entity) {
            continue;
        }
        send_to_playing(
            players.iter().map(|(other, ..)| other).filter(|other| is_listed_for(unlisted, *other)),
            *entity,
            &mut sessions,
            &list_packet(vec![list_entry(identity, actor, appearance)]),
        );
        let listed = players
            .iter()
            .filter(|(other, .., unlisted)| is_listed_for(*unlisted, *entity) && is_open(&sessions, *other))
            .map(|(_, identity, actor, appearance, _)| list_entry(identity, actor, appearance))
            .collect();
        if let Ok(mut session) = sessions.get_mut(*entity) {
            session.send(list_packet(listed));
        }
    }
}

fn is_open(sessions: &Query<&mut Session>, player: Entity) -> bool {
    sessions.get(player).is_ok_and(|session| !session.is_closed())
}

fn send_to_playing(recipients: impl Iterator<Item = Entity>, except: Entity, sessions: &mut Query<&mut Session>, packet: &BedrockProtocol) {
    for other in recipients {
        if other != except
            && let Ok(mut session) = sessions.get_mut(other)
            && session.get_state() == SessionState::Play
        {
            session.send(packet.clone());
        }
    }
}

type Spawning = (
    &'static PlayerIdentity,
    &'static ActorId,
    &'static Transform,
    &'static PlayerAppearance,
    &'static Gamemode,
    &'static PlayerInventory,
    &'static PlayerFlags,
    Option<&'static CommandPermission>,
    Option<&'static ActorProperties>,
    &'static SyncedVisibleEffects,
    Option<&'static PlayerEmotes>,
);

pub fn send_player_spawns(mut reader: MessageReader<ActorShown>, players: Query<Spawning>, mut sessions: Query<&mut Session>) {
    for shown in reader.read() {
        let (Ok((identity, actor, transform, appearance, gamemode, inventory, flags, permission, properties, visible_effects, emotes)), Ok(mut session)) =
            (players.get(shown.actor), sessions.get_mut(shown.viewer))
        else {
            continue;
        };
        let feet = transform.position - Vec3::Y * PLAYER_EYE_HEIGHT;
        let rotation = transform.rotation;
        session.send(BedrockProtocol::AddPlayerPacket(
            AddPlayerPacket {
                uuid: identity.uuid(),
                player_name: identity.name().to_owned(),
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                platform_chat_id: String::new(),
                position: (feet.x, feet.y, feet.z),
                velocity: (transform.velocity.x, transform.velocity.y, transform.velocity.z),
                rotation: (rotation.x, rotation.y),
                y_head_rotation: rotation.y,
                carried_item: inventory.held_item().to_actor_descriptor(),
                player_game_type: gamemode.game_type(),
                entity_data: {
                    let mut items = flag_items(gamemode, flags);
                    if visible_effects.0 != 0 {
                        items.push(visible_effects_item(visible_effects.0));
                    }
                    items
                },
                synced_properties: properties.map_or_else(
                    || PropertySyncData {
                        int_entries_list: vec![],
                        float_entries_list: vec![],
                    },
                    ActorProperties::sync_data,
                ),
                abilities_data: SerializedAbilitiesData {
                    target_player_raw_id: actor.unique_id,
                    player_permissions: 1,
                    command_permissions: crate::protocol::permission::command_permission_level(permission.map_or(Default::default(), |permission| permission.0)),
                    layers: vec![SerializedLayer {
                        serialized_layer: SerializedAbilitiesLayer::Base,
                        abilities_set: 0,
                        ability_values: 0,
                        fly_speed: 0.05,
                        vertical_fly_speed: 1.0,
                        walk_speed: 0.1,
                    }],
                },
                actor_links: vec![],
                passenger_of_block_data: None,
                device_id: appearance.device_id.clone(),
                build_platform: BuildPlatform::Unknown(-1),
            }
            .into(),
        ));
        session.send(held_packet(actor, inventory.held_item(), inventory.held_slot()));
        let equipment = SyncedEquipment::of(inventory);
        if !equipment.offhand.is_empty() {
            session.send(offhand_packet(actor, &equipment.offhand));
        }
        session.send(armor_packet(actor, &equipment.armor));
        if let Some(emotes) = emotes
            && !emotes.0.is_empty()
        {
            session.send(emote_list_packet(actor, emotes.0.clone()));
        }
    }
}

const PLAYER_FLAG_SLEEP: i8 = 1 << 1;

fn flag_items(gamemode: &Gamemode, flags: &PlayerFlags) -> Vec<DataItem<BedrockProtocol>> {
    let (low, high) = flags.actor_flags();
    let mut items = vec![
        DataItem {
            data_item_id: ActorDataIDs::Reserved0,
            data_item_type: DataItemType::Int64(gamemode.actor_flags() | low),
        },
        DataItem {
            data_item_id: ActorDataIDs::Reserved092,
            data_item_type: DataItemType::Int64(high),
        },
    ];
    items.push(DataItem {
        data_item_id: ActorDataIDs::PlayerFlags,
        data_item_type: DataItemType::Byte(if flags.sleeping.is_some() { PLAYER_FLAG_SLEEP } else { 0 }),
    });
    items.push(DataItem {
        data_item_id: ActorDataIDs::NametagAlwaysShow,
        data_item_type: DataItemType::Byte(i8::from(flags.nametag == NametagVisibility::Always)),
    });
    if let Some(bed) = flags.sleeping {
        items.push(DataItem {
            data_item_id: ActorDataIDs::BedPosition,
            data_item_type: DataItemType::Pos(BlockPos { x: bed.x, y: bed.y, z: bed.z }),
        });
    }
    items
}

pub fn flags_packet(actor: &ActorId, gamemode: &Gamemode, flags: &PlayerFlags) -> BedrockProtocol {
    BedrockProtocol::SetActorDataPacket(
        SetActorDataPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            actor_data: flag_items(gamemode, flags),
            synced_properties: PropertySyncData {
                int_entries_list: vec![],
                float_entries_list: vec![],
            },
            tick: 0,
        }
        .into(),
    )
}

pub(crate) fn held_packet(actor: &ActorId, item: &ItemStack, slot: u8) -> BedrockProtocol {
    equipment_packet(actor, item, slot, ContainerID::INVENTORY)
}

fn offhand_packet(actor: &ActorId, item: &ItemStack) -> BedrockProtocol {
    equipment_packet(actor, item, 0, ContainerID::OFFHAND)
}

fn equipment_packet(actor: &ActorId, item: &ItemStack, slot: u8, container_id: ContainerID) -> BedrockProtocol {
    BedrockProtocol::MobEquipmentPacket(
        MobEquipmentPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            item: item.to_descriptor(None),
            slot: slot as i8,
            selected_slot: slot as i8,
            container_id,
        }
        .into(),
    )
}

pub(crate) fn armor_packet(actor: &ActorId, armor: &[ItemStack; ARMOR_SIZE]) -> BedrockProtocol {
    BedrockProtocol::MobArmorEquipmentPacket(
        MobArmorEquipmentPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            head: armor[0].to_descriptor(None),
            torso: armor[1].to_descriptor(None),
            legs: armor[2].to_descriptor(None),
            feet: armor[3].to_descriptor(None),
            body: ItemStack::air().to_descriptor(None),
        }
        .into(),
    )
}

pub fn broadcast_player_flags(changed: Query<(&ActorId, &Gamemode, &PlayerFlags, &Viewers), Changed<PlayerFlags>>, mut sessions: Query<&mut Session>) {
    for (actor, gamemode, flags, viewers) in &changed {
        send_to_viewers(viewers, &mut sessions, &flags_packet(actor, gamemode, flags));
    }
}

fn same_piece(before: &ItemStack, after: &ItemStack) -> bool {
    before.id == after.id && before.meta == after.meta
}

pub fn broadcast_equipment(
    mut changed: Query<(Entity, &ActorId, &PlayerInventory, &Viewers, &mut SyncedEquipment), Changed<PlayerInventory>>,
    mut sessions: Query<&mut Session>,
    mut armor_changes: MessageWriter<ArmorChanged>,
) {
    for (entity, actor, inventory, viewers, mut synced) in &mut changed {
        let current = SyncedEquipment::of(inventory);
        if current == *synced {
            continue;
        }
        if current.held != synced.held || current.held_slot != synced.held_slot {
            send_to_viewers(viewers, &mut sessions, &held_packet(actor, &current.held, current.held_slot));
        }
        if current.offhand != synced.offhand {
            send_to_viewers(viewers, &mut sessions, &offhand_packet(actor, &current.offhand));
        }
        if current.armor != synced.armor {
            send_to_viewers(viewers, &mut sessions, &armor_packet(actor, &current.armor));
            if !synced.is_added() {
                for (slot, (before, after)) in synced.armor.iter().zip(&current.armor).enumerate() {
                    if !same_piece(before, after) {
                        armor_changes.write(ArmorChanged { entity, slot, stack: after.clone() });
                    }
                }
            }
        }
        *synced = current;
    }
}

pub fn broadcast_swings(mut reader: MessageReader<PacketReceived<AnimatePacket<BedrockProtocol>>>, players: Query<(&ActorId, &Viewers, Has<Dead>)>, mut sessions: Query<&mut Session>) {
    let mut swung = HashSet::new();
    for message in reader.read() {
        let packet = &message.packet;
        if !matches!(packet.action, AnimatePacketAction::Swing) || !swung.insert((message.entity, packet.hand)) {
            continue;
        }
        let Ok((actor, viewers, dead)) = players.get(message.entity) else { continue };
        if dead || !sessions.get(message.entity).is_ok_and(|session| session.get_state() == SessionState::Play) {
            continue;
        }
        let swing = BedrockProtocol::AnimatePacket(
            AnimatePacket {
                action: AnimatePacketAction::Swing,
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                data: 0.0,
                swing_source: packet.swing_source.clone(),
                hand: packet.hand,
            }
            .into(),
        );
        send_to_viewers(viewers, &mut sessions, &swing);
    }
}

fn emote_list_packet(actor: &ActorId, emote_piece_ids: Vec<Uuid>) -> BedrockProtocol {
    BedrockProtocol::EmoteListPacket(
        EmoteListPacket {
            runtime_id: ActorRuntimeID(actor.runtime_id),
            emote_piece_ids,
        }
        .into(),
    )
}

pub fn handle_emote_lists(
    mut reader: MessageReader<PacketReceived<EmoteListPacket<BedrockProtocol>>>,
    mut players: Query<(&ActorId, &mut PlayerEmotes, Option<&Viewers>)>,
    mut sessions: Query<&mut Session>,
) {
    for message in reader.read() {
        let packet = &message.packet;
        if packet.emote_piece_ids.len() > MAX_EMOTE_LIST {
            continue;
        }
        let Ok((actor, mut emotes, viewers)) = players.get_mut(message.entity) else { continue };
        if !sessions.get(message.entity).is_ok_and(|session| session.get_state() == SessionState::Play) {
            continue;
        }
        let mut pieces = Vec::with_capacity(packet.emote_piece_ids.len());
        for &id in &packet.emote_piece_ids {
            if !id.is_nil() && !pieces.contains(&id) {
                pieces.push(id);
            }
        }
        if emotes.0 == pieces {
            continue;
        }
        emotes.0 = pieces;
        if let Some(viewers) = viewers {
            send_to_viewers(viewers, &mut sessions, &emote_list_packet(actor, emotes.0.clone()));
        }
    }
}

pub fn broadcast_emotes(mut reader: MessageReader<PacketReceived<EmotePacket<BedrockProtocol>>>, players: Query<(&ActorId, &PlayerIdentity, &Viewers, Has<Dead>)>, mut sessions: Query<&mut Session>) {
    for message in reader.read() {
        let packet = &message.packet;
        let Ok(emote_id) = Uuid::try_parse(&packet.emote_id) else { continue };
        if emote_id.is_nil() {
            continue;
        }
        let Ok((actor, identity, viewers, dead)) = players.get(message.entity) else { continue };
        if dead || !sessions.get(message.entity).is_ok_and(|session| session.get_state() == SessionState::Play) {
            continue;
        }
        let emote = BedrockProtocol::EmotePacket(
            EmotePacket {
                actor_runtime_id: ActorRuntimeID(actor.runtime_id),
                emote_id: emote_id.hyphenated().to_string(),
                emote_duration: packet.emote_duration.min(MAX_EMOTE_DURATION),
                xuid: identity.xuid().to_owned(),
                platform_id: String::new(),
                flags: packet.flags.clone(),
            }
            .into(),
        );
        send_to_viewers(viewers, &mut sessions, &emote);
    }
}

/// Tells everyone still watching a player that its game mode changed. Viewers who should no longer
/// see it are already gone by now, `update_viewers` takes care of that.
pub fn broadcast_gamemode_changes(changed: Query<(&ActorId, &Gamemode, &Viewers), Changed<Gamemode>>, mut sessions: Query<&mut Session>) {
    for (actor, gamemode, viewers) in &changed {
        let packet = BedrockProtocol::UpdatePlayerGameTypePacket(
            UpdatePlayerGameTypePacket {
                player_game_type: gamemode.game_type(),
                target_player: ActorUniqueID(actor.unique_id),
                tick: 0,
            }
            .into(),
        );
        send_to_viewers(viewers, &mut sessions, &packet);
    }
}

pub fn send_player_lists_on_quit(
    mut quits: MessageReader<PlayerConnectionChanged>,
    leaving: Query<(&ActorId, &PlayerIdentity, Option<&Viewers>, Option<&UnlistedFor>)>,
    players: Query<Entity, With<PlayerIdentity>>,
    mut sessions: Query<&mut Session>,
) {
    for message in quits.read() {
        let PlayerConnectionChanged::Quit { entity, .. } = message else { continue };
        let Ok((actor, identity, viewers, unlisted)) = leaving.get(*entity) else { continue };
        if let Some(viewers) = viewers {
            send_to_viewers(viewers, &mut sessions, &remove_packet(actor.unique_id));
        }
        let listing = players.iter().filter(|other| is_listed_for(unlisted, *other));
        send_to_playing(listing, *entity, &mut sessions, &list_packet(vec![PlayerListEntry::Remove { uuid: identity.uuid() }]));
    }
}

/// Asks who may have whom on the player list. Who joined gets a whole list afterwards.
pub fn review_player_lists(
    world: &mut World,
    mut changed: Local<MessageCursor<ViewsChanged>>,
    mut connections: Local<MessageCursor<PlayerConnectionChanged>>,
    players: &mut QueryState<Entity, With<PlayerIdentity>>,
) {
    let joined: HashSet<Entity> = connections
        .read(world.resource::<Messages<PlayerConnectionChanged>>())
        .filter_map(|change| match change {
            PlayerConnectionChanged::Joined { entity, .. } => Some(*entity),
            _ => None,
        })
        .collect();
    let mut reviewed: HashSet<Entity> = changed.read(world.resource::<Messages<ViewsChanged>>()).map(|changed| changed.entity).collect();
    reviewed.extend(&joined);
    if reviewed.is_empty() {
        return;
    }
    let players: Vec<Entity> = players.iter(world).collect();
    let mut updates: HashMap<Entity, Vec<PlayerListEntry<BedrockProtocol>>> = HashMap::new();
    for &player in &players {
        let mut unlisted = world.get::<UnlistedFor>(player).map(|unlisted| unlisted.0.clone()).unwrap_or_default();
        let before = unlisted.clone();
        unlisted.retain(|viewer| players.contains(viewer));
        for &viewer in &players {
            if viewer == player || !(reviewed.contains(&player) || reviewed.contains(&viewer)) {
                continue;
            }
            let mut attempt = ViewAttempt::new(player, viewer, View::List);
            world.trigger_ref(&mut attempt);
            let refused = attempt.is_cancelled();
            let has_changed = if refused { unlisted.insert(viewer) } else { unlisted.remove(&viewer) };
            if has_changed
                && !joined.contains(&player)
                && !joined.contains(&viewer)
                && let Some(entry) = list_change(world, player, refused)
            {
                updates.entry(viewer).or_default().push(entry);
            }
        }
        if unlisted != before
            && let Ok(mut player) = world.get_entity_mut(player)
        {
            player.insert(UnlistedFor(unlisted));
        }
    }
    for (viewer, entries) in updates {
        if let Some(mut session) = world.get_mut::<Session>(viewer)
            && session.get_state() == SessionState::Play
        {
            session.send(list_packet(entries));
        }
    }
}

/// Clients take skins from the list, so nobody is taken off it and put back without need.
fn list_change(world: &World, player: Entity, refused: bool) -> Option<PlayerListEntry<BedrockProtocol>> {
    let identity = world.get::<PlayerIdentity>(player)?;
    if refused {
        return Some(PlayerListEntry::Remove { uuid: identity.uuid() });
    }
    Some(list_entry(identity, world.get::<ActorId>(player)?, world.get::<PlayerAppearance>(player)?))
}

fn data_packet(actor: &ActorId, properties: &ActorProperties) -> BedrockProtocol {
    BedrockProtocol::SetActorDataPacket(
        SetActorDataPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            actor_data: vec![],
            synced_properties: properties.sync_data(),
            tick: 0,
        }
        .into(),
    )
}

pub fn broadcast_property_changes(changed: Query<(Entity, &ActorId, &ActorProperties, Option<&Viewers>), Changed<ActorProperties>>, mut sessions: Query<&mut Session>) {
    for (entity, actor, properties, viewers) in &changed {
        if properties.is_empty() {
            continue;
        }
        let packet = data_packet(actor, properties);
        if let Some(viewers) = viewers {
            send_to_viewers(viewers, &mut sessions, &packet);
        }
        let already_sent = viewers.is_some_and(|viewers| viewers.0.contains(&entity));
        if !already_sent
            && let Ok(mut session) = sessions.get_mut(entity)
            && session.get_state() == SessionState::Play
        {
            session.send(packet);
        }
    }
}

fn flag_bit(flag: &ActorFlag) -> i64 {
    let wire = match flag {
        ActorFlag::Gravity => ActorFlags::HasGravity,
        ActorFlag::Collision => ActorFlags::HasCollision,
        ActorFlag::Breathing => ActorFlags::Breathing,
        ActorFlag::Walking => ActorFlags::CanWalk,
        ActorFlag::Ignited => ActorFlags::Ignited,
    };
    1i64 << wire as i64
}

fn kind_flag_bits(kind: &ActorKind) -> i64 {
    kind.flags.iter().fold(0i64, |bits, flag| bits | flag_bit(flag))
}

fn data_item(id: ActorDataIDs, value: DataItemType<BedrockProtocol>) -> DataItem<BedrockProtocol> {
    DataItem {
        data_item_id: id,
        data_item_type: value,
    }
}

fn default_metadata(kind: &ActorKind) -> Vec<DataItem<BedrockProtocol>> {
    vec![
        data_item(ActorDataIDs::Reserved0, DataItemType::Int64(kind_flag_bits(kind))),
        data_item(ActorDataIDs::Reserved038, DataItemType::Float(1.0)),
        data_item(ActorDataIDs::Reserved053, DataItemType::Float(kind.width)),
        data_item(ActorDataIDs::Reserved054, DataItemType::Float(kind.height)),
    ]
}

fn add_actor_packet(kind: &ActorKind, entity: EntityRef, extra_data: Option<DataItem<BedrockProtocol>>) -> Option<BedrockProtocol> {
    let (actor, transform) = (entity.get::<ActorId>()?, entity.get::<Transform>()?);
    let offset = entity.get::<NetworkOffset>().map_or(0.0, |offset| offset.0);
    let (position, velocity, rotation) = (transform.position + Vec3::Y * offset, transform.velocity, transform.rotation);
    let mut actor_data = default_metadata(kind);
    actor_data.extend(extra_data);
    Some(BedrockProtocol::AddActorPacket(
        AddActorPacket {
            target_actor_id: ActorUniqueID(actor.unique_id),
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            actor_type: kind.identifier.to_owned(),
            position: (position.x, position.y, position.z),
            velocity: (velocity.x, velocity.y, velocity.z),
            rotation: (rotation.x, rotation.y),
            y_head_rotation: rotation.y,
            y_body_rotation: rotation.y,
            attributes: kind
                .attributes
                .iter()
                .map(|attribute| AttributeEntry {
                    attribute_name: attribute.name.to_owned(),
                    min_value: attribute.min,
                    current_value: attribute.value,
                    max_value: attribute.max,
                })
                .collect(),
            actor_data,
            synced_properties: PropertySyncData {
                int_entries_list: vec![],
                float_entries_list: vec![],
            },
            actor_links: vec![],
            passenger_of_block_data: None,
        }
        .into(),
    ))
}

fn item_spawn_packet(entity: EntityRef) -> Option<BedrockProtocol> {
    let (item, actor, transform, offset) = (entity.get::<ItemEntity>()?, entity.get::<ActorId>()?, entity.get::<Transform>()?, entity.get::<NetworkOffset>()?);
    let position = transform.position;
    Some(BedrockProtocol::AddItemActorPacket(
        AddItemActorPacket {
            target_actor_id: ActorUniqueID(actor.unique_id),
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            item: item.stack().to_actor_descriptor(),
            position: (position.x, position.y + offset.0, position.z),
            velocity: (transform.velocity.x, transform.velocity.y, transform.velocity.z),
            entity_data: vec![],
            from_fishing: item.from_fishing,
        }
        .into(),
    ))
}

fn orb_value_item(value: i32) -> DataItem<BedrockProtocol> {
    data_item(ActorDataIDs::Value, DataItemType::Int(value))
}

fn spawn_packet(kind: &ActorKind, entity: EntityRef) -> Option<BedrockProtocol> {
    if entity.contains::<ItemEntity>() {
        return item_spawn_packet(entity);
    }
    if let Some(orb) = entity.get::<ExperienceOrb>() {
        return add_actor_packet(kind, entity, Some(orb_value_item(orb.value())));
    }
    if let Some(tnt) = entity.get::<PrimedTnt>() {
        return add_actor_packet(kind, entity, Some(data_item(ActorDataIDs::FuseTime, DataItemType::Int(tnt.fuse as i32))));
    }
    add_actor_packet(kind, entity, None)
}

pub fn send_actor_spawns(mut reader: MessageReader<ActorShown>, actors: Query<EntityRef, Without<Session>>, kinds: Res<ActorRegistry>, mut sessions: Query<&mut Session>) {
    for shown in reader.read() {
        let (Ok(entity), Ok(mut session)) = (actors.get(shown.actor), sessions.get_mut(shown.viewer)) else {
            continue;
        };
        let Some(kind) = entity.get::<ActorIdentifier>().and_then(|identifier| kinds.get(identifier.0)) else {
            continue;
        };
        if let Some(packet) = spawn_packet(kind, entity) {
            session.send(packet);
        }
    }
}

pub fn send_to_audience(audience: Audience, source: Entity, viewers: &Viewers, sessions: &mut Query<&mut Session>, packet: &BedrockProtocol) {
    if audience == Audience::ViewersAndSelf
        && let Ok(mut session) = sessions.get_mut(source)
    {
        session.send(packet.clone());
    }
    send_to_viewers(viewers, sessions, packet);
}

#[derive(bevy_ecs::message::Message, Clone, Debug)]
pub struct ActorEventEchoed {
    pub entity: Entity,
    pub event: ActorEvent,
    pub data: i32,
}

pub fn decode_reported_actor_events(
    mut reader: MessageReader<PacketReceived<ActorEventPacket>>,
    players: Query<(&ActorId, Has<Dead>)>,
    mut consuming: MessageWriter<ConsumingReported>,
    mut echoed: MessageWriter<ActorEventEchoed>,
) {
    for message in reader.read() {
        let packet = &message.packet;
        let Ok((actor, dead)) = players.get(message.entity) else { continue };
        if packet.target_runtime_id.0 != actor.runtime_id {
            continue;
        }
        match packet.event_id {
            ActorEvent::Feed => {
                consuming.write(ConsumingReported { entity: message.entity });
            }
            ActorEvent::NotifyTrade | ActorEvent::SummonAgent if !dead => {
                echoed.write(ActorEventEchoed {
                    entity: message.entity,
                    event: packet.event_id.clone(),
                    data: packet.data,
                });
            }
            _ => {}
        }
    }
}

pub fn send_echoed_actor_events(mut reader: MessageReader<ActorEventEchoed>, actors: Query<(&ActorId, &Viewers)>, mut sessions: Query<&mut Session>) {
    for echoed in reader.read() {
        let Ok((actor, viewers)) = actors.get(echoed.entity) else { continue };
        let packet = BedrockProtocol::ActorEventPacket(
            ActorEventPacket {
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                event_id: echoed.event.clone(),
                data: echoed.data,
                fire_at_position: None,
            }
            .into(),
        );
        send_to_audience(Audience::ViewersAndSelf, echoed.entity, viewers, &mut sessions, &packet);
    }
}

pub fn send_item_consuming(mut reader: MessageReader<ItemConsuming>, actors: Query<(&ActorId, &Viewers)>, mut sessions: Query<&mut Session>) {
    for consuming in reader.read() {
        let Ok((actor, viewers)) = actors.get(consuming.entity) else { continue };
        let packet = BedrockProtocol::ActorEventPacket(
            ActorEventPacket {
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                event_id: ActorEvent::Feed,
                data: (i32::from(consuming.item) << 16) | (consuming.meta & 0xffff) as i32,
                fire_at_position: None,
            }
            .into(),
        );
        send_to_audience(consuming.audience, consuming.entity, viewers, &mut sessions, &packet);
    }
}

pub fn send_actor_swings(mut reader: MessageReader<ActorSwung>, actors: Query<(&ActorId, &Viewers)>, mut sessions: Query<&mut Session>) {
    for swing in reader.read() {
        let Ok((actor, viewers)) = actors.get(swing.actor) else {
            continue;
        };
        let packet = BedrockProtocol::AnimatePacket(
            AnimatePacket {
                action: AnimatePacketAction::Swing,
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                data: 0.0,
                swing_source: None,
                hand: 0,
            }
            .into(),
        );
        send_to_viewers(viewers, &mut sessions, &packet);
    }
}

pub fn send_burning_changes(mut reader: MessageReader<ActorBurningChanged>, actors: Query<(&ActorId, &ActorIdentifier, &Viewers)>, kinds: Res<ActorRegistry>, mut sessions: Query<&mut Session>) {
    for change in reader.read() {
        let Ok((actor, identifier, viewers)) = actors.get(change.actor) else {
            continue;
        };
        let Some(kind) = kinds.get(identifier.0) else {
            continue;
        };
        let base = kind_flag_bits(kind);
        let flags = if change.burning { base | (1i64 << ActorFlags::OnFire as i64) } else { base };
        let packet = BedrockProtocol::SetActorDataPacket(
            SetActorDataPacket {
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                actor_data: vec![data_item(ActorDataIDs::Reserved0, DataItemType::Int64(flags))],
                synced_properties: PropertySyncData {
                    int_entries_list: vec![],
                    float_entries_list: vec![],
                },
                tick: 0,
            }
            .into(),
        );
        send_to_viewers(viewers, &mut sessions, &packet);
    }
}

pub fn send_fuse_times(primed: Query<(&ActorId, &PrimedTnt, &Viewers), Changed<PrimedTnt>>, mut sessions: Query<&mut Session>) {
    for (actor, tnt, viewers) in &primed {
        let packet = BedrockProtocol::SetActorDataPacket(
            SetActorDataPacket {
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                actor_data: vec![data_item(ActorDataIDs::FuseTime, DataItemType::Int(tnt.fuse as i32))],
                synced_properties: PropertySyncData {
                    int_entries_list: vec![],
                    float_entries_list: vec![],
                },
                tick: 0,
            }
            .into(),
        );
        send_to_viewers(viewers, &mut sessions, &packet);
    }
}

pub fn send_orb_value_changes(mut reader: MessageReader<ExperienceOrbChanged>, orbs: Query<(&ActorId, &Viewers)>, mut sessions: Query<&mut Session>) {
    for change in reader.read() {
        let Ok((actor, viewers)) = orbs.get(change.orb) else {
            continue;
        };
        let packet = BedrockProtocol::SetActorDataPacket(
            SetActorDataPacket {
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                actor_data: vec![orb_value_item(change.value)],
                synced_properties: PropertySyncData {
                    int_entries_list: vec![],
                    float_entries_list: vec![],
                },
                tick: 0,
            }
            .into(),
        );
        send_to_viewers(viewers, &mut sessions, &packet);
    }
}

pub fn send_experience_collected(mut reader: MessageReader<ExperienceCollected>, mut sessions: Query<&mut Session>) {
    for collected in reader.read() {
        let Ok(mut session) = sessions.get_mut(collected.player) else {
            continue;
        };
        let position = collected.position;
        session.send(BedrockProtocol::LevelEventPacket(
            LevelEventPacket {
                event_id: LevelEvent::SoundExperienceOrbPickup as i32,
                position: (position.x, position.y, position.z),
                data: 0,
            }
            .into(),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn always_show(flags: PlayerFlags) -> Option<i8> {
        flag_items(&Gamemode::Survival, &flags).into_iter().find_map(|item| match (item.data_item_id, item.data_item_type) {
            (ActorDataIDs::NametagAlwaysShow, DataItemType::Byte(value)) => Some(value),
            _ => None,
        })
    }

    #[test]
    fn a_sleeping_player_carries_the_sleep_player_flag_and_its_bed() {
        let items = |flags: PlayerFlags| {
            flag_items(&Gamemode::Survival, &flags)
                .into_iter()
                .filter_map(|item| match (item.data_item_id, item.data_item_type) {
                    (ActorDataIDs::PlayerFlags, DataItemType::Byte(value)) => Some((26, value as i32, 0)),
                    (ActorDataIDs::BedPosition, DataItemType::Pos(bed)) => Some((28, bed.x, bed.z)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(items(PlayerFlags::default()), vec![(26, 0, 0)]);
        let asleep = PlayerFlags {
            sleeping: Some(glam::IVec3::new(4, 64, -2)),
            ..PlayerFlags::default()
        };
        assert_eq!(items(asleep), vec![(26, 2, 0), (28, 4, -2)]);
    }

    #[test]
    fn name_tags_show_always_unless_set_to_hover() {
        assert_eq!(always_show(PlayerFlags::default()), Some(1));
        let hover = PlayerFlags {
            nametag: NametagVisibility::Hover,
            ..PlayerFlags::default()
        };
        assert_eq!(always_show(hover), Some(0));
    }

    fn session(key: &str) -> Session {
        Session::new(
            bevy_ecs::prelude::Entity::PLACEHOLDER,
            crate::network::transport::SessionId {
                transport: "test",
                key: std::sync::Arc::from(key),
                encryption: false,
            },
            crate::network::session::login::LoginConfig {
                options: bedrock::network::login::LoginOptions::default(),
                settings: bedrock::network::login::NetworkSettings::default(),
                encryption: false,
            },
            &crate::core::config::NetworkLimitsConfig::default(),
        )
    }

    fn event(entity: bevy_ecs::prelude::Entity, runtime_id: u64, event_id: ActorEvent) -> PacketReceived<ActorEventPacket> {
        PacketReceived {
            entity,
            sequence: 0,
            packet: ActorEventPacket {
                target_runtime_id: ActorRuntimeID(runtime_id),
                event_id,
                data: 0,
                fire_at_position: None,
            },
        }
    }

    #[test]
    fn only_events_for_the_players_own_actor_are_reported_or_echoed() {
        use bevy_ecs::system::RunSystemOnce;
        let mut world = bevy_ecs::world::World::new();
        world.init_resource::<bevy_ecs::message::Messages<PacketReceived<ActorEventPacket>>>();
        world.init_resource::<bevy_ecs::message::Messages<ConsumingReported>>();
        world.init_resource::<bevy_ecs::message::Messages<ActorEventEchoed>>();
        let eater = world.spawn(ActorId { unique_id: 1, runtime_id: 1 }).id();
        for (runtime_id, event_id) in [
            (1, ActorEvent::Feed),
            (2, ActorEvent::Feed),
            (1, ActorEvent::Hurt),
            (1, ActorEvent::NotifyTrade),
            (2, ActorEvent::SummonAgent),
        ] {
            world.write_message(event(eater, runtime_id, event_id));
        }
        world.run_system_once(decode_reported_actor_events).unwrap();

        let reported: Vec<_> = world.resource_mut::<bevy_ecs::message::Messages<ConsumingReported>>().drain().map(|report| report.entity).collect();
        assert_eq!(reported, vec![eater]);
        let echoed: Vec<_> = world
            .resource_mut::<bevy_ecs::message::Messages<ActorEventEchoed>>()
            .drain()
            .map(|echoed| (echoed.entity, matches!(echoed.event, ActorEvent::NotifyTrade)))
            .collect();
        assert_eq!(echoed, vec![(eater, true)]);
    }

    #[test]
    fn the_audience_decides_whether_the_source_gets_the_event() {
        use bevy_ecs::system::RunSystemOnce;
        for (audience, source_count) in [(Audience::ViewersAndSelf, 1), (Audience::Viewers, 0)] {
            let mut world = bevy_ecs::world::World::new();
            world.init_resource::<bevy_ecs::message::Messages<ItemConsuming>>();
            let viewer = world.spawn(session("viewer")).id();
            let eater = world.spawn((session("eater"), ActorId { unique_id: 1, runtime_id: 1 }, Viewers([viewer].into_iter().collect()))).id();
            world.write_message(ItemConsuming {
                entity: eater,
                item: 258,
                meta: 0,
                audience,
            });
            world.run_system_once(send_item_consuming).unwrap();

            assert_eq!(world.get::<Session>(eater).unwrap().queued().len(), source_count);
            let queued = world.get::<Session>(viewer).unwrap().queued();
            assert!(matches!(queued, [BedrockProtocol::ActorEventPacket(packet)] if matches!(packet.event_id, ActorEvent::Feed) && packet.data == 258 << 16));
        }
    }

    fn listed_player(world: &mut bevy_ecs::world::World, name: &str, unique_id: i64) -> Entity {
        use bevy_ecs::system::RunSystemOnce;
        let entity = world
            .spawn((
                session(name),
                PlayerIdentity::new(name.into(), String::new(), Some(&Uuid::from_u128(unique_id as u128).to_string())),
                ActorId {
                    unique_id,
                    runtime_id: unique_id as u64,
                },
                PlayerAppearance {
                    skin: crate::player::skin::default_skin(),
                    play_fab_id: String::new(),
                    device_id: String::new(),
                },
            ))
            .id();
        world
            .run_system_once(
                move |mut sessions: Query<&mut Session>, mut writer: MessageWriter<crate::network::session::state::SessionStateChanged>| {
                    sessions.get_mut(entity).unwrap().set_state(SessionState::Play, &mut writer);
                },
            )
            .unwrap();
        entity
    }

    fn list_changes(world: &bevy_ecs::world::World, entity: Entity) -> Vec<(bool, u128)> {
        world
            .get::<Session>(entity)
            .unwrap()
            .queued()
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::PlayerListPacket(packet) => Some(packet),
                _ => None,
            })
            .flat_map(|packet| packet.entries.clone())
            .map(|entry| match entry {
                PlayerListEntry::Add(entry) => (true, entry.uuid.as_u128()),
                PlayerListEntry::Remove { uuid } => (false, uuid.as_u128()),
            })
            .collect()
    }

    fn list_world() -> bevy_ecs::world::World {
        let mut world = bevy_ecs::world::World::new();
        world.init_resource::<bevy_ecs::message::Messages<crate::network::session::state::SessionStateChanged>>();
        world.init_resource::<bevy_ecs::message::Messages<PlayerConnectionChanged>>();
        world.init_resource::<bevy_ecs::message::Messages<ViewsChanged>>();
        world.add_observer(|mut attempt: bevy_ecs::prelude::On<ViewAttempt>, secrets: Query<&Secret>| {
            let is_secret = secrets.contains(attempt.entity);
            if is_secret && !secrets.get(attempt.viewer).is_ok_and(|secret| secret.sees_others) {
                attempt.cancel();
            }
        });
        world
    }

    #[derive(bevy_ecs::prelude::Component)]
    struct Secret {
        sees_others: bool,
    }

    fn set_secret(world: &mut World, player: Entity, secret: Option<Secret>) {
        let mut player = world.entity_mut(player);
        match secret {
            Some(secret) => player.insert(secret),
            None => player.remove::<Secret>(),
        };
        let entity = player.id();
        world.write_message(ViewsChanged { entity });
    }

    fn list_schedule() -> bevy_ecs::schedule::Schedule {
        let mut schedule = bevy_ecs::schedule::Schedule::default();
        schedule.add_systems(player_list_systems());
        schedule
    }

    #[test]
    fn joiners_list_themselves_and_refused_players_stay_off_the_lists_of_others() {
        let mut world = list_world();
        let secret = listed_player(&mut world, "secret", 1);
        world.entity_mut(secret).insert(Secret { sees_others: false });
        let other = listed_player(&mut world, "other", 2);
        let joiner = listed_player(&mut world, "joiner", 3);
        for (entity, name) in [(joiner, "joiner"), (secret, "secret")] {
            world.write_message(PlayerConnectionChanged::Joined { entity, name: name.into() });
        }
        list_schedule().run(&mut world);
        assert_eq!(list_changes(&world, joiner), vec![(true, 2), (true, 3)]);
        assert_eq!(list_changes(&world, other), vec![(true, 3)]);
        assert_eq!(list_changes(&world, secret), vec![(true, 3), (true, 2), (true, 3), (true, 1)]);
    }

    #[test]
    fn a_player_replacing_their_own_session_stays_listed() {
        let mut world = list_world();
        let earlier = listed_player(&mut world, "player", 1);
        let other = listed_player(&mut world, "other", 2);
        let later = listed_player(&mut world, "player", 1);
        world.get_mut::<Session>(earlier).unwrap().close(None);
        world.write_message(PlayerConnectionChanged::Joined { entity: later, name: "player".into() });
        world.write_message(PlayerConnectionChanged::Quit {
            entity: earlier,
            name: "player".into(),
        });
        let mut schedule = bevy_ecs::schedule::Schedule::default();
        schedule.add_systems(player_list_systems());
        schedule.run(&mut world);
        assert_eq!(list_changes(&world, other), vec![(false, 1), (true, 1)]);
        assert_eq!(list_changes(&world, later), vec![(false, 1), (true, 2), (true, 1)]);
    }

    #[test]
    fn refusing_unlists_the_player_and_allowing_lists_it_again() {
        let mut world = list_world();
        let mut schedule = list_schedule();
        let player = listed_player(&mut world, "player", 1);
        let other = listed_player(&mut world, "other", 2);
        set_secret(&mut world, player, Some(Secret { sees_others: false }));
        schedule.run(&mut world);
        schedule.run(&mut world);
        assert_eq!(list_changes(&world, other), vec![(false, 1)]);
        set_secret(&mut world, player, None);
        schedule.run(&mut world);
        assert_eq!(list_changes(&world, other), vec![(false, 1), (true, 1)]);
        assert!(list_changes(&world, player).is_empty());
    }

    #[test]
    fn a_later_spectator_lists_those_secret_before_it() {
        let mut world = list_world();
        let mut schedule = list_schedule();
        let first = listed_player(&mut world, "first", 1);
        let second = listed_player(&mut world, "second", 2);
        let living = listed_player(&mut world, "living", 3);
        set_secret(&mut world, first, Some(Secret { sees_others: true }));
        schedule.run(&mut world);
        set_secret(&mut world, second, Some(Secret { sees_others: true }));
        schedule.run(&mut world);
        assert!(list_changes(&world, first).is_empty());
        assert_eq!(list_changes(&world, second), vec![(false, 1), (true, 1)]);
        assert_eq!(list_changes(&world, living), vec![(false, 1), (false, 2)]);
        set_secret(&mut world, second, None);
        schedule.run(&mut world);
        assert!(list_changes(&world, first).is_empty());
        assert_eq!(list_changes(&world, second), vec![(false, 1), (true, 1), (false, 1)]);
        assert_eq!(list_changes(&world, living), vec![(false, 1), (false, 2), (true, 2)]);
    }

    #[test]
    fn players_secret_together_stay_listed_for_each_other() {
        let mut world = list_world();
        let players = [listed_player(&mut world, "first", 1), listed_player(&mut world, "second", 2)];
        for player in players {
            set_secret(&mut world, player, Some(Secret { sees_others: true }));
        }
        list_schedule().run(&mut world);
        for player in players {
            assert!(list_changes(&world, player).is_empty());
        }
    }

    #[test]
    fn refused_players_join_and_quit_on_the_lists_of_those_who_see_them() {
        let mut world = list_world();
        let mut schedule = list_schedule();
        let secret = listed_player(&mut world, "secret", 1);
        world.entity_mut(secret).insert(Secret { sees_others: true });
        let seer = listed_player(&mut world, "seer", 2);
        world.entity_mut(seer).insert(Secret { sees_others: true });
        let other = listed_player(&mut world, "other", 3);
        world.write_message(PlayerConnectionChanged::Joined {
            entity: secret,
            name: "secret".into(),
        });
        schedule.run(&mut world);
        world.write_message(PlayerConnectionChanged::Quit {
            entity: secret,
            name: "secret".into(),
        });
        schedule.run(&mut world);
        assert_eq!(list_changes(&world, seer), vec![(true, 1), (false, 1)]);
        assert!(list_changes(&world, other).is_empty());
    }

    fn playing_session(world: &mut bevy_ecs::world::World, entity: Entity, state: SessionState) {
        use bevy_ecs::system::RunSystemOnce;
        world
            .run_system_once(
                move |mut sessions: Query<&mut Session>, mut writer: MessageWriter<crate::network::session::state::SessionStateChanged>| {
                    sessions.get_mut(entity).unwrap().set_state(state.clone(), &mut writer);
                },
            )
            .unwrap();
    }

    #[test]
    fn emotes_broadcast_to_viewers_with_server_identity_and_never_echo_to_sender() {
        use bedrock::protocol::v729::packets::Flags;
        use bevy_ecs::system::RunSystemOnce;

        let mut world = bevy_ecs::world::World::new();
        world.init_resource::<bevy_ecs::message::Messages<crate::network::session::state::SessionStateChanged>>();
        world.init_resource::<bevy_ecs::message::Messages<PacketReceived<EmotePacket<BedrockProtocol>>>>();

        let viewer = world.spawn(session("viewer")).id();
        playing_session(&mut world, viewer, SessionState::Play);
        let outsider = world.spawn(session("outsider")).id();
        playing_session(&mut world, outsider, SessionState::Play);
        let sender = world
            .spawn((
                session("sender"),
                ActorId { unique_id: 7, runtime_id: 77 },
                PlayerIdentity::new("Steve".into(), "253500001".into(), None),
                Viewers([viewer].into_iter().collect()),
            ))
            .id();
        playing_session(&mut world, sender, SessionState::Play);

        world.write_message(PacketReceived {
            entity: sender,
            sequence: 1,
            packet: EmotePacket::<BedrockProtocol> {
                actor_runtime_id: ActorRuntimeID(999),
                emote_id: "4C8AE710-DF2E-47CD-814D-CC7BF21A3D67".into(),
                emote_duration: u32::MAX,
                xuid: "spoofed-xuid".into(),
                platform_id: "spoofed-platform".into(),
                flags: Flags::MuteEmoteChat,
            },
        });
        world.run_system_once(broadcast_emotes).unwrap();

        assert!(world.get::<Session>(sender).unwrap().queued().is_empty());
        assert!(world.get::<Session>(outsider).unwrap().queued().is_empty());
        let queued = world.get::<Session>(viewer).unwrap().queued();
        assert_eq!(queued.len(), 1);
        let BedrockProtocol::EmotePacket(packet) = &queued[0] else {
            panic!("expected EmotePacket");
        };
        assert_eq!(packet.actor_runtime_id.0, 77);
        assert_eq!(packet.emote_id, "4c8ae710-df2e-47cd-814d-cc7bf21a3d67");
        assert_eq!(packet.emote_duration, MAX_EMOTE_DURATION);
        assert_eq!(packet.xuid, "253500001");
        assert!(packet.platform_id.is_empty());
        assert!(matches!(packet.flags, Flags::MuteEmoteChat));
    }

    #[test]
    fn invalid_dead_and_pre_play_emotes_are_ignored() {
        use bedrock::protocol::v729::packets::Flags;
        use bevy_ecs::system::RunSystemOnce;

        let mut world = bevy_ecs::world::World::new();
        world.init_resource::<bevy_ecs::message::Messages<crate::network::session::state::SessionStateChanged>>();
        world.init_resource::<bevy_ecs::message::Messages<PacketReceived<EmotePacket<BedrockProtocol>>>>();

        let viewer = world.spawn(session("viewer")).id();
        playing_session(&mut world, viewer, SessionState::Play);
        let alive = world
            .spawn((
                session("alive"),
                ActorId { unique_id: 1, runtime_id: 11 },
                PlayerIdentity::new("Alive".into(), String::new(), None),
                Viewers([viewer].into_iter().collect()),
            ))
            .id();
        playing_session(&mut world, alive, SessionState::Play);
        let dead = world
            .spawn((
                session("dead"),
                ActorId { unique_id: 2, runtime_id: 12 },
                PlayerIdentity::new("Dead".into(), String::new(), None),
                Viewers([viewer].into_iter().collect()),
                Dead,
            ))
            .id();
        playing_session(&mut world, dead, SessionState::Play);
        let setup = world
            .spawn((
                session("setup"),
                ActorId { unique_id: 3, runtime_id: 13 },
                PlayerIdentity::new("Setup".into(), String::new(), None),
                Viewers([viewer].into_iter().collect()),
            ))
            .id();
        playing_session(&mut world, setup, SessionState::Setup);

        let valid_id = "4c8ae710-df2e-47cd-814d-cc7bf21a3d67";
        for (entity, emote_id) in [(alive, ""), (alive, "not-a-uuid"), (alive, "00000000-0000-0000-0000-000000000000"), (dead, valid_id), (setup, valid_id)] {
            world.write_message(PacketReceived {
                entity,
                sequence: 1,
                packet: EmotePacket::<BedrockProtocol> {
                    actor_runtime_id: ActorRuntimeID(0),
                    emote_id: emote_id.into(),
                    emote_duration: 60,
                    xuid: String::new(),
                    platform_id: String::new(),
                    flags: Flags::ServerSide,
                },
            });
        }
        world.run_system_once(broadcast_emotes).unwrap();

        assert!(world.get::<Session>(viewer).unwrap().queued().is_empty());
    }

    #[test]
    fn emote_lists_store_relay_to_viewers_and_replay_on_spawn() {
        use bevy_ecs::system::RunSystemOnce;

        let mut world = bevy_ecs::world::World::new();
        world.init_resource::<bevy_ecs::message::Messages<crate::network::session::state::SessionStateChanged>>();
        world.init_resource::<bevy_ecs::message::Messages<PacketReceived<EmoteListPacket<BedrockProtocol>>>>();
        world.init_resource::<bevy_ecs::message::Messages<ActorShown>>();

        let viewer = world.spawn(session("viewer")).id();
        playing_session(&mut world, viewer, SessionState::Play);
        let late_viewer = world.spawn(session("late")).id();
        playing_session(&mut world, late_viewer, SessionState::Play);
        let sender = world
            .spawn((
                session("sender"),
                ActorId { unique_id: 5, runtime_id: 55 },
                PlayerIdentity::new("Steve".into(), String::new(), None),
                Transform::at(Vec3::ZERO),
                PlayerAppearance {
                    skin: crate::player::skin::default_skin(),
                    play_fab_id: String::new(),
                    device_id: String::new(),
                },
                Gamemode::Survival,
                PlayerInventory::new(),
                PlayerFlags::default(),
                SyncedVisibleEffects::default(),
                PlayerEmotes::default(),
                Viewers([viewer].into_iter().collect()),
            ))
            .id();
        playing_session(&mut world, sender, SessionState::Setup);

        let a = Uuid::from_u128(1);
        let b = Uuid::from_u128(2);

        world.write_message(PacketReceived {
            entity: sender,
            sequence: 1,
            packet: EmoteListPacket::<BedrockProtocol> {
                runtime_id: ActorRuntimeID(999),
                emote_piece_ids: vec![a],
            },
        });
        world.run_system_once(handle_emote_lists).unwrap();
        world.resource_mut::<bevy_ecs::message::Messages<PacketReceived<EmoteListPacket<BedrockProtocol>>>>().clear();
        assert!(world.get::<PlayerEmotes>(sender).unwrap().0.is_empty());

        playing_session(&mut world, sender, SessionState::Play);
        world.write_message(PacketReceived {
            entity: sender,
            sequence: 2,
            packet: EmoteListPacket::<BedrockProtocol> {
                runtime_id: ActorRuntimeID(999),
                emote_piece_ids: (1..=(MAX_EMOTE_LIST + 1)).map(|i| Uuid::from_u128(i as u128)).collect(),
            },
        });
        world.run_system_once(handle_emote_lists).unwrap();
        world.resource_mut::<bevy_ecs::message::Messages<PacketReceived<EmoteListPacket<BedrockProtocol>>>>().clear();
        assert!(world.get::<PlayerEmotes>(sender).unwrap().0.is_empty());
        assert!(world.get::<Session>(viewer).unwrap().queued().is_empty());

        world.write_message(PacketReceived {
            entity: sender,
            sequence: 3,
            packet: EmoteListPacket::<BedrockProtocol> {
                runtime_id: ActorRuntimeID(999),
                emote_piece_ids: vec![Uuid::nil(), a, b, a],
            },
        });
        world.run_system_once(handle_emote_lists).unwrap();
        world.resource_mut::<bevy_ecs::message::Messages<PacketReceived<EmoteListPacket<BedrockProtocol>>>>().clear();
        assert_eq!(world.get::<PlayerEmotes>(sender).unwrap().0, vec![a, b]);
        assert!(world.get::<Session>(sender).unwrap().queued().is_empty());
        assert!(world.get::<Session>(late_viewer).unwrap().queued().is_empty());
        let queued = world.get::<Session>(viewer).unwrap().queued();
        assert!(matches!(queued, [BedrockProtocol::EmoteListPacket(packet)] if packet.runtime_id.0 == 55 && packet.emote_piece_ids == vec![a, b]));

        world.write_message(PacketReceived {
            entity: sender,
            sequence: 4,
            packet: EmoteListPacket::<BedrockProtocol> {
                runtime_id: ActorRuntimeID(55),
                emote_piece_ids: vec![a, b],
            },
        });
        world.run_system_once(handle_emote_lists).unwrap();
        world.resource_mut::<bevy_ecs::message::Messages<PacketReceived<EmoteListPacket<BedrockProtocol>>>>().clear();
        assert_eq!(world.get::<Session>(viewer).unwrap().queued().len(), 1);

        world.write_message(ActorShown { actor: sender, viewer: late_viewer });
        world.run_system_once(send_player_spawns).unwrap();
        let late_lists: Vec<_> = world
            .get::<Session>(late_viewer)
            .unwrap()
            .queued()
            .iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::EmoteListPacket(packet) => Some((packet.runtime_id.0, packet.emote_piece_ids.clone())),
                _ => None,
            })
            .collect();
        assert_eq!(late_lists, vec![(55, vec![a, b])]);

        world.write_message(PacketReceived {
            entity: sender,
            sequence: 5,
            packet: EmoteListPacket::<BedrockProtocol> {
                runtime_id: ActorRuntimeID(55),
                emote_piece_ids: vec![],
            },
        });
        world.run_system_once(handle_emote_lists).unwrap();
        world.resource_mut::<bevy_ecs::message::Messages<PacketReceived<EmoteListPacket<BedrockProtocol>>>>().clear();
        assert!(world.get::<PlayerEmotes>(sender).unwrap().0.is_empty());
        let queued = world.get::<Session>(viewer).unwrap().queued();
        assert!(matches!(queued, [_, BedrockProtocol::EmoteListPacket(packet)] if packet.emote_piece_ids.is_empty()));
    }

    #[test]
    fn the_offhand_is_shown_to_viewers_when_it_changes_and_when_they_come() {
        use bevy_ecs::system::RunSystemOnce;

        let mut world = bevy_ecs::world::World::new();
        world.init_resource::<bevy_ecs::message::Messages<crate::network::session::state::SessionStateChanged>>();
        world.init_resource::<bevy_ecs::message::Messages<ArmorChanged>>();
        world.init_resource::<bevy_ecs::message::Messages<ActorShown>>();
        let viewer = world.spawn(session("viewer")).id();
        let late_viewer = world.spawn(session("late")).id();
        for entity in [viewer, late_viewer] {
            playing_session(&mut world, entity, SessionState::Play);
        }
        let holder = world
            .spawn((
                ActorId { unique_id: 5, runtime_id: 55 },
                PlayerIdentity::new("Steve".into(), String::new(), None),
                Transform::at(Vec3::ZERO),
                PlayerAppearance {
                    skin: crate::player::skin::default_skin(),
                    play_fab_id: String::new(),
                    device_id: String::new(),
                },
                Gamemode::Survival,
                PlayerInventory::new(),
                PlayerFlags::default(),
                SyncedVisibleEffects::default(),
                SyncedEquipment::default(),
                Viewers([viewer].into_iter().collect()),
            ))
            .id();
        let offhands = |world: &bevy_ecs::world::World, viewer| -> Vec<u64> {
            let queued = world.get::<Session>(viewer).unwrap().queued();
            queued
                .iter()
                .filter_map(|packet| match packet {
                    BedrockProtocol::MobEquipmentPacket(packet) if packet.container_id == ContainerID::OFFHAND => Some(packet.target_runtime_id.0),
                    _ => None,
                })
                .collect()
        };

        world.run_system_once(broadcast_equipment).unwrap();
        assert!(offhands(&world, viewer).is_empty());
        let shield = ItemStack { id: 7, count: 1, ..ItemStack::air() };
        world.get_mut::<PlayerInventory>(holder).unwrap().offhand_mut().set(0, shield);
        world.run_system_once(broadcast_equipment).unwrap();
        world.run_system_once(broadcast_equipment).unwrap();
        assert_eq!(offhands(&world, viewer), [55]);

        world.write_message(ActorShown { actor: holder, viewer: late_viewer });
        world.run_system_once(send_player_spawns).unwrap();
        assert_eq!(offhands(&world, late_viewer), [55]);
    }

    #[test]
    fn swings_broadcast_to_viewers_with_server_runtime_id_and_reject_other_actions() {
        use bedrock::protocol::v898::packets::SwingSource;
        use bevy_ecs::system::RunSystemOnce;

        let mut world = bevy_ecs::world::World::new();
        world.init_resource::<bevy_ecs::message::Messages<crate::network::session::state::SessionStateChanged>>();
        world.init_resource::<bevy_ecs::message::Messages<PacketReceived<AnimatePacket<BedrockProtocol>>>>();

        let viewer = world.spawn(session("viewer")).id();
        playing_session(&mut world, viewer, SessionState::Play);
        let outsider = world.spawn(session("outsider")).id();
        playing_session(&mut world, outsider, SessionState::Play);
        let sender = world.spawn((session("sender"), ActorId { unique_id: 9, runtime_id: 99 }, Viewers([viewer].into_iter().collect()))).id();
        playing_session(&mut world, sender, SessionState::Play);
        let dead = world
            .spawn((session("dead"), ActorId { unique_id: 10, runtime_id: 100 }, Viewers([viewer].into_iter().collect()), Dead))
            .id();
        playing_session(&mut world, dead, SessionState::Play);
        let setup = world
            .spawn((session("setup"), ActorId { unique_id: 11, runtime_id: 101 }, Viewers([viewer].into_iter().collect())))
            .id();
        playing_session(&mut world, setup, SessionState::Setup);

        for (entity, action, hand, source) in [
            (sender, AnimatePacketAction::Swing, 1, Some(SwingSource::Attack)),
            (sender, AnimatePacketAction::Swing, 1, Some(SwingSource::Attack)),
            (sender, AnimatePacketAction::CriticalHit, 0, None),
            (sender, AnimatePacketAction::MagicCriticalHit, 0, None),
            (sender, AnimatePacketAction::WakeUp, 0, None),
            (sender, AnimatePacketAction::NoAction, 0, None),
            (dead, AnimatePacketAction::Swing, 0, None),
            (setup, AnimatePacketAction::Swing, 0, None),
        ] {
            world.write_message(PacketReceived {
                entity,
                sequence: 1,
                packet: AnimatePacket::<BedrockProtocol> {
                    action,
                    target_runtime_id: ActorRuntimeID(777),
                    data: 12.0,
                    swing_source: source,
                    hand,
                },
            });
        }
        world.run_system_once(broadcast_swings).unwrap();

        assert!(world.get::<Session>(sender).unwrap().queued().is_empty());
        assert!(world.get::<Session>(outsider).unwrap().queued().is_empty());
        let queued = world.get::<Session>(viewer).unwrap().queued();
        assert_eq!(queued.len(), 1);
        let BedrockProtocol::AnimatePacket(packet) = &queued[0] else {
            panic!("expected AnimatePacket");
        };
        assert!(matches!(packet.action, AnimatePacketAction::Swing));
        assert_eq!(packet.target_runtime_id.0, 99);
        assert_eq!(packet.data, 0.0);
        assert!(matches!(packet.swing_source, Some(SwingSource::Attack)));
        assert_eq!(packet.hand, 1);
    }
}
