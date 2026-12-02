use crate::Tick;
use crate::actor::locomotion::MobMovement;
use crate::actor::physics::Physics;
use crate::actor::storage::ActorIdentifier;
use crate::entity::components::transform::Transform;
use crate::interaction::Aabb;
use crate::item::item_stack::ItemStack;
use crate::level::level::Level;
use crate::level::{DimensionId, LevelEventMessage, LevelSoundMessage};
use crate::player::fall::{FallProtection, FallTracker};
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageDealtMessage, DamageSet, DamageSource, Dead, Health};
use crate::player::{PLAYER_EYE_HEIGHT, Player, PlayerFlags, PlayerImpulseMessage};
use crate::registry::block_registry::BlockRegistry;
use crate::server_auth::interaction::body_bounds;
use crate::server_auth::inventory::PlayerInventory;
use crate::server_auth::movement::AuthoritativeMovement;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Entity, Has, Query, Res, Resource, With, Without};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::Vec3;
use std::collections::HashMap;

const NO_SOUND_DATA: i32 = -1;
const MIN_DIRECTION_LENGTH: f32 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FallBonusSegment {
    pub up_to: f32,
    pub from: f32,
    pub base: f32,
    pub slope: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SmashSounds {
    pub air: &'static str,
    pub ground: &'static str,
    pub heavy: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SmashWeapon {
    pub damage: f32,
    pub min_fall: f32,
    pub bonus: Vec<FallBonusSegment>,
    pub heavy_fall: f32,
    pub sounds: SmashSounds,
    pub dust_event: i32,
    pub dust_blocks: Vec<&'static str>,
    pub knockback_radius: f32,
    pub knockback_scale: f32,
    pub knockback_lift: f32,
    pub spared_kinds: Vec<&'static str>,
}

impl SmashWeapon {
    pub fn fall_bonus(&self, fall: f32) -> f32 {
        self.bonus
            .iter()
            .find(|segment| fall <= segment.up_to)
            .map_or(0.0, |segment| segment.base + segment.slope * (fall - segment.from))
    }

    pub fn smashes(&self, fall: f32) -> bool {
        fall >= self.min_fall
    }

    pub fn side_effects(&self, fall: f32) -> bool {
        fall > self.min_fall
    }

    pub fn sound(&self, victim_grounded: bool, fall: f32) -> &'static str {
        match (victim_grounded, fall > self.heavy_fall) {
            (false, _) => self.sounds.air,
            (true, false) => self.sounds.ground,
            (true, true) => self.sounds.heavy,
        }
    }

    pub fn push(&self, distance: f32) -> f32 {
        (self.knockback_radius - distance) * self.knockback_scale
    }
}

#[derive(Resource, Clone, Debug, Default)]
pub struct SmashRules {
    pub weapons: HashMap<i16, SmashWeapon>,
}

impl SmashRules {
    pub fn weapon(&self, stack: &ItemStack) -> Option<&SmashWeapon> {
        if stack.is_empty() { None } else { self.weapons.get(&stack.id) }
    }
}

pub fn push_direction(offset: Vec3) -> Vec3 {
    let distance = offset.length();
    if distance < MIN_DIRECTION_LENGTH { Vec3::ZERO } else { offset / distance }
}

type Body = (
    Entity,
    &'static mut Transform,
    &'static DimensionId,
    Option<&'static mut AuthoritativeMovement>,
    Option<&'static Physics>,
    Option<&'static MobMovement>,
    Option<&'static ActorIdentifier>,
    Option<&'static Gamemode>,
    Has<Player>,
);

type Smasher = (&'static FallTracker, &'static PlayerInventory, &'static PlayerFlags, Option<&'static FallProtection>);

fn feet_of(transform: &Transform, player: bool) -> Vec3 {
    if player {
        transform.position - Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0)
    } else {
        transform.position
    }
}

fn grounded(movement: Option<&AuthoritativeMovement>, mob: Option<&MobMovement>) -> bool {
    movement.map(|movement| movement.state.on_ground).or_else(|| mob.map(|mob| mob.state.on_ground)).unwrap_or(false)
}

