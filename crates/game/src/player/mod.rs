use crate::actor::query::Actor;
use crate::command::dispatch::CommandStage;
use crate::entity::components::transform::Transform;
use crate::inventory::{ARMOR_SIZE, PlayerInventory};
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::movement::InputFlags;
use crate::player::chunk_view::ChunkView;
use crate::player::gamemode::{FlySpeed, Gamemode};
use crate::player::input_lock::InputLocks;
use crate::player::movement::MovementAbilities;
use crate::player::recipe_book::RecipeBook;
use crate::protocol::{BedrockProtocol, PacketRoutingAppExt};
use crate::schedule::{Actors, Finish, FinishStage, PlayerStage, Players, Receive, ReceiveStage, SyncStage};
use bedrock::protocol::v2168::enums::ActorFlags;
use bedrock::protocol::v2168::packets::PlayerSkinPacket;
use bedrock::protocol::v2259::enums::PlayerActionType;
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::*;
use glam::{IVec3, Vec2, Vec3};

pub mod chunk_view;
pub mod combat;
pub mod device;
pub mod effect;
pub mod enchant_seed;
pub mod experience;
pub mod fall;
pub mod food;
pub mod gamemode;
pub mod health;
pub mod hunger;
pub mod identity;
pub mod input_lock;
pub mod interaction;
pub mod item_use;
pub mod movement;
pub mod persistence;
pub mod players;
pub mod potion;
pub mod recipe_book;
pub mod server_auth;
pub mod shield;
pub mod skin;
pub mod spawn;
pub mod sync;
pub mod tool;
pub mod wear;

pub use players::OnlinePlayers;

pub const PLAYER_EYE_HEIGHT: f32 = 1.62;
pub const PLAYER_WIDTH: f32 = 0.6;
pub const PLAYER_HEIGHT: f32 = 1.8;

pub struct PlayerPlugin;

impl Plugin for PlayerPlugin {
    fn build(&self, app: &mut App) {
        app.route_play_packet::<PlayerSkinPacket<BedrockProtocol>>()
            .add_message::<skin::PlayerSkinChanged>()
            .add_systems(Receive, skin::handle_skin_changes.in_set(ReceiveStage::Connect))
            .add_systems(
                Players,
                (
                    (gamemode::sync::sync_gamemode, gamemode::sync::sync_may_fly).chain(),
                    gamemode::sync::sync_fly_speed,
                    input_lock::sync::sync_input_locks,
                    recipe_book::sync_recipe_book,
                )
                    .after(CommandStage::Done)
                    .in_set(PlayerStage::Act),
            )
            .add_systems(Actors, sync::send_motion.in_set(SyncStage::Motion))
            .add_systems(Finish, sync::send_teleports.in_set(FinishStage::Send));
    }
}

#[derive(Component, Default)]
#[require(DimensionId, ChunkView, Gamemode, FlySpeed, PendingTeleport, InputLocks, PlayerFlags, MovementAbilities, RecipeBook)]
pub struct Player;

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct NoPickup;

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
        self.sprinting = toggled(self.sprinting, input.start_sprinting, input.stop_sprinting);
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

#[derive(Component, Default, Clone, Debug, PartialEq, Eq)]
pub struct PlayerEmotes(pub Vec<uuid::Uuid>);

#[derive(Message, Clone, Debug)]
pub struct ArmorChanged {
    pub entity: Entity,
    pub slot: usize,
    pub stack: ItemStack,
}

#[derive(Component, Default, Clone, Debug, PartialEq)]
pub struct SyncedEquipment {
    pub held: ItemStack,
    pub held_slot: u8,
    pub offhand: ItemStack,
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
            offhand: inventory.offhand().get(0).cloned().unwrap_or_else(ItemStack::air),
            armor,
        }
    }
}

const TELEPORT_RESEND_INPUTS: u32 = 40;

#[derive(Component, Default)]
pub struct PendingTeleport {
    destination: Option<Vec3>,
    waited: u32,
    unacknowledged_ticks: u32,
    outgoing: Vec<OutgoingTeleport>,
    announced: Vec<Vec3>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutgoingTeleport {
    pub eye: Vec3,
    pub rotation: Vec2,
}

impl PendingTeleport {
    pub fn to(destination: Vec3) -> Self {
        Self {
            destination: Some(destination),
            ..Self::default()
        }
    }

