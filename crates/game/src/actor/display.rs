use crate::actor::net::{armor_packet, held_packet, send_to_viewers};
use crate::actor::viewers::{ActorShown, Viewers};
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::inventory::ARMOR_SIZE;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::protocol::{BedrockProtocol, ProtoVersionPackets};
use crate::server::ServerState;
use bedrock::protocol::v662::enums::ActorFlags;
use bedrock::protocol::v662::packets::SetActorDataPacket;
use bedrock::protocol::v662::types::{ActorRuntimeID, ActorUniqueID, DataItem, PropertySyncData};
use bedrock::protocol::v924::enums::ActorDataIDs;
use bedrock::protocol::v2168::enums::DataItemType;
use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Changed, Commands, Component, Query};
use bevy_ecs::schedule::IntoScheduleConfigs;
use bevy_ecs::system::EntityCommands;
use glam::{Vec2, Vec3};

type AddActorPacket = <BedrockProtocol as ProtoVersionPackets>::AddActorPacket;
type Item = DataItem<BedrockProtocol>;

const TEXT_HEIGHT: f32 = 0.5;

#[derive(Component, Clone, Debug, PartialEq)]
pub struct DisplayActor {
    pub identifier: String,
    pub name: String,
    pub name_always_visible: bool,
    pub variant: Option<i32>,
    pub pose: Option<i32>,
    pub equipment: Option<Box<Equipment>>,
    pub flags: i64,
    pub scale: Option<f32>,
    pub bounds: Option<(f32, f32)>,
    pub npc: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Equipment {
    pub armor: [ItemStack; ARMOR_SIZE],
    pub held: ItemStack,
}

impl DisplayActor {
    pub fn new(identifier: impl Into<String>) -> Self {
        Self {
            identifier: identifier.into(),
            name: String::new(),
            name_always_visible: false,
            variant: None,
            pose: None,
            equipment: None,
            flags: 0,
            scale: None,
            bounds: None,
            npc: false,
        }
    }

    pub fn text(identifier: impl Into<String>, text: impl Into<String>) -> Self {
        let mut actor = Self::new(identifier).named(text);
        actor.flags |= flag(ActorFlags::NoAI);
        actor.bounds = Some((0.0, TEXT_HEIGHT));
        actor
    }

    pub fn named(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self.name_always_visible = true;
        self.flags |= flag(ActorFlags::CanShowName) | flag(ActorFlags::AlwaysShowName);
        self
    }

    pub fn variant(mut self, variant: i32) -> Self {
        self.variant = Some(variant);
        self
    }

    pub fn pose(mut self, pose: i32) -> Self {
        self.pose = Some(pose);
        self
    }

    pub fn scale(mut self, scale: f32) -> Self {
        self.scale = Some(scale);
        self
    }

    pub fn bounds(mut self, width: f32, height: f32) -> Self {
        self.bounds = Some((width, height));
        self
    }

    pub fn npc(mut self) -> Self {
        self.npc = true;
        self
    }

    pub fn equipped(mut self, equipment: Equipment) -> Self {
        self.equipment = Some(Box::new(equipment));
        self
    }

