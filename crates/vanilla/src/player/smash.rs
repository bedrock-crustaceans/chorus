use crate::actor::locomotion::MobMovement;
use crate::actor::query::{Actor, ActorView};
use crate::actor::storage::ActorIdentifier;
use crate::actor::targeting::{Means, Reach, Reaches, Targeting, ask_targets};
use crate::actor::viewers::Presence;
use crate::inventory::PlayerInventory;
use crate::item::item_stack::ItemStack;
use crate::level::{DimensionAccess, Dimensions};
use crate::level::{DimensionId, LevelEventRequest, LevelSoundRequest};
use crate::math::Aabb;
use crate::player::combat::{FIST_DAMAGE, MeleeAttack, MeleeBonus, MeleeDamageComponent, MeleeModifiers};
use crate::player::fall::{FallProtection, FallTracker};
use crate::player::health::{DamageDealt, DamageSource, DamageStage, Dead, Health};
use crate::player::movement::AuthoritativeMovement;
use crate::player::{Player, PlayerFlags};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, IntoSystem, Query, Res, ResMut, With, Without};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::Vec3;

const MACE: &str = "minecraft:mace";
const DAMAGE: f32 = 5.0;
const MIN_FALL: f32 = 1.5;
const HEAVY_FALL: f32 = 5.0;
const FALL_BONUS: [FallBonusSegment; 4] = [
    FallBonusSegment {
        up_to: 1.5,
        from: 0.0,
        base: 0.0,
        slope: 0.0,
    },
    FallBonusSegment {
        up_to: 3.0,
        from: 0.0,
        base: 0.0,
        slope: 4.0,
    },
    FallBonusSegment {
        up_to: 8.0,
        from: 3.0,
        base: 12.0,
        slope: 2.0,
    },
    FallBonusSegment {
        up_to: f32::INFINITY,
        from: 8.0,
        base: 22.0,
        slope: 1.0,
    },
];
const AIR_SOUND: &str = "mace.smash_air";
const GROUND_SOUND: &str = "mace.smash_ground";
const HEAVY_SOUND: &str = "mace.heavy_smash_ground";
const GROUND_DUST_EVENT: i32 = 9815;
const GROUND_DUST_BLOCKS: [&str; 1] = ["minecraft:powder_snow"];
const KNOCKBACK_RADIUS: f32 = 2.5;
const KNOCKBACK_SCALE: f32 = 0.6;
const KNOCKBACK_LIFT: f32 = 0.6;
const SPARED_KINDS: [&str; 1] = ["minecraft:armor_stand"];

const NO_SOUND_DATA: i32 = -1;
const MIN_DIRECTION_LENGTH: f32 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq)]
struct FallBonusSegment {
    up_to: f32,
    from: f32,
    base: f32,
    slope: f32,
}

pub fn is_mace(stack: &ItemStack, items: &ItemRegistry) -> bool {
    !stack.is_empty() && items.identifier(stack.id) == Some(MACE)
}

pub fn fall_bonus(fall: f32) -> f32 {
    FALL_BONUS
        .iter()
        .find(|segment| fall <= segment.up_to)
        .map_or(0.0, |segment| segment.base + segment.slope * (fall - segment.from))
}

pub fn smashes(fall: f32) -> bool {
    fall >= MIN_FALL
}

pub fn side_effects(fall: f32) -> bool {
    fall > MIN_FALL
}

pub fn sound(victim_grounded: bool, fall: f32) -> &'static str {
    match (victim_grounded, fall > HEAVY_FALL) {
        (false, _) => AIR_SOUND,
        (true, false) => GROUND_SOUND,
        (true, true) => HEAVY_SOUND,
    }
}

pub fn push(distance: f32) -> f32 {
    (KNOCKBACK_RADIUS - distance) * KNOCKBACK_SCALE
}

pub fn smash_attack(attack: &MeleeAttack) -> Option<MeleeBonus> {
    if !is_mace(attack.held, attack.items) {
        return None;
    }
    Some(MeleeBonus {
        damage: fall_bonus(attack.fall_distance),
        source: smashes(attack.fall_distance).then_some(DamageSource::MaceSmash(attack.attacker)),
    })
}

pub fn attach_mace_damage(mut items: ResMut<ItemRegistry>) {
    items.insert_component_for(MACE, MeleeDamageComponent { damage: FIST_DAMAGE + DAMAGE });
}

pub fn push_direction(offset: Vec3) -> Vec3 {
    let distance = offset.length();
    if distance < MIN_DIRECTION_LENGTH { Vec3::ZERO } else { offset / distance }
}

type Target = (Actor, &'static DimensionId, Option<&'static ActorIdentifier>, Presence);

type Smasher = (&'static FallTracker, &'static PlayerInventory, &'static PlayerFlags, Option<&'static FallProtection>);

fn grounded(movement: Option<&AuthoritativeMovement>, mob: Option<&MobMovement>) -> bool {
    movement.map(|movement| movement.state.on_ground).or_else(|| mob.map(|mob| mob.state.on_ground)).unwrap_or(false)
}

