use crate::Tick;
use crate::actor::physics::Physics;
use crate::actor::projectile::{Projectiles, SoundName, body_box, look_direction};
use crate::actor::riding::Riding;
use crate::actor::viewers::ActorSet;
use crate::actor::wetness::Wetness;
use crate::entity::components::transform::Transform;
use crate::level::{DimensionId, LevelSoundMessage};
use crate::player::fall::FallTracker;
use crate::player::gamemode::Gamemode;
use crate::player::health::{Dead, Health};
use crate::player::item_use::{ItemUseKind, ItemUseMessage};
use crate::player::{PLAYER_EYE_HEIGHT, PLAYER_HEIGHT, PLAYER_WIDTH, Player, PlayerFlags, PlayerImpulseMessage};
use crate::registry::item_registry::ItemRegistry;
use crate::server_auth::interaction::PlayerAttackMessage;
use crate::server_auth::inventory::PlayerInventory;
use crate::server_auth::movement::AuthoritativeMovement;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, Query, Res, With, Without};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::Vec3;
use serde::Deserialize;

const MIN_DIRECTION_LENGTH: f32 = 1e-4;
const NO_SOUND_DATA: i32 = -1;

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct WaterExit {
    pub divisor: f32,
    pub scale: f32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Riptide {
    pub enchantment: u16,
    pub scale: f32,
    pub ground_lift: f32,
    pub water_exit: WaterExit,
    pub reach: f32,
    pub recoil: f32,
    pub ground_after: u32,
    pub ends_after: u32,
    pub sounds: Vec<SoundName>,
}

impl Riptide {
    pub fn impulse(&self, rotation: glam::Vec2, level: u16, on_ground: bool, in_water: bool, head_in_water: bool) -> Vec3 {
        let look = look_direction(rotation);
        let direction = if look.length() >= MIN_DIRECTION_LENGTH { look.normalize() } else { Vec3::ZERO };
        let mut impulse = direction * (self.scale * (f32::from(level) + 1.0));
        if on_ground {
            if in_water && !head_in_water {
                impulse.y = impulse.y / self.water_exit.divisor * self.water_exit.scale;
            } else {
                impulse.y += self.ground_lift;
            }
        }
        impulse
    }

    pub fn sound(&self, level: u16) -> Option<SoundName> {
        let index = usize::from(level).saturating_sub(1).min(self.sounds.len().saturating_sub(1));
        self.sounds.get(index).copied()
    }

    pub fn spin_ends(&self, counter: u32, on_ground: bool) -> bool {
        counter > self.ends_after || (counter >= self.ground_after && on_ground)
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpinAttack {
    pub level: u16,
    pub counter: u32,
}

type Spinner = (
    &'static Transform,
    &'static DimensionId,
    &'static Gamemode,
    &'static PlayerInventory,
    Option<&'static mut AuthoritativeMovement>,
    &'static mut PlayerFlags,
    Has<Riding>,
    Has<Dead>,
);

#[allow(clippy::too_many_arguments)]
pub fn start_spin(
    mut uses: MessageReader<ItemUseMessage>,
    projectiles: Res<Projectiles>,
    items: Res<ItemRegistry>,
    wetness: Wetness,
    mut players: Query<Spinner, (With<Player>, Without<SpinAttack>)>,
    mut impulses: MessageWriter<PlayerImpulseMessage>,
    mut sounds: MessageWriter<LevelSoundMessage>,
    mut commands: Commands,
) {
    for message in uses.read() {
        if message.kind != ItemUseKind::Release {
            continue;
        }
        let Some(launcher) = projectiles.launcher(&items, message.item) else { continue };
        let Some(riptide) = launcher.riptide.as_ref() else { continue };
        let Ok((transform, dimension, gamemode, inventory, movement, mut flags, riding, dead)) = players.get_mut(message.entity) else {
            continue;
        };
        let level = inventory.held_item().enchantment_level(riptide.enchantment);
        let held_enough = launcher.speed(message.held_ticks).is_some();
        if level == 0 || dead || riding || !held_enough || !gamemode.allows_interaction() || !wetness.wet(message.entity) {
            continue;
        }
        let (on_ground, in_water, head_in_water) = movement
            .as_ref()
            .map_or((false, false, false), |movement| (movement.state.on_ground, movement.state.was_in_water, movement.state.head_in_water));
        let impulse = riptide.impulse(transform.rotation, level, on_ground, in_water, head_in_water);
        let velocity = match movement {
            Some(mut movement) => {
                let velocity = movement.state.velocity + impulse;
                movement.set_knockback(velocity);
                velocity
            }
            None => impulse,
        };
        impulses.write(PlayerImpulseMessage { entity: message.entity, velocity });
        if let Some(sound) = riptide.sound(level) {
            sounds.write(LevelSoundMessage {
                dimension_id: dimension.0,
                name: sound.0,
                position: transform.position,
                data: NO_SOUND_DATA,
            });
        }
        flags.spinning = true;
        commands.entity(message.entity).insert(SpinAttack { level, counter: 0 });
    }
}

type Victim = (Entity, &'static Transform, &'static DimensionId, Option<&'static Physics>, Has<Player>, Option<&'static Gamemode>);

type Spinning = (
    Entity,
    &'static mut SpinAttack,
    &'static Transform,
    &'static DimensionId,
    &'static PlayerInventory,
    &'static mut PlayerFlags,
    Option<&'static mut AuthoritativeMovement>,
    Option<&'static mut FallTracker>,
    Has<Dead>,
);

#[allow(clippy::too_many_arguments)]
pub fn tick_spin(
    mut spinners: Query<Spinning>,
    victims: Query<Victim, (With<Health>, Without<Dead>)>,
    projectiles: Res<Projectiles>,
    items: Res<ItemRegistry>,
    mut attacks: MessageWriter<PlayerAttackMessage>,
    mut impulses: MessageWriter<PlayerImpulseMessage>,
    mut commands: Commands,
) {
    for (entity, mut spin, transform, dimension, inventory, mut flags, mut movement, fall, dead) in &mut spinners {
        let held = inventory.held_item();
        let Some(riptide) = projectiles.launcher(&items, held.id).and_then(|launcher| launcher.riptide) else {
            stop(&mut commands, entity, &mut flags);
            continue;
        };
        if dead {
            stop(&mut commands, entity, &mut flags);
            continue;
        }
        let feet = transform.position - Vec3::Y * PLAYER_EYE_HEIGHT;
        let (low, high) = body_box(feet, PLAYER_WIDTH, PLAYER_HEIGHT);
        let (low, high) = (low - Vec3::splat(riptide.reach), high + Vec3::splat(riptide.reach));
        let mut hits = 0;
        for (victim, victim_transform, victim_dimension, physics, is_player, gamemode) in &victims {
            if victim == entity || victim_dimension.0 != dimension.0 || gamemode.is_some_and(|mode| !mode.visible()) {
                continue;
            }
            let (victim_feet, width, height) = match (is_player, physics) {
                (true, _) => (victim_transform.position - Vec3::Y * PLAYER_EYE_HEIGHT, PLAYER_WIDTH, PLAYER_HEIGHT),
                (false, Some(physics)) => (victim_transform.position, physics.width, physics.height),
                (false, None) => continue,
            };
            let (victim_low, victim_high) = body_box(victim_feet, width, height);
            if victim_low.cmple(high).all() && victim_high.cmpge(low).all() {
                attacks.write(PlayerAttackMessage {
                    attacker: entity,
                    target: victim,
                    spin_attack: true,
                });
                hits += 1;
            }
        }
        let on_ground = movement.as_ref().is_some_and(|movement| movement.state.on_ground);
        let collided = movement.as_ref().is_some_and(|movement| movement.state.horizontal_collision);
        let finished = if hits > 0 {
            let velocity = movement.as_ref().map_or(Vec3::ZERO, |movement| movement.state.velocity) * riptide.recoil.powi(hits);
            if let Some(movement) = movement.as_mut() {
                movement.set_knockback(velocity);
            }
            impulses.write(PlayerImpulseMessage { entity, velocity });
            if let Some(mut fall) = fall {
                fall.reset();
            }
            true
        } else if collided {
            true
        } else {
            let counter = spin.counter;
            spin.counter += 1;
            riptide.spin_ends(counter, on_ground)
        };
        if finished {
            stop(&mut commands, entity, &mut flags);
        }
    }
}

fn stop(commands: &mut Commands, entity: Entity, flags: &mut PlayerFlags) {
    flags.spinning = false;
    commands.entity(entity).remove::<SpinAttack>();
}

pub struct RiptidePlugin;

impl Plugin for RiptidePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<PlayerAttackMessage>()
            .add_message::<PlayerImpulseMessage>()
            .add_message::<LevelSoundMessage>()
            .add_message::<ItemUseMessage>()
            .add_systems(Tick, (start_spin, tick_spin).chain().in_set(ActorSet::Simulate));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::projectile::SoundName;
    use glam::Vec2;

    fn riptide() -> Riptide {
        Riptide {
            enchantment: 30,
            scale: 0.75,
            ground_lift: 0.08,
            water_exit: WaterExit { divisor: 0.8, scale: 0.98 },
            reach: 1.0,
            recoil: -0.2,
            ground_after: 5,
            ends_after: 18,
            sounds: vec![SoundName("one"), SoundName("two"), SoundName("three")],
        }
    }

    #[test]
    fn the_launch_scales_with_three_times_level_plus_one_over_four() {
        let riptide = riptide();
        for (level, speed) in [(1, 1.5), (2, 2.25), (3, 3.0)] {
            let impulse = riptide.impulse(Vec2::ZERO, level, false, false, false);
            assert!(impulse.abs_diff_eq(Vec3::new(0.0, 0.0, speed), 1e-6), "level {level}: {impulse}");
        }
    }

    #[test]
    fn leaving_the_ground_adds_a_lift_and_leaving_water_rescales_the_vertical_part() {
        let riptide = riptide();
        let up = Vec2::new(-90.0, 0.0);
        assert!((riptide.impulse(up, 1, true, false, false).y - (1.5 + 0.08)).abs() < 1e-5);
        assert!((riptide.impulse(up, 1, true, true, false).y - 1.5 / 0.8 * 0.98).abs() < 1e-5);
        assert!((riptide.impulse(up, 1, true, true, true).y - (1.5 + 0.08)).abs() < 1e-5);
    }

    #[test]
    fn the_spin_lasts_five_ticks_on_the_ground_and_nineteen_in_the_air() {
        let riptide = riptide();
        assert!(!riptide.spin_ends(4, true));
        assert!(riptide.spin_ends(5, true));
        assert!(!riptide.spin_ends(18, false));
        assert!(riptide.spin_ends(19, false));
    }

    #[test]
    fn the_sound_follows_the_level_and_caps_at_the_last_one() {
        let riptide = riptide();
        assert_eq!(riptide.sound(1), Some(SoundName("one")));
        assert_eq!(riptide.sound(3), Some(SoundName("three")));
        assert_eq!(riptide.sound(7), Some(SoundName("three")));
    }
}
