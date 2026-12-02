use crate::actor::projectile::LaunchCooldowns;
use crate::debug::hud::DebugHud;
use crate::entity::components::transform::Transform;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::movement::InputFlags;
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
use crate::player::input_lock::InputLocks;
use crate::player::movement::Locomotion;
use crate::player::movement::MovementState;
use crate::player::potion::Drinker;
use crate::server_auth::block::BlockBreaking;
use crate::server_auth::inventory::{ARMOR_SIZE, PlayerInventory};
use bedrock::protocol::v662::enums::{ActorFlags, PlayerActionType};
use bevy_ecs::prelude::*;
use glam::{IVec3, Vec2, Vec3};

pub mod brush;
pub mod chunk_view;
pub mod combat;
pub mod crossbow;
pub mod effect;
pub mod experience;
pub mod fall;
pub mod food;
pub mod forms;
pub mod gamemode;
pub mod health;
pub mod hunger;
pub mod identity;
pub mod input_lock;
pub mod item_use;
pub mod movement;
pub mod persistence;
pub mod potion;
pub mod riptide;
pub mod shield;
pub mod smash;
pub mod spawn;
pub mod tool;
pub mod using;
pub mod wear;

pub const PLAYER_EYE_HEIGHT: f32 = 1.62;
pub const PLAYER_WIDTH: f32 = 0.6;
pub const PLAYER_HEIGHT: f32 = 1.8;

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
    Locomotion,
    MovementState,
    Eater,
    Drinker,
    using::ItemInUse,
    InputLocks,
    PlayerFlags,
    shield::Shield,
    SyncedEquipment,
    SyncedVisibleEffects,
    AttackCooldown,
    LaunchCooldowns,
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
    pub spinning: bool,
    pub using_item: bool,
    pub sleeping: Option<IVec3>,
    pub invisible: bool,
    pub on_fire: bool,
    pub shield: shield::ShieldFlags,
    pub nametag: NametagVisibility,
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum NametagVisibility {
    #[default]
    Always,
    Hover,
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

    pub fn apply_input(&mut self, input: &InputFlags) {
        let toggled = |current: bool, on: bool, off: bool| {
            if off {
                false
            } else if on {
                true
            } else {
                current
            }
        };
        self.sneaking = input.sneaking || input.sneak_down;
        self.sprinting = toggled(self.sprinting, input.start_sprinting || input.sprinting, input.stop_sprinting);
        self.swimming = toggled(self.swimming, input.start_swimming, input.stop_swimming);
        self.gliding = toggled(self.gliding, input.start_gliding, input.stop_gliding);
        self.crawling = toggled(self.crawling, input.start_crawling, input.stop_crawling);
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
        if self.spinning {
            low |= bit(ActorFlags::DamageNearbyMobs);
        }
        if self.crawling {
            high |= bit(ActorFlags::Crawling);
        }
        if self.sleeping.is_some() {
            high |= bit(ActorFlags::Sleeping);
        }
        if self.invisible {
            low |= bit(ActorFlags::Invisible);
        }
        if self.on_fire {
            low |= bit(ActorFlags::OnFire);
        }
        if self.shield.blocking {
            high |= bit(ActorFlags::Blocking);
        }
        if self.shield.transition {
            high |= bit(ActorFlags::TransitionBlocking);
        }
        if self.shield.blocked {
            high |= bit(ActorFlags::BlockedUsingShield);
        }
        if self.shield.damaged {
            high |= bit(ActorFlags::BlockedUsingDamagedShield);
        }
        (low, high)
    }
}

#[derive(Component, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SyncedVisibleEffects(pub i64);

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

const TELEPORT_RESEND_INPUTS: u32 = 40;

#[derive(Component, Default)]
pub struct PendingTeleport {
    destination: Option<Vec3>,
    waited: u32,
    teleported: bool,
}

impl PendingTeleport {
    pub fn to(destination: Vec3) -> Self {
        Self {
            destination: Some(destination),
            waited: 0,
            teleported: true,
        }
    }

