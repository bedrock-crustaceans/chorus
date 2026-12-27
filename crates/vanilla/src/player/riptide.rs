use crate::actor::projectile::{Projectiles, SoundName, look_direction};
use crate::actor::query::{Actor, ActorView};
use crate::actor::riding::Riding;
use crate::actor::targeting::{Means, Reach, Reaches, Targeting};
use crate::actor::viewers::Presence;
use crate::actor::wetness::Climate;
use crate::inventory::PlayerInventory;
use crate::level::{DimensionId, LevelSoundRequest};
use crate::player::fall::FallTracker;
use crate::player::gamemode::Gamemode;
use crate::player::health::{Dead, Health};
use crate::player::interaction::AttackAttempt;
use crate::player::item_use::{ItemUseKind, ItemUsed};
use crate::player::{Player, PlayerFlags};
use crate::registry::item_registry::ItemRegistry;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, ParamSet, Query, Res, With, Without, World};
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
    Actor,
    &'static DimensionId,
    &'static Gamemode,
    &'static PlayerInventory,
    &'static mut PlayerFlags,
    Has<Riding>,
    Has<Dead>,
);

#[allow(clippy::too_many_arguments)]
pub fn start_spin(
    mut uses: MessageReader<ItemUsed>,
    projectiles: Res<Projectiles>,
    items: Res<ItemRegistry>,
    climate: Climate,
    mut players: Query<Spinner, (With<Player>, Without<SpinAttack>)>,
    mut sounds: MessageWriter<LevelSoundRequest>,
    mut commands: Commands,
) {
    for message in uses.read() {
        if message.kind != ItemUseKind::Release {
            continue;
        }
        let Some(launcher) = projectiles.launcher(&items, message.item) else { continue };
        let Some(riptide) = launcher.riptide.as_ref() else { continue };
        let Ok((mut body, dimension, gamemode, inventory, mut flags, riding, dead)) = players.get_mut(message.entity) else {
            continue;
        };
        let level = inventory.held_item().enchantment_level(riptide.enchantment);
        let held_enough = launcher.speed(message.held_ticks).is_some();
        let wet = body.view().dimensions().is_some_and(|dimensions| climate.at(*dimension, body.view().feet(), dimensions.height));
        if level == 0 || dead || riding || !held_enough || !gamemode.allows_interaction() || !wet {
            continue;
        }
        let Some((on_ground, in_water, head_in_water)) = body
            .movement
            .as_deref()
            .map(|movement| (movement.state.on_ground, movement.state.was_in_water, movement.state.head_in_water))
        else {
            continue;
        };
        let impulse = riptide.impulse(body.transform.rotation, level, on_ground, in_water, head_in_water);
        body.push(impulse);
        if let Some(sound) = riptide.sound(level) {
            sounds.write(LevelSoundRequest {
                dimension: *dimension,
                name: sound.0.into(),
                position: body.view().position(),
                data: NO_SOUND_DATA,
                source: None,
            });
        }
        flags.spinning = true;
        commands.entity(message.entity).insert(SpinAttack { level, counter: 0 });
    }
}

