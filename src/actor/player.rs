use crate::actor::properties::ActorProperties;
use crate::actor::viewers::{ActorShown, Viewers, send_to_viewers};
use crate::command::permission::CommandPermission;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::item::item_stack::ItemStack;
use crate::network::BedrockProtocol;
use crate::network::handler::PacketReceivedMessage;
use crate::network::handler::play::PlayerConnectionMessage;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::food::Eater;
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::player::identity::PlayerIdentity;
use crate::player::inventory::ARMOR_SIZE;
use crate::player::inventory::PlayerInventory;
use crate::player::skin::PlayerAppearance;
use crate::player::{PlayerFlags, SyncedEquipment};
use bedrock::protocol::codec::ProtoCodec;
use bedrock::protocol::v662::enums::BuildPlatform;
use bedrock::protocol::v662::enums::ContainerID;
use bedrock::protocol::v662::packets::{RemoveActorPacket, SetActorDataPacket};
use bedrock::protocol::v662::types::BlockPos;
use bedrock::protocol::v662::types::{ActorRuntimeID, ActorUniqueID, DataItem, PropertySyncData};
use bedrock::protocol::v671::packets::UpdatePlayerGameTypePacket;
use bedrock::protocol::v776::types::{SerializedAbilitiesData, SerializedAbilitiesLayer, SerializedLayer};
use bedrock::protocol::v800::types::Color;
use bedrock::protocol::v898::packets::AnimatePacketAction;
use bedrock::protocol::v924::enums::ActorDataIDs;
use bedrock::protocol::v975::packets::MobEquipmentPacket;
use bedrock::protocol::v1001::packets::MobArmorEquipmentPacket;
use bedrock::protocol::v2168::enums::DataItemType;
use bedrock::protocol::v2225::packets::AnimatePacket;
use bedrock::protocol::v2225::packets::{AddPlayerListEntry, AddPlayerPacket, PlayerListEntry, PlayerListPacket};
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Changed, Commands, Entity, Has, Query, With};

