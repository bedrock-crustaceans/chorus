pub mod sync;

use crate::actor::ai::AiRng;
use crate::actor::physics::{BlockCollision, Physics};
use crate::actor::projectile::{Projectile, Projectiles, SoundName, rotation_for_velocity};
use crate::actor::query::ActorView;
use crate::actor::targeting::{Means, Reach, Reaches, Targeting, ask_targets};
use crate::actor::ticking::Active;
use crate::actor::viewers::Presence;
use crate::actor::viewers::{Despawn, Viewers};
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::inventory::PlayerInventory;
use crate::item::item_stack::ItemStack;
use crate::level::{DimensionAccess, DimensionId, Dimensions, LevelSoundRequest};
use crate::math::Aabb;
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageIds, DamageRequest, DamageSource, DamageStage, Dead, Health};
use crate::player::item_use::{ItemUseKind, ItemUsed, ItemUsedOnBlock};
use crate::player::movement::AuthoritativeMovement;
use crate::player::{Player, PlayerFlags};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use crate::world::tnt::seen_fraction;
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, IntoSystem, Query, Res, ResMut, With, Without};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::Vec3;
use serde::Deserialize;

const NO_SOUND_DATA: i32 = -1;
const BLOCK_USE_DIRECTION: Vec3 = Vec3::Y;

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RocketLifetime {
    pub base: u32,
    pub per_flight: u32,
    pub bare: u32,
    pub spreads: [u32; 2],
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RocketBurst {
    pub radius: f32,
    pub attached_base: f32,
    pub per_star: f32,
}

impl RocketBurst {
    pub fn attached_damage(&self, stars: u32) -> f32 {
        self.attached_base + self.per_star * stars as f32
    }

    pub fn bystander_damage(&self, stars: u32, distance: f32) -> Option<f32> {
        (distance <= self.radius).then(|| stars as f32 * ((self.radius - distance) / self.radius).sqrt())
    }
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RocketDefinition {
    pub item: String,
    pub compound: String,
    pub flight: String,
    pub explosions: String,
    pub lifetime: RocketLifetime,
    pub acceleration: f32,
    pub direction_pull: f32,
    pub init_noise: f32,
    pub width: f32,
    pub height: f32,
    pub launch_sound: SoundName,
    pub burst: RocketBurst,
}

impl RocketDefinition {
    fn fireworks<'a>(&self, item: &'a ItemStack) -> Option<&'a nbtx::Compound> {
        let Some(nbtx::Value::Compound(extra)) = item.data.as_ref().and_then(|data| data.extra.as_ref()) else {
            return None;
        };
        match extra.get(self.compound.as_bytes()) {
            Some(nbtx::Value::Compound(fireworks)) => Some(fireworks),
            _ => None,
        }
    }

    pub fn lifetime(&self, item: &ItemStack, mut roll: impl FnMut(u32) -> u32) -> u32 {
        let Some(fireworks) = self.fireworks(item) else {
            return self.lifetime.bare;
        };
        let flight = match fireworks.get(self.flight.as_bytes()) {
            Some(nbtx::Value::Byte(flight)) => (*flight).max(0) as u32,
            _ => 0,
        };
        self.lifetime.per_flight * flight + self.lifetime.base + roll(self.lifetime.spreads[0]) + roll(self.lifetime.spreads[1])
    }

    pub fn stars(&self, item: &ItemStack) -> u32 {
        match self.fireworks(item).and_then(|fireworks| fireworks.get(self.explosions.as_bytes())) {
            Some(nbtx::Value::List(list)) => list.len() as u32,
            _ => 0,
        }
    }

    pub fn initial_velocity(&self, direction: Vec3, mut noise: impl FnMut() -> f32) -> Vec3 {
        Vec3::new(noise(), noise(), noise()) * self.init_noise + direction * self.direction_pull
    }

    pub fn next_velocity(&self, velocity: Vec3, direction: Vec3) -> Vec3 {
        velocity * self.acceleration + direction * self.direction_pull
    }
}

#[derive(Component, Clone, Debug)]
pub struct Rocket {
    pub identifier: String,
    pub item: ItemStack,
    pub age: u32,
    pub lifetime: u32,
    pub direction: Vec3,
    pub attached: Option<Entity>,
}

#[derive(Message, Clone, Debug)]
pub struct RocketExploded {
    pub rocket: Entity,
    pub dimension: DimensionId,
    pub position: Vec3,
    pub attached: Option<Entity>,
    pub stars: u32,
    pub burst: RocketBurst,
}