    fn set(&mut self, destination: Vec3) {
        *self = Self::to(destination);
    }

    pub fn is_pending(&self) -> bool {
        self.destination.is_some()
    }

    pub fn destination(&self) -> Option<Vec3> {
        self.destination
    }

    pub(crate) fn accepts(&mut self, reported: Vec3) -> bool {
        match self.destination {
            Some(destination) if reported.distance_squared(destination) > TELEPORT_ARRIVAL_DISTANCE * TELEPORT_ARRIVAL_DISTANCE => {
                self.waited += 1;
                false
            }
            Some(_) => {
                *self = Self {
                    teleported: self.teleported,
                    ..Self::default()
                };
                true
            }
            None => true,
        }
    }

    pub(crate) fn take_teleported(&mut self) -> bool {
        std::mem::take(&mut self.teleported)
    }

    pub(crate) fn take_resend(&mut self) -> bool {
        if self.destination.is_none() || self.waited < TELEPORT_RESEND_INPUTS {
            return false;
        }
        self.waited = 0;
        true
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TeleportOptions {
    pub rotation: Option<Vec2>,
}

impl TeleportOptions {
    pub fn face_yaw(yaw: f32) -> Self {
        Self { rotation: Some(Vec2::new(0.0, yaw)) }
    }

    pub fn face_point(feet: Vec3, target: Vec3) -> Self {
        Self {
            rotation: Some(facing_rotation(feet + Vec3::Y * PLAYER_EYE_HEIGHT, target)),
        }
    }
}

pub fn facing_rotation(eye: Vec3, target: Vec3) -> Vec2 {
    let delta = target - eye;
    let yaw = (-delta.x).atan2(delta.z).to_degrees();
    let pitch = (-delta.y).atan2(delta.x.hypot(delta.z)).to_degrees();
    Vec2::new(pitch, yaw)
}

#[derive(Clone, Copy, Debug)]
pub struct Teleport {
    pub feet: Vec3,
    pub options: TeleportOptions,
}

impl Teleport {
    pub fn to(feet: Vec3) -> Self {
        Self {
            feet,
            options: TeleportOptions::default(),
        }
    }

    pub fn with(mut self, options: TeleportOptions) -> Self {
        self.options = options;
        self
    }
}

impl EntityCommand for Teleport {
    type Out = ();

    fn apply(self, mut entity: EntityWorldMut) {
        let id = entity.id();
        let Some(mut transform) = entity.get_mut::<Transform>().map(|transform| *transform) else {
            return;
        };
        let Some(mut pending) = entity.get_mut::<PendingTeleport>() else {
            return;
        };
        let (eye, rotation) = teleport(&mut transform, &mut pending, self.feet, Some(self.options));
        let rotation = self.options.rotation.map_or(transform.rotation, |_| rotation);
        entity.insert(transform);
        entity.world_scope(|world| {
            world.write_message(PlayerTeleportMessage { entity: id, eye, rotation });
        });
    }
}

#[derive(bevy_ecs::message::Message, Clone, Copy, Debug)]
pub struct PlayerTeleportMessage {
    pub entity: bevy_ecs::entity::Entity,
    pub eye: Vec3,
    pub rotation: Vec2,
}

#[derive(bevy_ecs::message::Message, Clone, Copy, Debug)]
pub struct PlayerImpulseMessage {
    pub entity: bevy_ecs::entity::Entity,
    pub velocity: Vec3,
    pub server_tick: u64,
}

pub fn teleport(transform: &mut Transform, pending: &mut PendingTeleport, feet: Vec3, options: Option<TeleportOptions>) -> (Vec3, Vec2) {
    let options = options.unwrap_or_default();
    let eye = feet + Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0);
    transform.position = eye;
    if let Some(rotation) = options.rotation {
        transform.rotation = rotation;
    }
    pending.set(eye);
    (eye, options.rotation.unwrap_or_default())
}

pub fn resync(entity: Entity, transform: &Transform, pending: &mut PendingTeleport) -> PlayerTeleportMessage {
    pending.set(transform.position);
    PlayerTeleportMessage {
        entity,
        eye: transform.position,
        rotation: transform.rotation,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.001
    }

    #[test]
    fn facing_yaw_follows_the_bedrock_convention() {
        assert!(near(facing_rotation(Vec3::ZERO, Vec3::Z).y, 0.0));
        assert!(near(facing_rotation(Vec3::ZERO, Vec3::X).y, -90.0));
        assert!(near(facing_rotation(Vec3::ZERO, -Vec3::X).y, 90.0));
        assert!(near(facing_rotation(Vec3::ZERO, -Vec3::Z).y.abs(), 180.0));
    }

    #[test]
    fn facing_down_gives_a_positive_pitch() {
        let eye = Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0);
        let down = facing_rotation(eye, Vec3::new(0.0, 0.0, 10.0));
        assert!(down.x > 0.0 && down.x < 10.0);
        assert!(facing_rotation(eye, Vec3::new(0.0, 10.0, 10.0)).x < 0.0);
        assert_eq!(TeleportOptions::face_yaw(90.0).rotation, Some(Vec2::new(0.0, 90.0)));
    }

