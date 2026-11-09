use crate::debug::hud::DebugHud;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::player::block_break::BlockBreaking;
use crate::player::chunk_view::ChunkView;
use crate::player::fall::FallTracker;
use crate::player::food::Eater;
use crate::player::forms::PendingForms;
use crate::player::gamemode::{FlySpeed, Gamemode};
use crate::player::health::Health;
use crate::player::hunger::Hunger;
use crate::player::inventory::PlayerInventory;
use crate::player::movement::MovementState;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v2168::enums::PlayerPositionMode;
use bedrock::protocol::v2168::packets::MovePlayerPacket;
use bedrock::protocol::v2168::types::MovePlayerTeleportData;
use bevy_ecs::prelude::*;
use glam::{Vec2, Vec3};

pub mod block_break;
pub mod chunk_view;
pub mod fall;
pub mod food;
pub mod forms;
pub mod gamemode;
pub mod health;
pub mod hunger;
pub mod identity;
pub mod inventory;
pub mod movement;
pub mod persistence;
pub mod skin;
pub mod spawn;
pub mod stack_request;
pub mod tool;

pub const PLAYER_EYE_HEIGHT: f32 = 1.62;

const TELEPORT_ARRIVAL_DISTANCE: f32 = 1.0;

#[derive(Component, Default)]
#[require(
    DimensionId,
    ChunkView,
    BlockBreaking,
    PlayerInventory,
    PendingForms,
    Gamemode,
    FlySpeed,
    PendingTeleport,
    Health,
    Hunger,
    FallTracker,
    MovementState,
    Eater,
    Sneaking,
    DebugHud
)]
pub struct Player;

#[derive(Component, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sneaking(pub bool);

#[derive(Component, Default)]
pub struct PendingTeleport(Option<Vec3>);

impl PendingTeleport {
    pub fn is_pending(&self) -> bool {
        self.0.is_some()
    }

    pub(crate) fn accepts(&mut self, reported: Vec3) -> bool {
        match self.0 {
            Some(destination) if reported.distance_squared(destination) > TELEPORT_ARRIVAL_DISTANCE * TELEPORT_ARRIVAL_DISTANCE => false,
            Some(_) => {
                self.0 = None;
                true
            }
            None => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TeleportOptions {
    pub rotation: Option<Vec2>,
}

pub fn teleport(session: &mut Session, actor: &ActorId, transform: &mut Transform, pending: &mut PendingTeleport, feet: Vec3, options: Option<TeleportOptions>) {
    let options = options.unwrap_or_default();
    let eye = feet + Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0);
    transform.position = eye;
    if let Some(rotation) = options.rotation {
        transform.rotation = rotation;
    }
    pending.0 = Some(eye);
    send_move(session, actor, eye, options.rotation.unwrap_or_default());
}

pub fn resync(session: &mut Session, actor: &ActorId, transform: &Transform, pending: &mut PendingTeleport) {
    pending.0 = Some(transform.position);
    send_move(session, actor, transform.position, transform.rotation);
}

fn send_move(session: &mut Session, actor: &ActorId, eye: Vec3, rotation: Vec2) {
    session.send(BedrockProtocol::MovePlayerPacket(
        MovePlayerPacket {
            player_runtime_id: ActorRuntimeID(actor.runtime_id),
            position: (eye.x, eye.y, eye.z),
            rotation: (rotation.x, rotation.y),
            y_head_rotation: rotation.y,
            position_mode: PlayerPositionMode::Teleport,
            on_ground: false,
            riding_runtime_id: ActorRuntimeID(0),
            teleport_data: Some(MovePlayerTeleportData {
                teleportation_cause: 0,
                source_actor_type: 0,
            }),
            tick: 0,
        }
        .into(),
    ));
}