impl Projectiles {
    pub fn rocket_for_item(&self, items: &ItemRegistry, item: i16) -> Option<(&String, &RocketDefinition)> {
        let identifier = items.identifier(item)?;
        self.rockets.iter().find(|(_, definition)| definition.item == identifier)
    }
}

#[allow(clippy::too_many_arguments)]
pub fn spawn_rocket(
    commands: &mut Commands,
    server_state: &mut ServerState,
    rng: &mut AiRng,
    identifier: &str,
    definition: &RocketDefinition,
    item: ItemStack,
    position: Vec3,
    direction: Vec3,
    attached: Option<Entity>,
    dimension: DimensionId,
) -> (Entity, u32) {
    let lifetime = definition.lifetime(&item, |bound| rng.below(bound));
    let velocity = definition.initial_velocity(direction, || rng.gaussian());
    let actor = ActorId {
        unique_id: server_state.get_unique_id(),
        runtime_id: server_state.get_runtime_id(),
    };
    let entity = commands
        .spawn((
            Rocket {
                identifier: identifier.to_owned(),
                item,
                age: 0,
                lifetime,
                direction,
                attached,
            },
            actor,
            Transform {
                position,
                velocity,
                rotation: rotation_for_velocity(velocity, 0.0),
            },
            dimension,
            Viewers::default(),
        ))
        .id();
    (entity, lifetime)
}