    #[test]
    fn the_teleport_command_moves_the_player_and_queues_the_packet() {
        let mut world = World::new();
        world.init_resource::<bevy_ecs::message::Messages<PlayerTeleportMessage>>();
        let player = world.spawn((Transform::at(Vec3::ZERO), PendingTeleport::default())).id();
        world.commands().entity(player).queue(Teleport::to(Vec3::new(1.0, 70.0, 2.0)).with(TeleportOptions::face_yaw(45.0)));
        world.flush();
        let eye = Vec3::new(1.0, 70.0 + PLAYER_EYE_HEIGHT, 2.0);
        assert_eq!(world.get::<Transform>(player).unwrap().position, eye);
        assert!(world.get::<PendingTeleport>(player).unwrap().is_pending());
        let sent: Vec<_> = world.resource_mut::<bevy_ecs::message::Messages<PlayerTeleportMessage>>().drain().collect();
        assert_eq!(sent[0].eye, eye);
        assert_eq!(sent[0].rotation, Vec2::new(0.0, 45.0));
    }

    #[test]
    fn a_teleport_stays_marked_for_the_next_step_after_its_ack_is_read() {
        let destination = Vec3::new(0.0, 80.0, 0.0);
        let mut pending = PendingTeleport::to(destination);
        assert!(pending.accepts(destination));
        assert!(!pending.is_pending());
        assert!(pending.take_teleported());
        assert!(!pending.take_teleported());
    }

    #[test]
    fn an_unacknowledged_teleport_is_sent_again() {
        let destination = Vec3::new(0.0, 80.0, 0.0);
        let mut pending = PendingTeleport::to(destination);
        for _ in 0..TELEPORT_RESEND_INPUTS - 1 {
            assert!(!pending.accepts(Vec3::ZERO));
        }
        assert!(!pending.take_resend());
        assert!(!pending.accepts(Vec3::ZERO));
        assert!(pending.take_resend());
        assert!(!pending.take_resend());
        assert!(pending.accepts(destination));
        assert!(!pending.is_pending());
    }

    #[test]
    fn input_flags_set_the_states_and_stop_wins() {
        let mut flags = PlayerFlags::default();
        flags.apply_input(&InputFlags {
            sneaking: true,
            start_swimming: true,
            ..InputFlags::default()
        });
        assert!(flags.sneaking && flags.swimming && !flags.sprinting);

        flags.apply_input(&InputFlags {
            sneak_down: true,
            ..InputFlags::default()
        });
        assert!(flags.sneaking && flags.swimming);

        flags.apply_input(&InputFlags {
            start_swimming: true,
            stop_swimming: true,
            ..InputFlags::default()
        });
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