pub fn reach_of_smashes(mut dealt: MessageReader<DamageDealt>, victims: Query<(ActorView, &DimensionId)>) -> Reaches {
    let reaches = dealt.read().filter_map(|message| {
        let DamageSource::MaceSmash(attacker) = message.source else { return None };
        let (victim, dimension) = victims.get(message.entity).ok()?;
        let area = victim.aabb().unwrap_or_else(|| Aabb::from_feet(victim.feet(), 0.3, 1.8));
        Some(Reach {
            by: Some(attacker),
            owner: Some(attacker),
            dimension: *dimension,
            area: area.grow(KNOCKBACK_RADIUS),
        })
    });
    Reaches::new(Means::Smash, reaches)
}

#[allow(clippy::too_many_arguments)]
pub fn smash_effects(
    mut dealt: MessageReader<DamageDealt>,
    items: Res<ItemRegistry>,
    level: Option<Dimensions>,
    blocks: Res<BlockRegistry>,
    smashers: Query<Smasher, With<Player>>,
    mut bodies: Query<Target, (With<Health>, Without<Dead>)>,
    targeting: Targeting,
    mut sounds: MessageWriter<LevelSoundRequest>,
    mut events: MessageWriter<LevelEventRequest>,
    mut commands: Commands,
) {
    for message in dealt.read() {
        let DamageSource::MaceSmash(attacker) = message.source else { continue };
        if message.amount <= 0.0 {
            continue;
        }
        let Ok((tracker, inventory, flags, protection)) = smashers.get(attacker) else { continue };
        if !is_mace(inventory.held_item(), &items) || flags.gliding {
            continue;
        }
        let Ok((mut attacker_body, attacker_dimension, ..)) = bodies.get_mut(attacker) else {
            continue;
        };
        let fall = attacker_body
            .movement
            .as_deref()
            .map_or(tracker.distance(), |movement| movement.state.fall_distance.max(tracker.distance()));
        if !side_effects(fall) {
            continue;
        }
        let dimension = *attacker_dimension;
        let attacker_feet = attacker_body.view().feet();
        let mut settled = attacker_body.view().velocity();
        settled.y = 0.0;
        attacker_body.knockback(settled);
        commands.entity(attacker).insert(FallProtection::starting_at(attacker_feet.y, protection));

        let Ok((victim, victim_dimension, ..)) = bodies.get(message.entity) else {
            continue;
        };
        if *victim_dimension != dimension {
            continue;
        }
        let victim_feet = victim.view().feet();
        let victim_grounded = grounded(victim.movement, victim.mob);
        let victim_bounds = victim.view().aabb().unwrap_or_else(|| Aabb::from_feet(victim_feet, 0.3, 1.8));

        sounds.write(LevelSoundRequest {
            dimension,
            name: sound(victim_grounded, fall).into(),
            position: attacker_feet,
            data: NO_SOUND_DATA,
            source: None,
        });
        if victim_grounded || submerged_or_dusty(level.as_ref().map(|level| level as &dyn DimensionAccess), &blocks, dimension, victim_feet, &GROUND_DUST_BLOCKS) {
            events.write(LevelEventRequest {
                dimension,
                event_id: GROUND_DUST_EVENT,
                position: victim_feet,
                data: 0,
            });
        }

        let area = victim_bounds.grow(KNOCKBACK_RADIUS);
        for (mut body, other_dimension, identifier, presence) in &mut bodies {
            let entity = body.entity;
            if entity == attacker || entity == message.entity || *other_dimension != dimension {
                continue;
            }
            if !presence.is_present() || !targeting.allows(Means::Smash, attacker, entity) || identifier.is_some_and(|identifier| SPARED_KINDS.contains(&identifier.0)) {
                continue;
            }
            let Some(bounds) = body.view().aabb() else {
                continue;
            };
            if !area.intersects_inclusive(&bounds) {
                continue;
            }
            let offset = body.view().feet() - victim_feet;
            let push = push(offset.length());
            let direction = push_direction(offset);
            let motion = Vec3::new(direction.x * push, KNOCKBACK_LIFT, direction.z * push);
            body.push(motion);
        }
    }
}

fn submerged_or_dusty(level: Option<&dyn DimensionAccess>, blocks: &BlockRegistry, dimension: DimensionId, feet: Vec3, dust_blocks: &[&str]) -> bool {
    let Some(level) = level else { return false };
    let cell = feet.floor().as_ivec3();
    let Some(id) = level.get_block(dimension, cell.into(), 0) else { return false };
    let Some(permutation) = blocks.get_permutation(id) else { return false };
    let identifier = permutation.get_identifier();
    identifier.ends_with("water") || identifier.ends_with("lava") || dust_blocks.contains(&identifier)
}

pub struct MacePlugin;