type Flying = (Entity, &'static mut Rocket, &'static mut Transform, &'static DimensionId);

pub fn tick_rockets(
    mut rockets: Query<Flying, (Without<Despawn>, With<Active>)>,
    owners: Query<(&Transform, Option<&AuthoritativeMovement>), Without<Rocket>>,
    definitions: Res<Projectiles>,
    level: Option<Dimensions>,
    blocks: Option<Res<BlockRegistry>>,
    mut sounds: MessageWriter<LevelSoundRequest>,
    mut bursts: MessageWriter<RocketExploded>,
    mut commands: Commands,
) {
    for (entity, mut rocket, mut transform, dimension) in &mut rockets {
        let Some(definition) = definitions.rockets.get(&rocket.identifier) else {
            commands.entity(entity).insert(Despawn);
            continue;
        };
        match rocket.attached {
            Some(owner) => {
                if let Ok((owner_transform, movement)) = owners.get(owner) {
                    transform.position = owner_transform.position;
                    transform.velocity = movement.map_or(owner_transform.velocity, |movement| movement.state.velocity);
                }
            }
            None => {
                let mut velocity = definition.next_velocity(transform.velocity, rocket.direction);
                match level.as_ref().map(|level| level as &dyn DimensionAccess).zip(blocks.as_deref()) {
                    Some((level, blocks)) => {
                        let collision = BlockCollision {
                            level,
                            blocks,
                            dimension: *dimension,
                            air: blocks.get_block_id("minecraft:air"),
                            moving: None,
                        };
                        let (moved, blocked) = collision.shift(&Physics::new(definition.width, definition.height, 0.0, 0.0), transform.position, velocity);
                        for axis in 0..3 {
                            if blocked[axis] {
                                velocity[axis] = 0.0;
                            }
                        }
                        transform.position = moved;
                    }
                    None => transform.position += velocity,
                }
                transform.velocity = velocity;
                transform.rotation = rotation_for_velocity(velocity, transform.rotation.y);
            }
        }
        if rocket.age == 0 {
            sounds.write(LevelSoundRequest {
                dimension: *dimension,
                name: definition.launch_sound.0.into(),
                position: transform.position,
                data: NO_SOUND_DATA,
                source: None,
            });
        }
        rocket.age += 1;
        if rocket.age > rocket.lifetime {
            bursts.write(RocketExploded {
                rocket: entity,
                dimension: *dimension,
                position: transform.position,
                attached: rocket.attached,
                stars: definition.stars(&rocket.item),
                burst: definition.burst,
            });
            commands.entity(entity).insert(Despawn);
        }
    }
}

type Victim = (Entity, ActorView, &'static DimensionId, Presence);

pub fn reach_of_rockets(mut bursts: MessageReader<RocketExploded>) -> Reaches {
    let reaches = bursts.read().map(|burst| Reach {
        by: Some(burst.rocket),
        owner: None,
        dimension: burst.dimension,
        area: Aabb::new(burst.position, burst.position).grow(burst.burst.radius),
    });
    Reaches::new(Means::Firework, reaches)
}

#[allow(clippy::too_many_arguments)]
pub fn burst_rockets(
    mut bursts: MessageReader<RocketExploded>,
    victims: Query<Victim, (With<Health>, Without<Dead>, Without<Projectile>, Without<Rocket>)>,
    level: Option<Dimensions>,
    blocks: Option<Res<BlockRegistry>>,
    targeting: Targeting,
    mut ids: ResMut<DamageIds>,
    mut requests: MessageWriter<DamageRequest>,
) {
    for burst in bursts.read() {
        if burst.stars == 0 {
            continue;
        }
        if let Some(attached) = burst.attached {
            requests.write(DamageRequest::new(
                ids.allocate(),
                attached,
                burst.burst.attached_damage(burst.stars),
                DamageSource::Fireworks(burst.rocket),
            ));
        }
        for (entity, actor, dimension, presence) in &victims {
            if Some(entity) == burst.attached || *dimension != burst.dimension || !presence.is_present() || !targeting.allows(Means::Firework, burst.rocket, entity) {
                continue;
            }
            let Some(dimensions) = actor.dimensions() else { continue };
            let feet = actor.feet();
            let distance = burst.position.distance(actor.centre());
            let Some(amount) = burst.burst.bystander_damage(burst.stars, distance) else { continue };
            let visible = level
                .as_ref()
                .zip(blocks.as_ref())
                .is_none_or(|(level, blocks)| seen_fraction(level, blocks, burst.dimension, burst.position, feet, dimensions.width(), dimensions.height) > 0.0);
            if visible {
                requests.write(DamageRequest::new(ids.allocate(), entity, amount, DamageSource::Fireworks(burst.rocket)));
            }
        }
    }
}

type User = (
    &'static Transform,
    &'static DimensionId,
    &'static Gamemode,
    &'static mut PlayerInventory,
    &'static PlayerFlags,
    Option<&'static mut AuthoritativeMovement>,
    Has<Dead>,
);

fn consume_one(inventory: &mut PlayerInventory, slot: usize) {
    let Some(stack) = inventory.main().get(slot).cloned() else { return };
    let remaining = ItemStack {
        count: stack.count.saturating_sub(1),
        ..stack
    };
    inventory.main_mut().set(slot, if remaining.is_empty() { ItemStack::air() } else { remaining });
}

#[allow(clippy::too_many_arguments)]
pub fn use_rockets(
    mut uses: MessageReader<ItemUsed>,
    mut on_blocks: MessageReader<ItemUsedOnBlock>,
    definitions: Res<Projectiles>,
    items: Res<ItemRegistry>,
    mut users: Query<User, With<Player>>,
    mut rng: ResMut<AiRng>,
    mut server_state: ResMut<ServerState>,
    mut commands: Commands,
) {
    for message in uses.read() {
        if message.kind != ItemUseKind::Start {
            continue;
        }
        let Some((identifier, definition)) = definitions.rocket_for_item(&items, message.item) else {
            continue;
        };
        let Ok((transform, dimension, gamemode, mut inventory, flags, movement, dead)) = users.get_mut(message.entity) else {
            continue;
        };
        let slot = usize::from(message.slot);
        let Some(item) = inventory
            .main()
            .get(slot)
            .filter(|held| held.id == message.item && !held.is_empty())
            .map(|held| ItemStack { count: 1, ..held.clone() })
        else {
            continue;
        };
        if dead || !gamemode.allows_interaction() || !flags.gliding {
            continue;
        }
        let (_, lifetime) = spawn_rocket(
            &mut commands,
            &mut server_state,
            &mut rng,
            identifier,
            definition,
            item,
            transform.position,
            Vec3::ZERO,
            Some(message.entity),
            *dimension,
        );
        if let Some(mut movement) = movement {
            movement.state.firework_boost_ticks = lifetime;
        }
        if *gamemode != Gamemode::Creative {
            consume_one(&mut inventory, slot);
        }
    }
    for message in on_blocks.read() {
        let Some((identifier, definition)) = definitions.rocket_for_item(&items, message.item) else {
            continue;
        };
        let Ok((_, dimension, gamemode, mut inventory, flags, _, dead)) = users.get_mut(message.entity) else {
            continue;
        };
        let slot = usize::from(message.slot);
        let Some(item) = inventory
            .main()
            .get(slot)
            .filter(|held| held.id == message.item && !held.is_empty())
            .map(|held| ItemStack { count: 1, ..held.clone() })
        else {
            continue;
        };
        if dead || !gamemode.allows_interaction() || flags.gliding {
            continue;
        }
        spawn_rocket(
            &mut commands,
            &mut server_state,
            &mut rng,
            identifier,
            definition,
            item,
            message.position.as_vec3() + message.click,
            BLOCK_USE_DIRECTION,
            None,
            *dimension,
        );
        if *gamemode != Gamemode::Creative {
            consume_one(&mut inventory, slot);
        }
    }
}

pub struct FireworkPlugin;

impl Plugin for FireworkPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<RocketExploded>()
            .add_message::<ItemUsedOnBlock>()
            .add_systems(crate::schedule::Actors, (use_rockets, tick_rockets).chain().in_set(crate::schedule::ActorStage::Tick))
            .add_systems(
                crate::schedule::Actors,
                (reach_of_rockets.pipe(ask_targets), burst_rockets).chain().in_set(DamageStage::Request).after(tick_rockets),
            )
            .add_systems(
                crate::schedule::Dimensions,
                sync::send_rocket_spawns.in_set(crate::schedule::ReplicateStage::Spawn).after(crate::actor::SpawnSystems::Actors),
            )
            .add_systems(crate::schedule::Actors, sync::send_rocket_bursts.in_set(crate::schedule::SyncStage::State));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definition() -> RocketDefinition {
        RocketDefinition {
            item: "minecraft:firework_rocket".into(),
            compound: "Fireworks".into(),
            flight: "Flight".into(),
            explosions: "Explosions".into(),
            lifetime: RocketLifetime {
                base: 10,
                per_flight: 10,
                bare: 10,
                spreads: [6, 7],
            },
            acceleration: 1.05,
            direction_pull: 0.03,
            init_noise: 0.001,
            width: 0.25,
            height: 0.25,
            launch_sound: SoundName("firework.launch"),
            burst: RocketBurst {
                radius: 5.0,
                attached_base: 5.0,
                per_star: 2.0,
            },
        }
    }

    fn rocket_item(flight: Option<i8>, stars: usize) -> ItemStack {
        let mut fireworks = nbtx::Compound::new();
        if let Some(flight) = flight {
            fireworks.insert("Flight".into(), nbtx::Value::Byte(flight));
        }
        let explosions: Vec<nbtx::Compound> = (0..stars).map(|_| nbtx::Compound::new()).collect();
        fireworks.insert("Explosions".into(), nbtx::Value::List(nbtx::ValueList::Compound(explosions)));
        let mut extra = nbtx::Compound::new();
        extra.insert("Fireworks".into(), nbtx::Value::Compound(fireworks));
        let mut item = ItemStack {
            id: 1,
            count: 1,
            ..ItemStack::default()
        };
        item.edit_data(|data| data.extra = Some(nbtx::Value::Compound(extra)));
        item
    }

    #[test]
    fn the_lifetime_is_ten_per_flight_plus_ten_plus_two_rolls_and_ten_without_a_compound() {
        let definition = definition();
        assert_eq!(definition.lifetime(&ItemStack::default(), |_| 99), 10);
        assert_eq!(definition.lifetime(&rocket_item(Some(2), 0), |_| 0), 30);
        assert_eq!(definition.lifetime(&rocket_item(Some(3), 0), |bound| bound - 1), 10 * 3 + 10 + 5 + 6);
        assert_eq!(definition.lifetime(&rocket_item(None, 0), |_| 0), 10);
    }

    #[test]
    fn a_free_rocket_speeds_up_by_one_point_oh_five_and_its_direction_pull() {
        let definition = definition();
        let direction = Vec3::Y;
        let start = definition.initial_velocity(direction, || 0.0);
        assert!(start.abs_diff_eq(Vec3::new(0.0, 0.03, 0.0), 1e-7));
        let next = definition.next_velocity(start, direction);
        assert!((next.y - (0.03 * 1.05 + 0.03)).abs() < 1e-7);
        let mut velocity = start;
        for _ in 0..10 {
            velocity = definition.next_velocity(velocity, direction);
        }
        assert!(velocity.y > next.y * 1.5);
    }

    #[test]
    fn the_burst_hurts_the_attached_entity_by_five_plus_two_per_star_and_others_by_distance() {
        let burst = definition().burst;
        assert_eq!(burst.attached_damage(3), 11.0);
        assert_eq!(burst.bystander_damage(4, 0.0), Some(4.0));
        assert!((burst.bystander_damage(4, 4.0).unwrap() - 4.0 * (0.2f32).sqrt()).abs() < 1e-6);
        assert_eq!(burst.bystander_damage(4, 5.5), None);
    }

    #[test]
    fn the_star_count_is_the_length_of_the_explosions_list() {
        let definition = definition();
        assert_eq!(definition.stars(&rocket_item(Some(1), 3)), 3);
        assert_eq!(definition.stars(&ItemStack::default()), 0);
    }

    mod systems {
        use super::*;
        use crate::player::movement::input_queue;
        use bevy_ecs::message::Messages;
        use bevy_ecs::prelude::{Schedule, World};
        use bevy_ecs::system::RunSystemOnce;

        fn movement() -> AuthoritativeMovement {
            AuthoritativeMovement::new(Vec3::ZERO, input_queue::InputQueue::new(4, 4))
        }

        fn world_with_items() -> (World, i16) {
            let mut world = World::new();
            world.run_system_once(ItemRegistry::init).expect("item registry loads");
            let rocket = world.resource::<ItemRegistry>().get("minecraft:firework_rocket").expect("rocket item");
            world.insert_resource(crate::actor::projectile::sync::vanilla_projectiles());
            world.insert_resource(AiRng::new(7));
            world.insert_resource(ServerState::new());
            world.init_resource::<Messages<ItemUsed>>();
            world.init_resource::<Messages<ItemUsedOnBlock>>();
            world.init_resource::<Messages<RocketExploded>>();
            world.init_resource::<Messages<DamageRequest>>();
            world.init_resource::<Messages<LevelSoundRequest>>();
            world.insert_resource(DamageIds::default());
            (world, rocket)
        }

        fn player(world: &mut World, rocket: i16, gliding: bool) -> Entity {
            let mut inventory = PlayerInventory::new();
            inventory.main_mut().set(
                0,
                ItemStack {
                    id: rocket,
                    count: 2,
                    ..ItemStack::default()
                },
            );
            world
                .spawn((
                    Player,
                    Transform::default(),
                    DimensionId(0),
                    Gamemode::Survival,
                    inventory,
                    PlayerFlags { gliding, ..PlayerFlags::default() },
                    movement(),
                ))
                .id()
        }

        fn use_rocket(world: &mut World, entity: Entity, rocket: i16) {
            world.resource_mut::<Messages<ItemUsed>>().write(ItemUsed::start(entity, rocket, 0));
            let mut schedule = Schedule::default();
            schedule.add_systems(use_rockets);
            schedule.run(world);
        }

        #[test]
        fn a_rocket_used_while_gliding_attaches_boosts_the_elytra_for_its_lifetime_and_is_consumed() {
            let (mut world, rocket) = world_with_items();
            let entity = player(&mut world, rocket, true);
            use_rocket(&mut world, entity, rocket);
            let attached: Vec<Rocket> = world.query::<&Rocket>().iter(&world).cloned().collect();
            assert_eq!(attached.len(), 1);
            assert_eq!(attached[0].attached, Some(entity));
            let boost = world.get::<AuthoritativeMovement>(entity).unwrap().state.firework_boost_ticks;
            assert_eq!(boost, attached[0].lifetime);
            assert_eq!(world.get::<PlayerInventory>(entity).unwrap().main().get(0).unwrap().count, 1);
        }

        #[test]
        fn a_free_rocket_stops_against_a_block_instead_of_flying_through_it() {
            let (mut world, _) = world_with_items();
            let mut blocks = BlockRegistry::new();
            blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
            let dimension = crate::tests::flat_dimension_on(&blocks, "minecraft:grass_block");
            crate::tests::spawn_level(&mut world, dimension);
            world.insert_resource(blocks);
            let identifier = world.resource::<Projectiles>().rockets.keys().next().cloned().expect("a rocket definition");
            let rocket = world
                .spawn((
                    Rocket {
                        identifier,
                        item: ItemStack::default(),
                        age: 0,
                        lifetime: 1000,
                        direction: Vec3::NEG_Y,
                        attached: None,
                    },
                    Transform {
                        position: Vec3::new(8.5, 6.0, 8.5),
                        velocity: Vec3::new(0.0, -0.5, 0.0),
                        rotation: glam::Vec2::ZERO,
                    },
                    DimensionId(0),
                    crate::actor::ticking::Active,
                ))
                .id();
            let mut schedule = Schedule::default();
            schedule.add_systems(tick_rockets);
            for _ in 0..20 {
                schedule.run(&mut world);
            }
            let transform = world.get::<Transform>(rocket).unwrap();
            assert!((transform.position.y - 4.0).abs() < 1e-3, "rocket at {}", transform.position);
            assert!(transform.velocity.y.abs() < 1.0);
            assert_eq!(transform.position.x, 8.5);
        }

        #[test]
        fn a_rocket_does_nothing_in_the_air_unless_gliding() {
            let (mut world, rocket) = world_with_items();
            let entity = player(&mut world, rocket, false);
            use_rocket(&mut world, entity, rocket);
            assert_eq!(world.query::<&Rocket>().iter(&world).count(), 0);
            assert_eq!(world.get::<PlayerInventory>(entity).unwrap().main().get(0).unwrap().count, 2);
        }

        #[test]
        fn a_rocket_used_on_a_block_spawns_at_the_click_point_flying_up_but_not_while_gliding() {
            let (mut world, rocket) = world_with_items();
            let entity = player(&mut world, rocket, false);
            let click = ItemUsedOnBlock {
                entity,
                item: rocket,
                slot: 0,
                position: glam::IVec3::new(10, 64, -3),
                face: 1,
                click: Vec3::new(0.5, 1.0, 0.25),
                sequence: 0,
            };
            world.resource_mut::<Messages<ItemUsedOnBlock>>().write(click);
            let mut schedule = Schedule::default();
            schedule.add_systems(use_rockets);
            schedule.run(&mut world);
            let spawned: Vec<(Rocket, Transform)> = world.query::<(&Rocket, &Transform)>().iter(&world).map(|(rocket, transform)| (rocket.clone(), *transform)).collect();
            assert_eq!(spawned.len(), 1);
            assert_eq!(spawned[0].0.attached, None);
            assert_eq!(spawned[0].0.direction, Vec3::Y);
            assert!(spawned[0].1.position.abs_diff_eq(Vec3::new(10.5, 65.0, -2.75), 1e-6));
            let gliding = player(&mut world, rocket, true);
            world.resource_mut::<Messages<ItemUsedOnBlock>>().write(ItemUsedOnBlock { entity: gliding, ..click });
            schedule.run(&mut world);
            assert_eq!(world.query::<&Rocket>().iter(&world).count(), 1);
        }

        #[test]
        fn the_burst_hurts_the_attached_player_and_nearby_mobs_by_the_star_count() {
            let (mut world, rocket) = world_with_items();
            let attached = world.spawn((Transform::default(), DimensionId(0), Health::new(20.0))).id();
            let near = world
                .spawn((Transform::at(Vec3::new(1.0, 0.0, 0.0)), DimensionId(0), Health::new(20.0), Physics::new(0.6, 1.8, 0.0, 0.0)))
                .id();
            let far = world
                .spawn((Transform::at(Vec3::new(30.0, 0.0, 0.0)), DimensionId(0), Health::new(20.0), Physics::new(0.6, 1.8, 0.0, 0.0)))
                .id();
            let _ = rocket;
            world.resource_mut::<Messages<RocketExploded>>().write(RocketExploded {
                rocket: Entity::PLACEHOLDER,
                dimension: DimensionId(0),
                position: Vec3::ZERO,
                attached: Some(attached),
                stars: 3,
                burst: definition().burst,
            });
            let mut schedule = Schedule::default();
            schedule.add_systems(burst_rockets);
            schedule.run(&mut world);
            let requests: Vec<DamageRequest> = world.resource_mut::<Messages<DamageRequest>>().drain().collect();
            let amount = |entity| requests.iter().find(|request| request.entity == entity).map(|request| request.amount);
            assert_eq!(amount(attached), Some(11.0));
            let distance = Vec3::new(1.0, 0.9, 0.0).length();
            assert!((amount(near).unwrap() - 3.0 * ((5.0 - distance) / 5.0f32).sqrt()).abs() < 1e-5);
            assert_eq!(amount(far), None);
            assert!(requests.iter().all(|request| request.source == DamageSource::Fireworks(Entity::PLACEHOLDER)));
        }
    }
}