fn list_entry(identity: &PlayerIdentity, actor: &ActorId, appearance: &PlayerAppearance) -> PlayerListEntry<BedrockProtocol> {
    PlayerListEntry::Add(AddPlayerListEntry {
        uuid: appearance.uuid,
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

pub fn handle_player_joins(
    mut joins: MessageReader<PlayerConnectionMessage>,
    players: Query<(Entity, &PlayerIdentity, &ActorId, &PlayerAppearance)>,
    mut sessions: Query<&mut Session>,
    mut commands: Commands,
) {
    for message in joins.read() {
        let PlayerConnectionMessage::Joined { entity, .. } = message else { continue };
        let Ok((_, identity, actor, appearance)) = players.get(*entity) else { continue };
        commands.entity(*entity).insert(Viewers::default());
        let joined = list_packet(vec![list_entry(identity, actor, appearance)]);
        for (other, ..) in &players {
            if other != *entity
                && let Ok(mut session) = sessions.get_mut(other)
                && session.get_state() == SessionState::Play
            {
                session.send(joined.clone());
            }
        }
        let others = players
            .iter()
            .filter(|(other, ..)| *other != *entity)
            .map(|(_, identity, actor, appearance)| list_entry(identity, actor, appearance))
            .collect();
        if let Ok(mut session) = sessions.get_mut(*entity) {
            session.send(list_packet(others));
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
);

pub fn send_player_spawns(mut reader: MessageReader<ActorShown>, players: Query<Spawning>, mut sessions: Query<&mut Session>) {
    for shown in reader.read() {
        let (Ok((identity, actor, transform, appearance, gamemode, inventory, flags, permission, properties)), Ok(mut session)) = (players.get(shown.actor), sessions.get_mut(shown.viewer)) else {
            continue;
        };
        let (position, rotation) = (transform.position, transform.rotation);
        session.send(BedrockProtocol::AddPlayerPacket(
            AddPlayerPacket {
                uuid: appearance.uuid,
                player_name: identity.name().to_owned(),
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                platform_chat_id: String::new(),
                position: (position.x, position.y, position.z),
                velocity: (transform.velocity.x, transform.velocity.y, transform.velocity.z),
                rotation: (rotation.x, rotation.y),
                y_head_rotation: rotation.y,
                carried_item: inventory.held_item().to_actor_descriptor(),
                player_game_type: gamemode.game_type(),
                entity_data: flag_items(gamemode, flags),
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
                    command_permissions: permission.map_or(Default::default(), |permission| permission.0).into(),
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
        session.send(armor_packet(actor, &SyncedEquipment::of(inventory).armor));
    }
}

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
    if let Some(bed) = flags.sleeping {
        items.push(DataItem {
            data_item_id: ActorDataIDs::BedPosition,
            data_item_type: DataItemType::Pos(BlockPos { x: bed.x, y: bed.y, z: bed.z }),
        });
    }
    items
}

pub(crate) fn flags_packet(actor: &ActorId, gamemode: &Gamemode, flags: &PlayerFlags) -> BedrockProtocol {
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

fn held_packet(actor: &ActorId, item: &ItemStack, slot: u8) -> BedrockProtocol {
    BedrockProtocol::MobEquipmentPacket(
        MobEquipmentPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            item: item.to_descriptor(None),
            slot: slot as i8,
            selected_slot: slot as i8,
            container_id: ContainerID::INVENTORY,
        }
        .into(),
    )
}

fn armor_packet(actor: &ActorId, armor: &[ItemStack; ARMOR_SIZE]) -> BedrockProtocol {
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

pub fn sync_using_item(mut players: Query<(&Eater, &mut PlayerFlags), Changed<Eater>>) {
    for (eater, mut flags) in &mut players {
        let using = eater.0.is_some();
        if flags.using_item != using {
            flags.using_item = using;
        }
    }
}

pub fn broadcast_player_flags(changed: Query<(&ActorId, &Gamemode, &PlayerFlags, &Viewers), Changed<PlayerFlags>>, mut sessions: Query<&mut Session>) {
    for (actor, gamemode, flags, viewers) in &changed {
        send_to_viewers(viewers, &mut sessions, &flags_packet(actor, gamemode, flags));
    }
}

pub fn broadcast_equipment(mut changed: Query<(&ActorId, &PlayerInventory, &Viewers, &mut SyncedEquipment), Changed<PlayerInventory>>, mut sessions: Query<&mut Session>) {
    for (actor, inventory, viewers, mut synced) in &mut changed {
        let current = SyncedEquipment::of(inventory);
        if current == *synced {
            continue;
        }
        if current.held != synced.held || current.held_slot != synced.held_slot {
            send_to_viewers(viewers, &mut sessions, &held_packet(actor, &current.held, current.held_slot));
        }
        if current.armor != synced.armor {
            send_to_viewers(viewers, &mut sessions, &armor_packet(actor, &current.armor));
        }
        *synced = current;
    }
}

pub fn broadcast_swings(mut reader: MessageReader<PacketReceivedMessage>, players: Query<(&ActorId, &Viewers, Has<Dead>)>, mut sessions: Query<&mut Session>) {
    for message in reader.read() {
        let BedrockProtocol::AnimatePacket(packet) = &message.packet else { continue };
        if !matches!(packet.action, AnimatePacketAction::Swing) {
            continue;
        }
        let Ok((actor, viewers, dead)) = players.get(message.entity) else { continue };
        if dead || sessions.get(message.entity).is_ok_and(|session| session.get_state() != SessionState::Play) {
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

pub fn handle_player_quits(
    mut quits: MessageReader<PlayerConnectionMessage>,
    leaving: Query<(&ActorId, &PlayerAppearance, Option<&Viewers>)>,
    players: Query<Entity, With<PlayerIdentity>>,
    mut sessions: Query<&mut Session>,
) {
    for message in quits.read() {
        let PlayerConnectionMessage::Quit { entity, .. } = message else { continue };
        let Ok((actor, appearance, viewers)) = leaving.get(*entity) else { continue };
        if let Some(viewers) = viewers {
            let remove = BedrockProtocol::RemoveActorPacket(
                RemoveActorPacket {
                    target_actor_id: ActorUniqueID(actor.unique_id),
                }
                .into(),
            );
            send_to_viewers(viewers, &mut sessions, &remove);
        }
        let unlisted = list_packet(vec![PlayerListEntry::Remove { uuid: appearance.uuid }]);
        for player in &players {
            if player != *entity
                && let Ok(mut session) = sessions.get_mut(player)
                && session.get_state() == SessionState::Play
            {
                session.send(unlisted.clone());
            }
        }
    }
}