impl Plugin for MacePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MeleeModifiers>();
        app.world_mut().resource_mut::<MeleeModifiers>().add(smash_attack);
        app.add_systems(crate::schedule::Actors, (reach_of_smashes.pipe(ask_targets), smash_effects).chain().in_set(DamageStage::Done))
            .add_systems(bevy_app::Startup, attach_mace_damage);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::physics::Physics;
    use crate::entity::components::transform::Transform;
    use crate::player::PLAYER_EYE_HEIGHT;
    use crate::player::fall::Footing;
    use crate::registry::item_registry::CustomItem;
    use bevy_ecs::entity::Entity;
    use bevy_ecs::message::Messages;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;

    fn world() -> World {
        let mut world = World::new();
        let mut items = ItemRegistry::new();
        items.register_item(CustomItem::new(MACE, nbtx::Compound::new()));
        world.insert_resource(items);
        world.insert_resource(BlockRegistry::new());
        world.init_resource::<Messages<DamageDealt>>();
        world.init_resource::<Messages<LevelSoundRequest>>();
        world.init_resource::<Messages<LevelEventRequest>>();
        world
    }

    fn spawn_smasher(world: &mut World, fall: f32) -> Entity {
        let mace = world.resource::<ItemRegistry>().get(MACE).unwrap();
        let mut inventory = PlayerInventory::new();
        inventory.main_mut().set(
            0,
            ItemStack {
                id: mace,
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
        world.write_message(DamageDealt::new(victim, 10.0, DamageSource::MaceSmash(attacker)));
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

        assert!((world.get::<FallProtection>(attacker).unwrap().y - 64.0).abs() < 1e-4);
        let sounds: Vec<LevelSoundRequest> = drain(&mut world);
        assert_eq!(sounds.len(), 1);
        assert_eq!(sounds[0].name.as_ref(), "mace.smash_air");
        assert!(sounds[0].position.distance(Vec3::new(0.0, 64.0, 0.0)) < 1e-4);
    }

    #[test]
    fn a_short_fall_smashes_without_side_effects() {
        let mut world = world();
        let attacker = spawn_smasher(&mut world, 1.0);
        let victim = spawn_mob(&mut world, Vec3::new(1.0, 64.0, 0.0));
        smash(&mut world, attacker, victim);
        assert!(world.get::<FallProtection>(attacker).is_none());
        assert!(drain::<LevelSoundRequest>(&mut world).is_empty());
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
        let events: Vec<LevelEventRequest> = drain(&mut world);
        assert_eq!(events.len(), 1);
        assert_eq!((events[0].event_id, events[0].position), (9815, Vec3::new(1.0, 64.0, 0.0)));
        let sounds: Vec<LevelSoundRequest> = drain(&mut world);
        assert_eq!(sounds[0].name.as_ref(), "mace.heavy_smash_ground");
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
    fn the_mace_bonus_follows_the_vanilla_table() {
        assert_eq!(fall_bonus(1.0), 0.0);
        assert_eq!(fall_bonus(1.5), 0.0);
        assert_eq!(fall_bonus(2.0), 8.0);
        assert_eq!(fall_bonus(3.0), 12.0);
        assert_eq!(fall_bonus(5.0), 16.0);
        assert_eq!(fall_bonus(8.0), 22.0);
        assert_eq!(fall_bonus(10.0), 24.0);
    }

    #[test]
    fn the_smash_picks_its_sound_from_the_victim_footing_and_fall() {
        assert_eq!(sound(false, 9.0), "mace.smash_air");
        assert_eq!(sound(true, 5.0), "mace.smash_ground");
        assert_eq!(sound(true, 5.1), "mace.heavy_smash_ground");
    }

    #[test]
    fn the_smash_needs_more_than_one_and_a_half_blocks_of_fall_for_side_effects() {
        assert!(smashes(1.5) && !side_effects(1.5));
        assert!(!smashes(1.4));
        assert!(side_effects(1.6));
    }

    #[test]
    fn nearby_push_fades_with_distance_and_reverses_past_the_radius() {
        assert!((push(0.0) - 1.5).abs() < 1e-6);
        assert!((push(1.5) - 0.6).abs() < 1e-6);
        assert!(push(3.0) < 0.0);
    }

    #[test]
    fn only_a_mace_hit_gets_the_fall_bonus_and_smashes() {
        let mut items = ItemRegistry::new();
        let mace = items.register_item(CustomItem::new(MACE, nbtx::Compound::new()));
        let attacker = Entity::PLACEHOLDER;
        let attack = |id, fall_distance| {
            let held = ItemStack { id, count: 1, ..ItemStack::default() };
            smash_attack(&MeleeAttack {
                attacker,
                held: &held,
                items: &items,
                fall_distance,
            })
        };
        assert_eq!(
            attack(mace, 3.0),
            Some(MeleeBonus {
                damage: 12.0,
                source: Some(DamageSource::MaceSmash(attacker))
            })
        );
        assert_eq!(attack(mace, 1.0), Some(MeleeBonus { damage: 0.0, source: None }));
        assert_eq!(attack(mace + 1, 3.0), None);
    }

    #[test]
    fn the_push_direction_is_zero_inside_the_minimum_distance() {
        assert_eq!(push_direction(Vec3::new(1e-5, 0.0, 0.0)), Vec3::ZERO);
        assert_eq!(push_direction(Vec3::new(0.0, 0.0, 2.0)), Vec3::Z);
    }
}