    pub(crate) fn announce(&mut self, eye: Vec3, rotation: Vec2) {
        if self.destination.is_none() {
            self.unacknowledged_ticks = 0;
        }
        self.announced.push(eye);
        self.destination = Some(eye);
        self.waited = 0;
        self.outgoing.push(OutgoingTeleport { eye, rotation });
    }

    pub(crate) fn resync(&mut self, transform: &Transform) {
        self.announce(transform.position, transform.rotation);
    }

    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn drain_outgoing(&mut self) -> impl Iterator<Item = OutgoingTeleport> + '_ {
        self.outgoing.drain(..)
    }

    pub(crate) fn drain_announced(&mut self) -> impl Iterator<Item = Vec3> + '_ {
        self.announced.drain(..)
    }

    pub(crate) fn expires(&mut self, timeout: u32) -> bool {
        if self.destination.is_none() {
            return false;
        }
        self.unacknowledged_ticks = self.unacknowledged_ticks.saturating_add(1);
        self.unacknowledged_ticks == timeout
    }

    pub fn is_pending(&self) -> bool {
        self.destination.is_some()
    }

    pub fn destination(&self) -> Option<Vec3> {
        self.destination
    }

    pub(crate) fn admits(&mut self, handled_teleport: bool) -> bool {
        if self.destination.is_none() {
            return true;
        }
        if handled_teleport {
            self.destination = None;
            self.waited = 0;
            return true;
        }
        self.waited += 1;
        false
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
    pub dimension: Option<DimensionId>,
}

impl Teleport {
    pub fn to(feet: Vec3) -> Self {
        Self {
            feet,
            options: TeleportOptions::default(),
            dimension: None,
        }
    }

    pub fn with(mut self, options: TeleportOptions) -> Self {
        self.options = options;
        self
    }

    pub fn facing(mut self, target: Vec3) -> Self {
        self.options = TeleportOptions::face_point(self.feet, target);
        self
    }

    pub fn rotation(mut self, rotation: Vec2) -> Self {
        self.options.rotation = Some(rotation);
        self
    }

    pub fn in_dimension(mut self, dimension: DimensionId) -> Self {
        self.dimension = Some(dimension);
        self
    }
}

impl EntityCommand for Teleport {
    type Out = ();

    fn apply(self, mut entity: EntityWorldMut) {
        let id = entity.id();
        if let Some(dimension) = self.dimension
            && let Some(mut current) = entity.get_mut::<DimensionId>()
            && *current != dimension
        {
            *current = dimension;
        }
        entity.world_scope(|world| {
            let mut query = world.query::<Actor>();
            let Ok(mut actor) = query.get_mut(world, id) else {
                return;
            };
            let rotation = self.options.rotation.unwrap_or(actor.transform.rotation);
            actor.teleport(self.feet, TeleportOptions { rotation: Some(rotation) });
        });
    }
}

pub trait PlayerCommandsExt {
    fn teleport(&mut self, teleport: Teleport) -> &mut Self;
    fn set_gamemode(&mut self, gamemode: Gamemode) -> &mut Self;
    fn set_spawn_point(&mut self, spawn: spawn::SpawnPoint) -> &mut Self;
    fn apply_impulse(&mut self, impulse: Vec3) -> &mut Self;
    fn set_velocity(&mut self, velocity: Vec3) -> &mut Self;
    fn kick(&mut self, reason: impl Into<String>) -> &mut Self;
}

fn with_actor(entity: EntityWorldMut, apply: impl FnOnce(&mut crate::actor::query::ActorItem<'_, '_>)) {
    let id = entity.id();
    let world = entity.into_world_mut();
    let mut query = world.query::<Actor>();
    if let Ok(mut actor) = query.get_mut(world, id) {
        apply(&mut actor);
    }
}

