use crate::debug::hud::DebugHud;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::player::block_break::BlockBreaking;
use crate::player::chunk_view::ChunkView;
use crate::player::combat::AttackCooldown;
use crate::player::effect::Effects;
use crate::player::experience::Experience;
use crate::player::fall::FallTracker;
use crate::player::food::Eater;
use crate::player::forms::PendingForms;
use crate::player::gamemode::{FlySpeed, Gamemode};
use crate::player::health::Health;
use crate::player::hunger::Hunger;
use crate::player::inventory::{ARMOR_SIZE, PlayerInventory};
use crate::player::movement::MovementState;
use bedrock::protocol::v662::enums::{ActorFlags, PlayerActionType};
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v2168::enums::PlayerAuthInputData;
use bedrock::protocol::v2168::enums::PlayerPositionMode;
use bedrock::protocol::v2168::packets::MovePlayerPacket;
use bedrock::protocol::v2168::types::MovePlayerTeleportData;
use bevy_ecs::prelude::*;
use glam::{IVec3, Vec2, Vec3};

pub mod block_break;
pub mod chunk_view;
pub mod combat;
pub mod effect;
pub mod experience;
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
pub mod wear;

pub const PLAYER_EYE_HEIGHT: f32 = 1.62;
pub const PLAYER_WIDTH: f32 = 0.6;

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
    Effects,
    FallTracker,
    MovementState,
    Eater,
    PlayerFlags,
    SyncedEquipment,
    AttackCooldown,
    Experience,
    DebugHud
)]
pub struct Player;

#[derive(Component, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerFlags {
    pub sneaking: bool,
    pub sprinting: bool,
    pub swimming: bool,
    pub crawling: bool,
    pub gliding: bool,
    pub using_item: bool,
    pub sleeping: Option<IVec3>,
}

impl PlayerFlags {
    pub fn apply_action(&mut self, action: &PlayerActionType) {
        match action {
            PlayerActionType::StartSneaking => self.sneaking = true,
            PlayerActionType::StopSneaking => self.sneaking = false,
            PlayerActionType::StartSprinting => self.sprinting = true,
            PlayerActionType::StopSprinting => self.sprinting = false,
            PlayerActionType::StartSwimming => self.swimming = true,
            PlayerActionType::StopSwimming => self.swimming = false,
            PlayerActionType::StartGliding => self.gliding = true,
            PlayerActionType::StopGliding => self.gliding = false,
            PlayerActionType::StartCrawling => self.crawling = true,
            PlayerActionType::StopCrawling => self.crawling = false,
            PlayerActionType::StopSleeping => self.sleeping = None,
            _ => {}
        }
    }

    pub fn apply_input(&mut self, has: impl Fn(PlayerAuthInputData) -> bool) {
        let toggled = |current: bool, on: &[PlayerAuthInputData], off: PlayerAuthInputData| {
            if has(off) {
                false
            } else if on.iter().any(|flag| has(flag.clone())) {
                true
            } else {
                current
            }
        };
        self.sneaking = toggled(self.sneaking, &[PlayerAuthInputData::StartSneaking, PlayerAuthInputData::Sneaking], PlayerAuthInputData::StopSneaking);
        self.sprinting = toggled(
            self.sprinting,
            &[PlayerAuthInputData::StartSprinting, PlayerAuthInputData::Sprinting],
            PlayerAuthInputData::StopSprinting,
        );
        self.swimming = toggled(self.swimming, &[PlayerAuthInputData::StartSwimming], PlayerAuthInputData::StopSwimming);
        self.gliding = toggled(self.gliding, &[PlayerAuthInputData::StartGliding], PlayerAuthInputData::StopGliding);
        self.crawling = toggled(self.crawling, &[PlayerAuthInputData::StartCrawling], PlayerAuthInputData::StopCrawling);
    }

    pub fn actor_flags(&self) -> (i64, i64) {
        let bit = |flag: ActorFlags| 1i64 << (flag as u32 % 64);
        let mut low = 0;
        let mut high = 0;
        if self.sneaking {
            low |= bit(ActorFlags::Sneaking);
        }
        if self.sprinting {
            low |= bit(ActorFlags::Sprinting);
        }
        if self.using_item {
            low |= bit(ActorFlags::UsingItem);
        }
        if self.gliding {
            low |= bit(ActorFlags::Gliding);
        }
        if self.swimming {
            low |= bit(ActorFlags::Swimming);
        }
        if self.crawling {
            high |= bit(ActorFlags::Crawling);
        }
        if self.sleeping.is_some() {
            high |= bit(ActorFlags::Sleeping);
        }
        (low, high)
    }
}

#[derive(Component, Default, Clone, Debug, PartialEq)]
pub struct SyncedEquipment {
    pub held: ItemStack,
    pub held_slot: u8,
    pub armor: [ItemStack; ARMOR_SIZE],
}

impl SyncedEquipment {
    pub fn of(inventory: &PlayerInventory) -> Self {
        let mut armor = [const { ItemStack::air() }; ARMOR_SIZE];
        for (slot, item) in armor.iter_mut().enumerate() {
            *item = inventory.armor().get(slot).cloned().unwrap_or_else(ItemStack::air);
        }
        Self {
            held: inventory.held_item().clone(),
            held_slot: inventory.held_slot(),
            armor,
        }
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_flags_start_and_stop_states_and_stop_wins() {
        let mut flags = PlayerFlags::default();
        flags.apply_input(|flag| matches!(flag, PlayerAuthInputData::StartSneaking | PlayerAuthInputData::StartSwimming));
        assert!(flags.sneaking && flags.swimming && !flags.sprinting);

        flags.apply_input(|_| false);
        assert!(flags.sneaking && flags.swimming);

        flags.apply_input(|flag| matches!(flag, PlayerAuthInputData::StartSneaking | PlayerAuthInputData::StopSneaking | PlayerAuthInputData::StopSwimming));
        assert!(!flags.sneaking && !flags.swimming);
    }

    #[test]
    fn actions_toggle_matching_flags_and_set_the_right_bits() {
        let mut flags = PlayerFlags::default();
        flags.apply_action(&PlayerActionType::StartCrawling);
        flags.apply_action(&PlayerActionType::StartGliding);
        flags.apply_action(&PlayerActionType::Respawn);
        let (low, high) = flags.actor_flags();
        assert_eq!(low, 1 << ActorFlags::Gliding as u32);
        assert_eq!(high, 1 << (ActorFlags::Crawling as u32 - 64));

        flags.apply_action(&PlayerActionType::StopCrawling);
        assert_eq!(flags.actor_flags().1, 0);
    }
}
