pub mod sync;

use crate::actor::item::spawn_item;
use crate::actor::projectile::{ProjectileHit, ProjectileTarget};
use crate::actor::query::ActorView;
use crate::actor::targeting::{Means, Reach, Reaches, Targeting, ask_targets};
use crate::actor::ticking::Active;
use crate::actor::viewers::Presence;
use crate::actor::viewers::{Despawn, Viewers};
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::inventory::PlayerInventory;
use crate::item::item_entity::ItemEntity;
use crate::item::item_stack::ItemStack;
use crate::level::{DimensionId, LevelEventRequest, LevelSoundRequest};
use crate::math::Aabb;
use crate::player::Player;
use crate::player::effect::{ActiveEffect, EffectDose, EffectGiven, EffectKind, EffectRequest, EffectSystems, Effects};
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageStage, Dead};
use crate::player::item_use::{ItemUseKind, ItemUsed};
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use crate::world::presentation::{Audience, PlaySoundRequest};
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, IntoSystem, Query, Res, ResMut, Resource, With, Without};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::{Vec2, Vec3};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

pub use chorus_game::player::potion::*;

const NO_SOUND_DATA: i32 = -1;

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PotionEffect {
    pub effect: String,
    #[serde(default)]
    pub amplifier: u8,
    #[serde(default)]
    pub duration: i32,
}

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PotionDefinition {
    pub name: String,
    #[serde(default)]
    pub effects: Vec<PotionEffect>,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Drinkable {
    pub ticks: u32,
    #[serde(default)]
    pub leaves: Option<String>,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct CloudRules {
    pub actor: String,
    pub radius: f32,
    pub radius_on_use: f32,
    pub minimum_radius: f32,
    pub duration: u32,
    pub interval: u32,
    pub reapply: u32,
    pub instant_scale: f32,
    pub duration_divisor: i32,
    pub radius_update_interval: u32,
}

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Shattering {
    pub radius: f32,
    #[serde(default)]
    pub inflate_per_tick: f32,
    #[serde(default)]
    pub inflate_after: u32,
    #[serde(default)]
    pub max_inflate: f32,
    pub level_event: i32,
    pub sound: String,
    pub sound_range: f32,
    #[serde(default)]
    pub cloud: Option<CloudRules>,
}

#[derive(Resource, Deserialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct Potions {
    pub potions: HashMap<u32, PotionDefinition>,
    pub colours: HashMap<String, u32>,
    pub water_colour: u32,
    pub minimum_duration: i32,
    #[serde(skip)]
    pub drink_sound: &'static str,
    pub drinkable: HashMap<String, Drinkable>,
    pub shattering: HashMap<String, Shattering>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Delivery {
    Direct,
    Splash { scale: f32 },
    Cloud { instant_scale: f32, divisor: i32 },
}

impl Delivery {
    fn instant_scale(self) -> f32 {
        match self {
            Self::Direct => 1.0,
            Self::Splash { scale } => scale,
            Self::Cloud { instant_scale, .. } => instant_scale,
        }
    }

    fn duration(self, duration: i32) -> i32 {
        match self {
            Self::Direct => duration,
            Self::Splash { scale } => (scale * duration as f32 + 0.5) as i32,
            Self::Cloud { divisor, .. } => duration / divisor.max(1),
        }
    }
}

impl Potions {
    pub fn get(&self, meta: u32) -> Option<&PotionDefinition> {
        self.potions.get(&meta)
    }

    pub fn meta_of(&self, name: &str) -> Option<u32> {
        self.potions.iter().find(|(_, potion)| potion.name == name).map(|(meta, _)| *meta)
    }

    pub fn colour(&self, potion: Option<&PotionDefinition>) -> i32 {
        const OPAQUE: u32 = 0xFF00_0000;
        let effects = potion.map_or(&[][..], |potion| &potion.effects[..]);
        let weight: u32 = effects.iter().map(|effect| u32::from(effect.amplifier) + 1).sum();
        if weight == 0 {
            return (OPAQUE | self.water_colour) as i32;
        }
        let channel = |shift: u32| {
            let total: u32 = effects
                .iter()
                .map(|effect| ((self.colours.get(&effect.effect).copied().unwrap_or(self.water_colour) >> shift) & 0xFF) * (u32::from(effect.amplifier) + 1))
                .sum();
            total / weight
        };
        (OPAQUE | (channel(16) << 16) | (channel(8) << 8) | channel(0)) as i32
    }

    pub fn doses<'a>(&'a self, potion: &'a PotionDefinition, delivery: Delivery) -> impl Iterator<Item = (EffectKind, EffectDose)> + 'a {
        potion.effects.iter().filter_map(move |effect| {
            let kind = EffectKind::from_name(&effect.effect)?;
            if kind.is_instant() {
                return Some((
                    kind,
                    EffectDose::Instant {
                        amplifier: effect.amplifier,
                        scale: delivery.instant_scale(),
                    },
                ));
            }
            let duration = delivery.duration(effect.duration);
            (duration > self.minimum_duration).then(|| (kind, EffectDose::Lasting(ActiveEffect::new(effect.amplifier, duration))))
        })
    }

    pub fn apply(&self, potion: &PotionDefinition, delivery: Delivery, effects: &mut Effects, owner: Option<Entity>) {
        for (kind, dose) in self.doses(potion, delivery) {
            effects.give(kind, dose, owner);
        }
    }

    pub fn requests<'a>(&'a self, potion: &'a PotionDefinition, delivery: Delivery, entity: Entity, source: Option<Entity>) -> impl Iterator<Item = EffectRequest> + 'a {
        self.doses(potion, delivery).map(move |(kind, dose)| EffectRequest::new(entity, kind, dose, source))
    }
}

pub fn splash_scale(radius: f32, distance: f32) -> Option<f32> {
    (distance < radius).then_some(1.0 - distance / radius)
}

impl Shattering {
    pub fn inflate(&self, age: u32) -> f32 {
        (age.saturating_sub(self.inflate_after) as f32 * self.inflate_per_tick).min(self.max_inflate)
    }
}

#[derive(Component, Debug, Clone)]
pub struct PotionCloud {
    pub meta: u32,
    pub owner: Option<Entity>,
    pub rules: CloudRules,
    pub age: u32,
    pub radius: f32,
    base_radius: f32,
    victims: HashMap<Entity, u32>,
}

impl PotionCloud {
    pub fn new(meta: u32, owner: Option<Entity>, rules: CloudRules) -> Self {
        Self {
            meta,
            owner,
            radius: rules.radius,
            base_radius: rules.radius,
            rules,
            age: 0,
            victims: HashMap::new(),
        }
    }

    pub fn applies_now(&self) -> bool {
        self.age.is_multiple_of(self.rules.interval.max(1))
    }

    pub fn radius_at(&self, age: u32) -> f32 {
        self.base_radius - age as f32 * self.rules.radius_on_use / self.rules.duration.max(1) as f32
    }

    pub fn used(&mut self) {
        self.base_radius += self.rules.radius_on_use;
        self.radius = self.radius_at(self.age);
    }

    pub fn spent(&self) -> bool {
        self.age > self.rules.duration || self.radius < self.rules.minimum_radius
    }

    pub fn uses_left(&self) -> usize {
        if self.spent() {
            return 0;
        }
        if self.rules.radius_on_use >= 0.0 {
            return usize::MAX;
        }
        ((self.radius - self.rules.minimum_radius) / -self.rules.radius_on_use).floor() as usize + 1
    }

    pub fn may_affect(&mut self, entity: Entity) -> bool {
        let age = self.age;
        self.victims.retain(|_, until| *until > age);
        if self.victims.contains_key(&entity) {
            return false;
        }
        self.victims.insert(entity, age + self.rules.reapply);
        true
    }
}

#[derive(Message, Clone, Copy, Debug)]
pub struct CloudRadiusChanged {
    pub cloud: Entity,
}

type DrinkerQuery = (&'static mut Drinker, &'static PlayerInventory, &'static Gamemode, Has<Dead>);

pub fn start_drinking(mut uses: MessageReader<ItemUsed>, potions: Res<Potions>, items: Res<ItemRegistry>, mut players: Query<DrinkerQuery>) {
    for message in uses.read() {
        let Ok((mut drinker, inventory, gamemode, dead)) = players.get_mut(message.entity) else {
            continue;
        };
        match message.kind {
            ItemUseKind::Release => drinker.0 = None,
            ItemUseKind::Start => {
                let Some(drinkable) = items.identifier(message.item).and_then(|identifier| potions.drinkable.get(identifier)) else {
                    continue;
                };
                if drinker.0.is_none() && !dead && gamemode.allows_interaction() && inventory.held_item().id == message.item {
                    drinker.0 = Some(Drinking {
                        slot: message.slot,
                        item: message.item,
                        remaining: drinkable.ticks,
                    });
                }
            }
        }
    }
}

type Sipping = (
    &'static mut Drinker,
    &'static mut PlayerInventory,
    &'static mut Effects,
    &'static Gamemode,
    &'static Transform,
    &'static DimensionId,
    Has<Dead>,
);

pub fn tick_drinking(
    mut players: Query<Sipping, With<Player>>,
    potions: Res<Potions>,
    items: Res<ItemRegistry>,
    mut sounds: MessageWriter<LevelSoundRequest>,
    mut commands: Commands,
    mut server_state: ResMut<ServerState>,
) {
    for (mut drinker, mut inventory, mut effects, gamemode, transform, dimension, dead) in &mut players {
        let Some(mut drinking) = drinker.0 else { continue };
        let held = inventory.held_item().clone();
        if dead || inventory.held_slot() != drinking.slot || held.id != drinking.item {
            drinker.0 = None;
            continue;
        }
        drinking.remaining = drinking.remaining.saturating_sub(1);
        if drinking.remaining > 0 {
            drinker.0 = Some(drinking);
            continue;
        }
        drinker.0 = None;
        if let Some(potion) = potions.get(held.meta) {
            potions.apply(potion, Delivery::Direct, &mut effects, None);
        }
        let drinkable = items.identifier(held.id).and_then(|identifier| potions.drinkable.get(identifier));
        sounds.write(LevelSoundRequest {
            dimension: *dimension,
            name: potions.drink_sound.into(),
            position: transform.position,
            data: NO_SOUND_DATA,
            source: None,
        });
        let leaves = drinkable.and_then(|drinkable| drinkable.leaves.as_deref()).and_then(|identifier| items.get(identifier));
        let creative = *gamemode == Gamemode::Creative;
        let remaining = if creative { held.clone() } else { ItemStack { count: held.count - 1, ..held } };
        let slot = drinking.slot as usize;
        match leaves.map(|id| ItemStack { id, count: 1, ..ItemStack::default() }) {
            Some(container) if remaining.is_empty() => {
                inventory.main_mut().set(slot, container);
            }
            container => {
                inventory.main_mut().set(slot, if remaining.is_empty() { ItemStack::air() } else { remaining });
                if let Some(container) = container
                    && !inventory.main_mut().add(container.clone(), items.max_stack_size(container.id))
                {
                    spawn_item(&mut commands, &mut server_state, ItemEntity::new(container), transform.position + Vec3::new(0.0, 0.3, 0.0), *dimension);
                }
            }
        }
    }
}

type Splashed = (Entity, ActorView, &'static DimensionId, Presence);
type SplashedFilter = (With<Effects>, Without<Dead>, Without<PotionCloud>);

pub fn reach_of_splashes(mut hits: MessageReader<ProjectileHit>, potions: Res<Potions>) -> Reaches {
    let reaches = hits.read().filter_map(|hit| {
        let shattering = potions.shattering.get(&hit.identifier)?;
        Some(Reach {
            by: Some(hit.projectile),
            owner: hit.owner,
            dimension: hit.dimension,
            area: Aabb::new(hit.position, hit.position).grow(shattering.radius + shattering.inflate(hit.age)),
        })
    });
    Reaches::new(Means::Potion, reaches)
}

#[allow(clippy::type_complexity)]
pub fn reach_of_clouds(clouds: Query<(Entity, &PotionCloud, &Transform, &DimensionId), (Without<Despawn>, With<Active>)>) -> Reaches {
    let reaches = clouds.iter().map(|(entity, cloud, transform, dimension)| Reach {
        by: Some(entity),
        owner: cloud.owner,
        dimension: *dimension,
        area: Aabb::new(transform.position, transform.position).grow(cloud.radius),
    });
    Reaches::new(Means::PotionCloud, reaches)
}

#[allow(clippy::too_many_arguments)]
pub fn shatter_potions(
    mut hits: MessageReader<ProjectileHit>,
    potions: Res<Potions>,
    targets: Query<Splashed, SplashedFilter>,
    targeting: Targeting,
    mut requests: MessageWriter<EffectRequest>,
    mut events: MessageWriter<LevelEventRequest>,
    mut sounds: MessageWriter<PlaySoundRequest>,
    mut server_state: ResMut<ServerState>,
    mut commands: Commands,
) {
    for hit in hits.read() {
        let Some(shattering) = potions.shattering.get(&hit.identifier) else { continue };
        let potion = potions.get(hit.item.meta);
        events.write(LevelEventRequest {
            dimension: hit.dimension,
            event_id: shattering.level_event,
            position: hit.position,
            data: potions.colour(potion),
        });
        sounds.write(PlaySoundRequest::new(
            Audience::Nearby {
                dimension: hit.dimension,
                radius: shattering.sound_range,
            },
            shattering.sound.clone(),
            hit.position,
        ));
        if let Some(rules) = &shattering.cloud {
            let actor = ActorId {
                unique_id: server_state.get_unique_id(),
                runtime_id: server_state.get_runtime_id(),
            };
            commands.spawn((
                PotionCloud::new(hit.item.meta, hit.owner, rules.clone()),
                actor,
                Transform {
                    position: hit.position,
                    velocity: Vec3::ZERO,
                    rotation: Vec2::ZERO,
                },
                hit.dimension,
                Viewers::default(),
            ));
            continue;
        }
        let Some(potion) = potion else { continue };
        let direct = match hit.target {
            ProjectileTarget::Actor(entity) => Some(entity),
            _ => None,
        };
        for (entity, target, dimension, presence) in &targets {
            if *dimension != hit.dimension || !presence.is_present() || !targeting.allows(Means::Potion, hit.projectile, entity) {
                continue;
            }
            let Some(area) = target.aabb() else { continue };
            let inflate = Vec3::splat(shattering.inflate(hit.age));
            let (min, max) = (area.min - inflate, area.max + inflate);
            let scale = if direct == Some(entity) {
                Some(1.0)
            } else {
                splash_scale(shattering.radius, hit.position.distance(hit.position.clamp(min, max)))
            };
            if let Some(scale) = scale {
                requests.write_batch(potions.requests(potion, Delivery::Splash { scale }, entity, hit.owner));
            }
        }
    }
}

pub fn tick_potion_clouds(
    mut clouds: Query<(Entity, &mut PotionCloud, &Transform, &DimensionId), (Without<Despawn>, With<Active>)>,
    targets: Query<Splashed, SplashedFilter>,
    targeting: Targeting,
    mut requests: MessageWriter<EffectRequest>,
    potions: Res<Potions>,
    mut resized: MessageWriter<CloudRadiusChanged>,
    mut commands: Commands,
) {
    for (cloud_entity, mut cloud, transform, dimension) in &mut clouds {
        cloud.age += 1;
        cloud.radius = cloud.radius_at(cloud.age);
        if cloud.spent() {
            commands.entity(cloud_entity).insert(Despawn);
            continue;
        }
        if cloud.age.is_multiple_of(cloud.rules.radius_update_interval.max(1)) {
            resized.write(CloudRadiusChanged { cloud: cloud_entity });
        }
        if !cloud.applies_now() {
            continue;
        }
        let Some(potion) = potions.get(cloud.meta) else { continue };
        let delivery = Delivery::Cloud {
            instant_scale: cloud.rules.instant_scale,
            divisor: cloud.rules.duration_divisor,
        };
        let centre = transform.position;
        let mut uses_left = cloud.uses_left();
        for (entity, target, target_dimension, presence) in &targets {
            if uses_left == 0 {
                break;
            }
            if target_dimension.0 != dimension.0 || !presence.is_present() || !targeting.allows(Means::PotionCloud, cloud_entity, entity) {
                continue;
            }
            if target.dimensions().is_none() || target.position().distance(centre) > cloud.radius || !cloud.may_affect(entity) {
                continue;
            }
            requests.write_batch(potions.requests(potion, delivery, entity, cloud.owner).map(|request| request.carried_by(cloud_entity)));
            uses_left -= 1;
        }
    }
}

pub fn use_up_clouds(mut given: MessageReader<EffectGiven>, mut clouds: Query<&mut PotionCloud, Without<Despawn>>, mut resized: MessageWriter<CloudRadiusChanged>, mut commands: Commands) {
    let mut affected = HashSet::new();
    for EffectGiven(request) in given.read() {
        let Some(carrier) = request.carrier else { continue };
        if !affected.insert((carrier, request.entity)) {
            continue;
        }
        let Ok(mut cloud) = clouds.get_mut(carrier) else { continue };
        cloud.used();
        resized.write(CloudRadiusChanged { cloud: carrier });
        if cloud.spent() {
            commands.entity(carrier).insert(Despawn);
        }
    }
}

pub struct PotionPlugin;

impl Plugin for PotionPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<Player, Drinker>();
        app.insert_resource(sync::vanilla_potions())
            .add_message::<CloudRadiusChanged>()
            .add_systems(crate::schedule::Actors, (start_drinking, tick_drinking).chain().in_set(DamageStage::Request))
            .add_systems(
                crate::schedule::Actors,
                (
                    (reach_of_splashes.pipe(ask_targets), shatter_potions, reach_of_clouds.pipe(ask_targets), tick_potion_clouds)
                        .chain()
                        .after(crate::actor::projectile::ProjectileSystems)
                        .before(EffectSystems::Requests),
                    use_up_clouds.after(EffectSystems::Requests),
                )
                    .in_set(crate::schedule::ActorStage::Tick),
            )
            .add_systems(
                crate::schedule::Dimensions,
                sync::send_cloud_spawns.in_set(crate::schedule::ReplicateStage::Spawn).after(crate::actor::SpawnSystems::Actors),
            )
            .add_systems(crate::schedule::Finish, sync::send_cloud_radius.in_set(crate::schedule::FinishStage::Send));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::message::Messages;
    use bevy_ecs::prelude::World;
    use bevy_ecs::system::RunSystemOnce;

    fn cloud_rules() -> CloudRules {
        CloudRules {
            actor: "minecraft:area_effect_cloud".into(),
            radius: 3.0,
            radius_on_use: -0.5,
            minimum_radius: 0.5,
            duration: 600,
            interval: 5,
            reapply: 40,
            instant_scale: 0.5,
            duration_divisor: 4,
            radius_update_interval: 20,
        }
    }

    fn potions() -> Potions {
        Potions {
            potions: HashMap::from([
                (
                    0,
                    PotionDefinition {
                        name: "water".into(),
                        effects: vec![],
                    },
                ),
                (
                    21,
                    PotionDefinition {
                        name: "healing".into(),
                        effects: vec![PotionEffect {
                            effect: "instant_health".into(),
                            amplifier: 0,
                            duration: 0,
                        }],
                    },
                ),
                (
                    14,
                    PotionDefinition {
                        name: "swiftness".into(),
                        effects: vec![PotionEffect {
                            effect: "speed".into(),
                            amplifier: 0,
                            duration: 3600,
                        }],
                    },
                ),
            ]),
            colours: HashMap::from([("speed".into(), 0x7CAFC6)]),
            water_colour: 0x385DC6,
            drink_sound: "",
            minimum_duration: 20,
            ..Potions::default()
        }
    }

    #[test]
    fn a_splash_weakens_with_distance() {
        assert_eq!(splash_scale(4.0, 0.0), Some(1.0));
        assert_eq!(splash_scale(4.0, 2.0), Some(0.5));
        assert_eq!(splash_scale(4.0, 4.0), None);
    }

    #[test]
    fn splashed_effects_last_for_their_share_of_the_duration() {
        let potions = potions();
        let mut effects = Effects::default();
        potions.apply(potions.get(14).unwrap(), Delivery::Splash { scale: 0.5 }, &mut effects, None);
        assert_eq!(effects.get(EffectKind::Speed).map(|effect| effect.remaining), Some(1800));
        let mut faint = Effects::default();
        potions.apply(potions.get(14).unwrap(), Delivery::Splash { scale: 0.001 }, &mut faint, None);
        assert!(faint.get(EffectKind::Speed).is_none());
    }

    #[test]
    fn potions_are_found_by_name_and_coloured_by_their_effects() {
        let potions = potions();
        assert_eq!(potions.meta_of("healing"), Some(21));
        assert_eq!(potions.colour(potions.get(0)), (0xFF00_0000u32 | 0x385DC6) as i32);
        assert_eq!(potions.colour(potions.get(14)), (0xFF00_0000u32 | 0x7CAFC6) as i32);
    }

    #[test]
    fn a_cloud_applies_at_intervals_and_shrinks_with_each_use() {
        let mut cloud = PotionCloud::new(14, None, cloud_rules());
        cloud.age = 4;
        assert!(!cloud.applies_now());
        cloud.age = 5;
        assert!(cloud.applies_now());
        assert_eq!(cloud.radius_at(600), 3.5);
        let entity = Entity::from_raw_u32(1).unwrap();
        assert!(cloud.may_affect(entity));
        cloud.used();
        assert!((cloud.radius - (2.5 + 5.0 * 0.5 / 600.0)).abs() < 1e-6);
        cloud.age = 44;
        assert!(!cloud.may_affect(entity));
        cloud.age = 45;
        assert!(cloud.may_affect(entity));
        let uses = cloud.uses_left();
        assert_eq!(uses, 5);
        for _ in 0..uses - 1 {
            cloud.used();
            assert!(!cloud.spent());
        }
        cloud.used();
        assert!(cloud.spent());
        assert_eq!(cloud.uses_left(), 0);
    }

    #[test]
    fn a_cloud_shrinks_only_for_the_effects_it_gave() {
        let mut world = World::new();
        world.init_resource::<Messages<EffectGiven>>();
        world.init_resource::<Messages<CloudRadiusChanged>>();
        let cloud = world.spawn(PotionCloud::new(14, None, cloud_rules())).id();
        let target = world.spawn_empty().id();
        let given = |kind| EffectGiven(EffectRequest::new(target, kind, EffectDose::Lasting(ActiveEffect::new(0, 100)), None).carried_by(cloud));
        world.write_message(given(EffectKind::Speed));
        world.write_message(given(EffectKind::JumpBoost));
        world.write_message(EffectGiven(EffectRequest::new(target, EffectKind::Speed, EffectDose::Lasting(ActiveEffect::new(0, 100)), None)));
        world.run_system_once(use_up_clouds).unwrap();
        assert_eq!(world.get::<PotionCloud>(cloud).unwrap().radius, 2.5);
    }

    #[test]
    fn a_splash_reaches_further_as_the_potion_flies() {
        let shattering = Shattering {
            radius: 4.0,
            inflate_per_tick: 0.05,
            inflate_after: 2,
            max_inflate: 0.3,
            level_event: 2002,
            sound: "random.glass".into(),
            sound_range: 32.0,
            cloud: None,
        };
        assert_eq!(shattering.inflate(1), 0.0);
        assert!((shattering.inflate(4) - 0.1).abs() < 1e-6);
        assert_eq!(shattering.inflate(100), 0.3);
    }

    fn finished_drink(gamemode: Gamemode, full: bool) -> (World, Entity, i16, i16) {
        use bevy_ecs::message::Messages;
        use bevy_ecs::prelude::Schedule;
        use bevy_ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        let (potion, bottle, stone) = {
            let items = world.resource::<ItemRegistry>();
            (
                items.get("minecraft:potion").unwrap(),
                items.get("minecraft:glass_bottle").unwrap(),
                items.get("minecraft:stone").unwrap(),
            )
        };
        let mut definitions = potions();
        definitions.drink_sound = "bottle.empty";
        definitions.drinkable.insert(
            "minecraft:potion".into(),
            Drinkable {
                ticks: 1,
                leaves: Some("minecraft:glass_bottle".into()),
            },
        );
        world.insert_resource(definitions);
        world.insert_resource(ServerState::new());
        world.init_resource::<Messages<LevelSoundRequest>>();
        let mut inventory = PlayerInventory::new();
        if full {
            for slot in 0..inventory.main().size() {
                inventory.main_mut().set(
                    slot,
                    ItemStack {
                        id: stone,
                        count: 64,
                        ..ItemStack::default()
                    },
                );
            }
        }
        inventory.main_mut().set(
            0,
            ItemStack {
                id: potion,
                count: 1,
                ..ItemStack::default()
            },
        );
        let player = world
            .spawn((
                Player,
                Drinker(Some(Drinking { slot: 0, item: potion, remaining: 1 })),
                inventory,
                Effects::default(),
                gamemode,
                Transform::default(),
                DimensionId(0),
            ))
            .id();
        let mut schedule = Schedule::default();
        schedule.add_systems(tick_drinking);
        schedule.run(&mut world);
        (world, player, potion, bottle)
    }

    fn dropped_bottles(world: &mut World, bottle: i16) -> usize {
        world.query::<&ItemEntity>().iter(world).filter(|item| item.stack().id == bottle).count()
    }

    #[test]
    fn a_finished_drink_plays_the_bottle_sound_and_creative_players_still_get_the_bottle() {
        use bevy_ecs::message::Messages;
        let (mut world, player, potion, bottle) = finished_drink(Gamemode::Creative, false);
        let inventory = world.get::<PlayerInventory>(player).unwrap();
        assert_eq!(inventory.main().get(0).unwrap().id, potion);
        assert!(inventory.main().slots().iter().any(|stack| stack.id == bottle));
        let sounds: Vec<_> = world.resource_mut::<Messages<LevelSoundRequest>>().drain().map(|sound| sound.name.to_string()).collect();
        assert_eq!(sounds, vec!["bottle.empty"]);
    }

    #[test]
    fn drinking_a_potion_swaps_it_for_a_bottle_in_its_slot() {
        let (mut world, player, _, bottle) = finished_drink(Gamemode::Survival, false);
        assert_eq!(world.get::<PlayerInventory>(player).unwrap().main().get(0).unwrap().id, bottle);
        assert_eq!(dropped_bottles(&mut world, bottle), 0);
    }

    #[test]
    fn a_creative_drinker_with_a_full_inventory_drops_the_bottle() {
        let (mut world, player, potion, bottle) = finished_drink(Gamemode::Creative, true);
        assert_eq!(world.get::<PlayerInventory>(player).unwrap().main().get(0).unwrap().id, potion);
        assert_eq!(dropped_bottles(&mut world, bottle), 1);
    }
}