impl PlayerCommandsExt for EntityCommands<'_> {
    fn teleport(&mut self, teleport: Teleport) -> &mut Self {
        self.queue(teleport)
    }

    fn set_gamemode(&mut self, gamemode: Gamemode) -> &mut Self {
        self.queue(move |mut entity: EntityWorldMut| {
            if let Some(mut current) = entity.get_mut::<Gamemode>()
                && *current != gamemode
            {
                *current = gamemode;
            }
        })
    }

    fn set_spawn_point(&mut self, spawn: spawn::SpawnPoint) -> &mut Self {
        self.queue(move |mut entity: EntityWorldMut| {
            let id = entity.id();
            entity.insert(spawn);
            entity.into_world_mut().write_message(spawn::SpawnPointChanged {
                entity: id,
                position: spawn.position,
                dimension: spawn.dimension,
            });
        })
    }

    fn apply_impulse(&mut self, impulse: Vec3) -> &mut Self {
        self.queue(move |entity: EntityWorldMut| with_actor(entity, |actor| actor.push(impulse)))
    }

    fn set_velocity(&mut self, velocity: Vec3) -> &mut Self {
        self.queue(move |entity: EntityWorldMut| with_actor(entity, |actor| actor.knockback(velocity)))
    }

    fn kick(&mut self, reason: impl Into<String>) -> &mut Self {
        let reason = reason.into();
        self.queue(move |mut entity: EntityWorldMut| {
            if let Some(mut session) = entity.get_mut::<crate::network::session::Session>() {
                session.close(Some(&reason));
            }
        })
    }
}

impl spawn::SpawnPoint {
    pub fn at(position: IVec3, dimension: DimensionId) -> Self {
        Self { dimension, position, forced: true }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movement::ActorSize;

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
        let player = world.spawn((Player, Transform::at(Vec3::ZERO), PendingTeleport::default())).id();
        world.commands().entity(player).queue(Teleport::to(Vec3::new(1.0, 70.0, 2.0)).with(TeleportOptions::face_yaw(45.0)));
        world.flush();
        let eye = Vec3::new(1.0, 70.0 + ActorSize::default().eye_height, 2.0);
        assert_eq!(world.get::<Transform>(player).unwrap().position, eye);
        let mut pending = world.get_mut::<PendingTeleport>(player).unwrap();
        assert!(pending.is_pending());
        let sent: Vec<_> = pending.drain_outgoing().collect();
        assert_eq!(sent, vec![OutgoingTeleport { eye, rotation: Vec2::new(0.0, 45.0) }]);
    }

    #[test]
    fn entity_command_extensions_change_dimension_gamemode_and_spawn_point() {
        let mut world = World::new();
        world.init_resource::<bevy_ecs::message::Messages<spawn::SpawnPointChanged>>();
        let player = world.spawn((Player, Transform::at(Vec3::ZERO), PendingTeleport::default())).id();
        world
            .commands()
            .entity(player)
            .teleport(Teleport::to(Vec3::new(0.0, 64.0, 0.0)).in_dimension(DimensionId(1)))
            .set_gamemode(Gamemode::Adventure)
            .set_spawn_point(spawn::SpawnPoint::at(IVec3::new(1, 2, 3), DimensionId(1)));
        world.flush();
        assert_eq!(world.get::<DimensionId>(player).unwrap().0, 1);
        assert_eq!(*world.get::<Gamemode>(player).unwrap(), Gamemode::Adventure);
        assert_eq!(world.get::<spawn::SpawnPoint>(player).unwrap().position, IVec3::new(1, 2, 3));
        assert_eq!(world.resource::<bevy_ecs::message::Messages<spawn::SpawnPointChanged>>().len(), 1);
    }

    #[test]
    fn inputs_pass_only_once_the_client_reports_the_teleport_handled() {
        let destination = Vec3::new(0.0, 80.0, 0.0);
        let mut pending = PendingTeleport::to(destination);
        assert!(!pending.admits(false));
        assert!(pending.is_pending());
        assert!(pending.admits(true));
        assert!(!pending.is_pending());
        assert!(pending.admits(false));
    }

    #[test]
    fn an_unacknowledged_teleport_is_sent_again() {
        let mut pending = PendingTeleport::to(Vec3::new(0.0, 80.0, 0.0));
        for _ in 0..TELEPORT_RESEND_INPUTS - 1 {
            assert!(!pending.admits(false));
        }
        assert!(!pending.take_resend());
        assert!(!pending.admits(false));
        assert!(pending.take_resend());
        assert!(!pending.take_resend());
        assert!(pending.admits(true));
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
    fn a_held_sprint_key_does_not_sprint_until_the_client_starts_sprinting() {
        let mut flags = PlayerFlags::default();
        flags.apply_input(&InputFlags {
            sprinting: true,
            ..InputFlags::default()
        });
        assert!(!flags.sprinting);
        flags.apply_input(&InputFlags {
            sprinting: true,
            start_sprinting: true,
            ..InputFlags::default()
        });
        assert!(flags.sprinting);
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