type Victim = (Entity, ActorView, &'static DimensionId, Presence);

type Spinning = (
    Entity,
    &'static mut SpinAttack,
    Actor,
    &'static DimensionId,
    &'static PlayerInventory,
    &'static mut PlayerFlags,
    Has<Dead>,
);

pub fn reach_of_spins(spinning: Query<(ActorView, &DimensionId, &PlayerInventory), With<SpinAttack>>, projectiles: Res<Projectiles>, items: Res<ItemRegistry>) -> Reaches {
    let reaches = spinning.iter().filter_map(|(spinner, dimension, inventory)| {
        let riptide = projectiles.launcher(&items, inventory.held_item().id)?.riptide?;
        Some(Reach {
            by: Some(spinner.entity),
            owner: Some(spinner.entity),
            dimension: *dimension,
            area: spinner.aabb()?.grow(riptide.reach),
        })
    });
    Reaches::new(Means::Spin, reaches)
}

pub fn tick_spin(
    mut queries: ParamSet<(Query<Victim, (With<Health>, Without<Dead>)>, Query<Spinning>)>,
    projectiles: Res<Projectiles>,
    items: Res<ItemRegistry>,
    targeting: Targeting,
    mut commands: Commands,
) {
    let spinning: Vec<Entity> = queries.p1().iter().map(|spinner| spinner.0).collect();
    for entity in spinning {
        let (riptide, area, dimension) = {
            let mut spinners = queries.p1();
            let Ok((_, _, body, dimension, inventory, mut flags, dead)) = spinners.get_mut(entity) else {
                continue;
            };
            let Some(riptide) = projectiles.launcher(&items, inventory.held_item().id).and_then(|launcher| launcher.riptide) else {
                stop(&mut commands, entity, &mut flags);
                continue;
            };
            if dead {
                stop(&mut commands, entity, &mut flags);
                continue;
            }
            let Some(area) = body.view().aabb() else { continue };
            (riptide, area, dimension.0)
        };
        let (low, high) = (area.min - Vec3::splat(riptide.reach), area.max + Vec3::splat(riptide.reach));
        let mut victims = Vec::new();
        for (victim, victim_actor, victim_dimension, presence) in &queries.p0() {
            if victim == entity || victim_dimension.0 != dimension || !presence.is_present() || !targeting.allows(Means::Spin, entity, victim) {
                continue;
            }
            let Some(victim_area) = victim_actor.aabb() else { continue };
            if victim_area.min.cmple(high).all() && victim_area.max.cmpge(low).all() {
                victims.push(victim);
            }
        }
        let mut spinners = queries.p1();
        let Ok((_, mut spin, body, _, _, mut flags, _)) = spinners.get_mut(entity) else {
            continue;
        };
        let Some((on_ground, collided)) = body.movement.as_deref().map(|movement| (movement.state.on_ground, movement.state.horizontal_collision)) else {
            continue;
        };
        let counter = spin.counter;
        spin.counter += 1;
        if !victims.is_empty() {
            commands.queue(move |world: &mut World| hit_victims(world, entity, victims, riptide.recoil));
        }
        if collided || riptide.spin_ends(counter, on_ground) {
            stop(&mut commands, entity, &mut flags);
        }
    }
}

/// The first tick that lands a hit ends the spin and throws the player back.
fn hit_victims(world: &mut World, entity: Entity, victims: Vec<Entity>, recoil: f32) {
    let hits = victims.into_iter().filter(|victim| AttackAttempt::spin(entity, *victim).run(world)).count();
    if hits == 0 {
        return;
    }
    let mut spinners = world.query::<(Actor, &mut PlayerFlags, Option<&mut FallTracker>)>();
    let Ok((mut body, mut flags, fall)) = spinners.get_mut(world, entity) else { return };
    let velocity = body.view().velocity() * recoil.powi(hits as i32);
    body.knockback(velocity);
    flags.spinning = false;
    if let Some(mut fall) = fall {
        fall.reset();
    }
    world.entity_mut(entity).remove::<SpinAttack>();
}

fn stop(commands: &mut Commands, entity: Entity, flags: &mut PlayerFlags) {
    flags.spinning = false;
    commands.entity(entity).remove::<SpinAttack>();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::projectile::SoundName;
    use crate::entity::components::transform::Transform;
    use crate::player::interaction::PlayerAttacked;
    use bevy_ecs::message::Messages;
    use bevy_ecs::prelude::On;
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

    fn spin_into_two_victims(spared: usize) -> (usize, Vec3, bool) {
        let mut world = World::new();
        world.init_resource::<Messages<PlayerAttacked>>();
        let victims: Vec<Entity> = (0..2).map(|_| world.spawn_empty().id()).collect();
        let protected = victims[..spared].to_vec();
        world.add_observer(move |mut attempt: On<AttackAttempt>| {
            assert!(attempt.spin_attack && attempt.click_position.is_none() && attempt.sequence.is_none());
            if protected.contains(&attempt.target) {
                attempt.cancel();
            }
        });
        let body = Transform {
            velocity: Vec3::X,
            ..Transform::default()
        };
        let flags = PlayerFlags {
            spinning: true,
            ..PlayerFlags::default()
        };
        let spinner = world.spawn((body, flags, SpinAttack { level: 1, counter: 0 })).id();
        hit_victims(&mut world, spinner, victims, -0.5);
        let attacks = world.resource_mut::<Messages<PlayerAttacked>>().drain().filter(|attack| attack.spin_attack).count();
        let spinning = world.get::<PlayerFlags>(spinner).unwrap().spinning;
        assert_eq!(world.get::<SpinAttack>(spinner).is_some(), spinning);
        (attacks, world.get::<Transform>(spinner).unwrap().velocity, spinning)
    }

    #[test]
    fn a_cancelled_spin_hit_neither_hurts_nor_stops_the_spin() {
        assert_eq!(spin_into_two_victims(0), (2, Vec3::X * 0.25, false));
        assert_eq!(spin_into_two_victims(1), (1, Vec3::X * -0.5, false));
        assert_eq!(spin_into_two_victims(2), (0, Vec3::X, true));
    }

    #[test]
    fn the_sound_follows_the_level_and_caps_at_the_last_one() {
        let riptide = riptide();
        assert_eq!(riptide.sound(1), Some(SoundName("one")));
        assert_eq!(riptide.sound(3), Some(SoundName("three")));
        assert_eq!(riptide.sound(7), Some(SoundName("three")));
    }
}