    fn data(&self) -> Vec<Item> {
        let mut items = vec![
            item(ActorDataIDs::Name, DataItemType::String(self.name.clone())),
            item(ActorDataIDs::NametagAlwaysShow, DataItemType::Byte(self.name_always_visible as i8)),
        ];
        if let Some(variant) = self.variant {
            items.push(item(ActorDataIDs::Variant, DataItemType::Int(variant)));
        }
        if self.flags != 0 {
            items.push(item(ActorDataIDs::Reserved0, DataItemType::Int64(self.flags)));
        }
        if let Some(scale) = self.scale {
            items.push(item(ActorDataIDs::Reserved038, DataItemType::Float(scale)));
        }
        if let Some((width, height)) = self.bounds {
            items.push(item(ActorDataIDs::Reserved053, DataItemType::Float(width)));
            items.push(item(ActorDataIDs::Reserved054, DataItemType::Float(height)));
        }
        if self.npc {
            items.extend(npc_data(self.variant.unwrap_or(0)));
        }
        if let Some(pose) = self.pose {
            items.push(item(ActorDataIDs::PoseIndex, DataItemType::Int(pose)));
        }
        items
    }
}

fn item(id: ActorDataIDs, value: DataItemType<BedrockProtocol>) -> Item {
    DataItem {
        data_item_id: id,
        data_item_type: value,
    }
}

fn flag(flag: ActorFlags) -> i64 {
    1 << flag as i64
}

fn npc_data(variant: i32) -> [Item; 2] {
    let skins = serde_json::json!({
        "picker_offsets": { "scale": [1.7, 1.7, 1.7], "translate": [0, 20, 0] },
        "portrait_offsets": { "scale": [1.75, 1.75, 1.75], "translate": [-7, 50, 0] },
        "skin_list": [{ "variant": variant }],
    });
    [item(ActorDataIDs::HasNpc, DataItemType::Byte(1)), item(ActorDataIDs::NpcData, DataItemType::String(skins.to_string()))]
}

fn no_properties() -> PropertySyncData {
    PropertySyncData {
        int_entries_list: Vec::new(),
        float_entries_list: Vec::new(),
    }
}

pub fn npc_dialogue_data(id: &ActorId, dialogue: &str, actions: &str) -> BedrockProtocol {
    BedrockProtocol::SetActorDataPacket(
        SetActorDataPacket {
            target_runtime_id: ActorRuntimeID(id.runtime_id),
            actor_data: vec![
                item(ActorDataIDs::Actions, DataItemType::String(actions.to_string())),
                item(ActorDataIDs::InteractText, DataItemType::String(dialogue.to_string())),
            ],
            synced_properties: no_properties(),
            tick: 0,
        }
        .into(),
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub position: Vec3,
    pub yaw: f32,
    pub dimension: DimensionId,
}

pub trait DisplayActorCommandsExt {
    fn spawn_display_actor(&mut self, server: &mut ServerState, actor: DisplayActor, placement: Placement) -> EntityCommands<'_>;
}

impl DisplayActorCommandsExt for Commands<'_, '_> {
    fn spawn_display_actor(&mut self, server: &mut ServerState, actor: DisplayActor, placement: Placement) -> EntityCommands<'_> {
        self.spawn((
            ActorId {
                unique_id: server.get_unique_id(),
                runtime_id: server.get_runtime_id(),
            },
            Transform {
                position: placement.position,
                rotation: Vec2::new(0.0, placement.yaw),
                ..Transform::default()
            },
            placement.dimension,
            Viewers::default(),
            actor,
        ))
    }
}

fn add_packet(actor: &DisplayActor, id: &ActorId, transform: &Transform) -> BedrockProtocol {
    let (position, rotation) = (transform.position, transform.rotation);
    BedrockProtocol::AddActorPacket(
        AddActorPacket {
            target_actor_id: ActorUniqueID(id.unique_id),
            target_runtime_id: ActorRuntimeID(id.runtime_id),
            actor_type: actor.identifier.clone(),
            position: (position.x, position.y, position.z),
            velocity: (0.0, 0.0, 0.0),
            rotation: (rotation.x, rotation.y),
            y_head_rotation: rotation.y,
            y_body_rotation: rotation.y,
            attributes: Vec::new(),
            actor_data: actor.data(),
            synced_properties: no_properties(),
            actor_links: Vec::new(),
            passenger_of_block_data: None,
        }
        .into(),
    )
}

fn data_packet(actor: &DisplayActor, id: &ActorId) -> BedrockProtocol {
    BedrockProtocol::SetActorDataPacket(
        SetActorDataPacket {
            target_runtime_id: ActorRuntimeID(id.runtime_id),
            actor_data: actor.data(),
            synced_properties: no_properties(),
            tick: 0,
        }
        .into(),
    )
}

pub fn send_display_actor_spawns(mut reader: MessageReader<ActorShown>, actors: Query<(&DisplayActor, &ActorId, &Transform)>, mut sessions: Query<&mut Session>) {
    for shown in reader.read() {
        let (Ok((actor, id, transform)), Ok(mut session)) = (actors.get(shown.actor), sessions.get_mut(shown.viewer)) else {
            continue;
        };
        if session.get_state() != SessionState::Play {
            continue;
        }
        session.send(add_packet(actor, id, transform));
        if let Some(equipment) = &actor.equipment {
            session.send(armor_packet(id, &equipment.armor));
            session.send(held_packet(id, &equipment.held, 0));
        }
    }
}

pub fn send_display_actor_changes(changed: Query<(&DisplayActor, &ActorId, &Viewers), Changed<DisplayActor>>, mut sessions: Query<&mut Session>) {
    for (actor, id, viewers) in &changed {
        if !viewers.0.is_empty() {
            send_to_viewers(viewers, &mut sessions, &data_packet(actor, id));
        }
    }
}

pub struct DisplayActorPlugin;

impl Plugin for DisplayActorPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            crate::schedule::Dimensions,
            (send_display_actor_spawns, send_display_actor_changes)
                .chain()
                .in_set(crate::schedule::ReplicateStage::Spawn)
                .after(crate::actor::SpawnSystems::Actors)
                .before(crate::actor::SpawnSystems::PlayerLists),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    macro_rules! value {
        ($items:expr, $id:ident) => {
            $items.iter().find(|item| matches!(item.data_item_id, ActorDataIDs::$id)).map(|item| &item.data_item_type)
        };
    }

    #[test]
    fn a_named_npc_carries_its_name_skin_and_component() {
        let items = DisplayActor::new("npc").named("Guide").variant(19).npc().data();
        assert!(matches!(value!(items, Name), Some(DataItemType::String(name)) if name == "Guide"));
        assert!(matches!(value!(items, Variant), Some(DataItemType::Int(19))));
        assert!(matches!(value!(items, HasNpc), Some(DataItemType::Byte(1))));
        assert!(matches!(value!(items, NpcData), Some(DataItemType::String(skins)) if skins.contains("\"variant\":19")));
    }

    #[test]
    fn an_unnamed_actor_hides_its_tag_and_sends_no_variant_or_flags() {
        let items = DisplayActor::new("armor_stand").data();
        assert!(matches!(value!(items, NametagAlwaysShow), Some(DataItemType::Byte(0))));
        assert!(value!(items, Variant).is_none());
        assert!(value!(items, Reserved0).is_none());
    }

    #[test]
    fn a_text_carrier_has_no_ai_and_shows_its_tag() {
        let items = DisplayActor::text("carrier", "Hello").variant(0).data();
        let Some(DataItemType::Int64(flags)) = value!(items, Reserved0) else { panic!("no flags") };
        assert_ne!(flags & flag(ActorFlags::NoAI), 0);
        assert_ne!(flags & flag(ActorFlags::AlwaysShowName), 0);
        assert!(matches!(value!(items, Reserved054), Some(DataItemType::Float(height)) if *height == TEXT_HEIGHT));
    }
}