#[allow(clippy::too_many_arguments)]
pub fn smash_effects(
    mut dealt: MessageReader<DamageDealtMessage>,
    rules: Res<SmashRules>,
    level: Option<Res<Level>>,
    blocks: Res<BlockRegistry>,
    smashers: Query<Smasher, With<Player>>,
    mut bodies: Query<Body, (With<Health>, Without<Dead>)>,
    mut sounds: MessageWriter<LevelSoundMessage>,
    mut events: MessageWriter<LevelEventMessage>,
    mut impulses: MessageWriter<PlayerImpulseMessage>,
    mut commands: Commands,
) {
    for message in dealt.read() {
        let DamageSource::MaceSmash(attacker) = message.source else { continue };
        if message.amount <= 0.0 {
            continue;
        }
        let Ok((tracker, inventory, flags, protection)) = smashers.get(attacker) else { continue };
        let Some(weapon) = rules.weapon(inventory.held_item()) else { continue };
        if flags.gliding {
            continue;
        }
        let Ok((_, mut attacker_transform, attacker_dimension, attacker_movement, _, _, _, _, _)) = bodies.get_mut(attacker) else {
            continue;
        };
        let fall = attacker_movement.as_ref().map_or(tracker.distance(), |movement| movement.state.fall_distance.max(tracker.distance()));
        if !weapon.side_effects(fall) {
            continue;
        }
        let dimension = attacker_dimension.0;
        let attacker_feet = feet_of(&attacker_transform, true);
        match attacker_movement {
            Some(mut movement) => {
                let mut velocity = movement.state.velocity;
                velocity.y = 0.0;
                movement.state.velocity = velocity;
                movement.set_knockback(velocity);
                impulses.write(PlayerImpulseMessage { entity: attacker, velocity });
            }
            None => {
                attacker_transform.velocity.y = 0.0;
            }
        }
        commands.entity(attacker).insert(FallProtection::starting_at(attacker_feet.y, protection));

        let Ok((_, victim_transform, victim_dimension, victim_movement, victim_physics, victim_mob, _, _, victim_player)) = bodies.get(message.entity) else {
            continue;
        };
        if victim_dimension.0 != dimension {
            continue;
        }
        let victim_feet = feet_of(victim_transform, victim_player);
        let victim_grounded = grounded(victim_movement, victim_mob);
        let victim_bounds = body_bounds(victim_transform, victim_movement, victim_physics, victim_player).unwrap_or_else(|| Aabb::from_feet(victim_feet, 0.3, 1.8));

        sounds.write(LevelSoundMessage {
            dimension_id: dimension,
            name: weapon.sound(victim_grounded, fall),
            position: attacker_feet,
            data: NO_SOUND_DATA,
        });
        if victim_grounded || submerged_or_dusty(level.as_deref(), &blocks, dimension, victim_feet, &weapon.dust_blocks) {
            events.write(LevelEventMessage {
                dimension_id: dimension,
                event_id: weapon.dust_event,
                position: victim_feet,
                data: 0,
            });
        }

        let area = victim_bounds.grow(weapon.knockback_radius);
        for (entity, mut transform, other_dimension, movement, physics, _, identifier, gamemode, player) in &mut bodies {
            if entity == attacker || entity == message.entity || other_dimension.0 != dimension {
                continue;
            }
            if gamemode.is_some_and(|gamemode| !gamemode.visible()) || identifier.is_some_and(|identifier| weapon.spared_kinds.contains(&identifier.0)) {
                continue;
            }
            let Some(bounds) = body_bounds(&transform, movement.as_deref(), physics, player) else { continue };
            if !area.intersects(&bounds) {
                continue;
            }
            let offset = feet_of(&transform, player) - victim_feet;
            let push = weapon.push(offset.length());
            let direction = push_direction(offset);
            let motion = Vec3::new(direction.x * push, weapon.knockback_lift, direction.z * push);
            match movement {
                Some(mut movement) => {
                    let velocity = movement.state.velocity + motion;
                    movement.state.velocity = velocity;
                    movement.set_knockback(velocity);
                    impulses.write(PlayerImpulseMessage { entity, velocity });
                }
                None => transform.velocity += motion,
            }
        }
    }
}

fn submerged_or_dusty(level: Option<&Level>, blocks: &BlockRegistry, dimension: i32, feet: Vec3, dust_blocks: &[&str]) -> bool {
    let Some(level) = level else { return false };
    let cell = feet.floor().as_ivec3();
    let Some(id) = level.get_block(dimension, cell.x, cell.y, cell.z, 0) else { return false };
    let Some(permutation) = blocks.get_permutation(id) else { return false };
    let identifier = permutation.get_identifier();
    identifier.ends_with("water") || identifier.ends_with("lava") || dust_blocks.contains(&identifier)
}

pub struct SmashPlugin;

impl Plugin for SmashPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SmashRules>()
            .add_message::<LevelSoundMessage>()
            .add_message::<LevelEventMessage>()
            .add_message::<PlayerImpulseMessage>()
            .add_systems(Tick, smash_effects.in_set(DamageSet::Done));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::fall::Footing;
    use crate::vanilla::melee::vanilla_mace;
    use bevy_ecs::message::Messages;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;

    const MACE_ID: i16 = 9;

    fn world() -> World {
        let mut world = World::new();
        let mut rules = SmashRules::default();
        rules.weapons.insert(MACE_ID, vanilla_mace());
        world.insert_resource(rules);
        world.insert_resource(BlockRegistry::new());
        world.init_resource::<Messages<DamageDealtMessage>>();
        world.init_resource::<Messages<LevelSoundMessage>>();
        world.init_resource::<Messages<LevelEventMessage>>();
        world.init_resource::<Messages<PlayerImpulseMessage>>();
        world
    }

    fn spawn_smasher(world: &mut World, fall: f32) -> Entity {
        let mut inventory = PlayerInventory::new();
        inventory.main_mut().set(
            0,
            ItemStack {
                id: MACE_ID,
                count: 1,
                ..ItemStack::default()
            },
        );
        let mut tracker = FallTracker::default();
        tracker.update(100.0, Footing::Airborne);
        tracker.update(100.0 - fall, Footing::Airborne);
        world
            .spawn((
                Player,
                Transform::at(Vec3::new(0.0, 64.0 + PLAYER_EYE_HEIGHT, 0.0)),
                DimensionId(0),
                Health::default(),
                inventory,
                PlayerFlags::default(),
                tracker,
            ))
            .id()
    }

    fn spawn_mob(world: &mut World, position: Vec3) -> Entity {
        world
            .spawn((
                Transform::at(position),
                DimensionId(0),
                Health::default(),
                Physics {
                    width: 0.6,
                    height: 1.8,
                    gravity: 0.0,
                    drag: 0.0,
                    on_ground: true,
                },
            ))
            .id()
    }

    fn smash(world: &mut World, attacker: Entity, victim: Entity) {
        world.write_message(DamageDealtMessage::new(victim, 10.0, DamageSource::MaceSmash(attacker)));
        world.run_system_once(smash_effects).unwrap();
    }

    fn drain<M: bevy_ecs::message::Message>(world: &mut World) -> Vec<M> {
        world.resource_mut::<Messages<M>>().drain().collect()
    }

    #[test]
    fn a_smash_protects_the_attacker_from_the_fall_and_plays_the_air_sound() {
        let mut world = world();
        let attacker = spawn_smasher(&mut world, 6.0);
        let victim = spawn_mob(&mut world, Vec3::new(1.0, 64.0, 0.0));
        smash(&mut world, attacker, victim);

        assert_eq!(world.get::<FallProtection>(attacker).unwrap().y, 64.0);
        let sounds: Vec<LevelSoundMessage> = drain(&mut world);
        assert_eq!(sounds.len(), 1);
        assert_eq!(sounds[0].name, "mace.smash_air");
        assert_eq!(sounds[0].position, Vec3::new(0.0, 64.0, 0.0));
    }

    #[test]
    fn a_short_fall_smashes_without_side_effects() {
        let mut world = world();
        let attacker = spawn_smasher(&mut world, 1.0);
        let victim = spawn_mob(&mut world, Vec3::new(1.0, 64.0, 0.0));
        smash(&mut world, attacker, victim);
        assert!(world.get::<FallProtection>(attacker).is_none());
        assert!(drain::<LevelSoundMessage>(&mut world).is_empty());
    }

    #[test]
    fn nearby_mobs_are_pushed_away_and_up_but_the_victim_and_armor_stands_are_not() {
        let mut world = world();
        let attacker = spawn_smasher(&mut world, 6.0);
        let victim = spawn_mob(&mut world, Vec3::new(5.0, 64.0, 0.0));
        let bystander = spawn_mob(&mut world, Vec3::new(6.0, 64.0, 0.0));
        let far = spawn_mob(&mut world, Vec3::new(20.0, 64.0, 0.0));
        let stand = spawn_mob(&mut world, Vec3::new(5.0, 64.0, 1.0));
        world.entity_mut(stand).insert(ActorIdentifier("minecraft:armor_stand"));
        smash(&mut world, attacker, victim);

        let velocity = world.get::<Transform>(bystander).unwrap().velocity;
        assert!((velocity.x - 0.9).abs() < 1e-5 && velocity.z.abs() < 1e-5);
        assert!((velocity.y - 0.6).abs() < 1e-5);
        assert_eq!(world.get::<Transform>(victim).unwrap().velocity, Vec3::ZERO);
        assert_eq!(world.get::<Transform>(far).unwrap().velocity, Vec3::ZERO);
        assert_eq!(world.get::<Transform>(stand).unwrap().velocity, Vec3::ZERO);
    }

    #[test]
    fn a_grounded_victim_raises_ground_dust_at_its_feet() {
        let mut world = world();
        let attacker = spawn_smasher(&mut world, 6.0);
        let victim = spawn_mob(&mut world, Vec3::new(1.0, 64.0, 0.0));
        world.entity_mut(victim).insert(MobMovement::new(0.6, 1.8, 0.1, 0.0));
        world.get_mut::<MobMovement>(victim).unwrap().state.on_ground = true;
        smash(&mut world, attacker, victim);
        let events: Vec<LevelEventMessage> = drain(&mut world);
        assert_eq!(events.len(), 1);
        assert_eq!((events[0].event_id, events[0].position), (9815, Vec3::new(1.0, 64.0, 0.0)));
        let sounds: Vec<LevelSoundMessage> = drain(&mut world);
        assert_eq!(sounds[0].name, "mace.heavy_smash_ground");
    }

    #[test]
    fn fall_protection_limits_the_landing_distance_to_the_drop_below_the_smash() {
        let protection = FallProtection::starting_at(64.0, None);
        assert_eq!(protection.effective_distance(64.0, 12.0), 0.0);
        assert_eq!(protection.effective_distance(60.0, 12.0), 4.0);
        assert_eq!(protection.effective_distance(40.0, 12.0), 12.0);
        assert_eq!(protection.effective_distance(65.0, 12.0), 0.0);
        assert_eq!(FallProtection::starting_at(70.0, Some(&protection)).y, 64.0);
    }

    #[test]
    fn fall_protection_ends_after_forty_ticks_on_the_ground_or_when_teleported() {
        let mut protection = FallProtection::starting_at(64.0, None);
        assert!(!protection.expired(false, false));
        assert!(protection.expired(true, false) && protection.expired(false, true));
        protection.ticks = 41;
        assert!(protection.expired(false, false));
    }

    #[test]
    fn the_push_direction_is_zero_inside_the_minimum_distance() {
        assert_eq!(push_direction(Vec3::new(1e-5, 0.0, 0.0)), Vec3::ZERO);
        assert_eq!(push_direction(Vec3::new(0.0, 0.0, 2.0)), Vec3::Z);
    }
}
