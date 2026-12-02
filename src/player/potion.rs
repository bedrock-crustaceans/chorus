use crate::Tick;
use crate::actor::physics::Physics;
use crate::actor::projectile::{ProjectileHitMessage, ProjectileTarget, body_box, tick_projectiles};
use crate::actor::viewers::{ActorSet, Despawn, Viewers, update_viewers};
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::item::item_stack::ItemStack;
use crate::level::{DimensionId, LevelEventMessage, LevelSoundMessage};
use crate::player::effect::{ActiveEffect, EffectKind, Effects};
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageSet, Dead};
use crate::player::item_use::{ItemUseKind, ItemUseMessage};
use crate::player::{PLAYER_EYE_HEIGHT, PLAYER_HEIGHT, PLAYER_WIDTH, Player};
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use crate::server_auth::inventory::{InventoryChangedMessage, PlayerInventory};
use crate::world::presentation::{Audience, PlaySoundMessage};
use bevy_app::{App, Plugin};
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, Query, Res, ResMut, Resource, With, Without};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::{Vec2, Vec3};
use serde::Deserialize;
use std::collections::HashMap;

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

    pub fn apply(&self, potion: &PotionDefinition, delivery: Delivery, effects: &mut Effects, owner: Option<Entity>) {
        for effect in &potion.effects {
            let Some(kind) = EffectKind::from_name(&effect.effect) else { continue };
            if kind.is_instant() {
                effects.apply_instant(kind, effect.amplifier, delivery.instant_scale(), owner);
                continue;
            }
            let duration = delivery.duration(effect.duration);
            if duration > self.minimum_duration {
                effects.apply(kind, ActiveEffect::new(effect.amplifier, duration));
            }
        }
    }
}

pub fn splash_scale(radius: f32, distance: f32) -> Option<f32> {
    (distance < radius).then(|| 1.0 - distance / radius)
}

impl Shattering {
    pub fn inflate(&self, age: u32) -> f32 {
        (age.saturating_sub(self.inflate_after) as f32 * self.inflate_per_tick).min(self.max_inflate)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drinking {
    pub slot: u8,
    pub item: i16,
    pub remaining: u32,
}

#[derive(Component, Default, Clone, Copy, Debug)]
pub struct Drinker(pub Option<Drinking>);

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
pub struct CloudRadiusChangedMessage {
    pub cloud: Entity,
}

type DrinkerQuery = (&'static mut Drinker, &'static PlayerInventory, &'static Gamemode, Has<Dead>);

pub fn start_drinking(mut uses: MessageReader<ItemUseMessage>, potions: Res<Potions>, items: Res<ItemRegistry>, mut players: Query<DrinkerQuery>) {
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
    Entity,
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
    mut changed: MessageWriter<InventoryChangedMessage>,
    mut sounds: MessageWriter<LevelSoundMessage>,
) {
    for (entity, mut drinker, mut inventory, mut effects, gamemode, transform, dimension, dead) in &mut players {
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
        sounds.write(LevelSoundMessage {
            dimension_id: dimension.0,
            name: potions.drink_sound,
            position: transform.position,
            data: NO_SOUND_DATA,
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
                if let Some(container) = container {
                    let max = items.max_stack_size(container.id);
                    inventory.main_mut().add(container, max);
                }
            }
        }
        changed.write(InventoryChangedMessage { entity });
    }
}

type Splashed = (
    Entity,
    &'static Transform,
    &'static DimensionId,
    Option<&'static Physics>,
    Has<Player>,
    Option<&'static Gamemode>,
    &'static mut Effects,
);
type SplashedFilter = (Without<Dead>, Without<PotionCloud>);

fn body_of(transform: &Transform, physics: Option<&Physics>, is_player: bool) -> Option<(Vec3, f32, f32)> {
    match (is_player, physics) {
        (true, _) => Some((transform.position - Vec3::Y * PLAYER_EYE_HEIGHT, PLAYER_WIDTH, PLAYER_HEIGHT)),
        (false, Some(physics)) => Some((transform.position, physics.width, physics.height)),
        (false, None) => None,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn shatter_potions(
    mut hits: MessageReader<ProjectileHitMessage>,
    potions: Res<Potions>,
    mut targets: Query<Splashed, SplashedFilter>,
    mut events: MessageWriter<LevelEventMessage>,
    mut sounds: MessageWriter<PlaySoundMessage>,
    mut server_state: ResMut<ServerState>,
    mut commands: Commands,
) {
    for hit in hits.read() {
        let Some(shattering) = potions.shattering.get(&hit.identifier) else { continue };
        let potion = potions.get(hit.item.meta);
        events.write(LevelEventMessage {
            dimension_id: hit.dimension,
            event_id: shattering.level_event,
            position: hit.position,
            data: potions.colour(potion),
        });
        sounds.write(PlaySoundMessage::new(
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
                DimensionId(hit.dimension),
                Viewers::default(),
            ));
            continue;
        }
        let Some(potion) = potion else { continue };
        let direct = match hit.target {
            ProjectileTarget::Actor(entity) => Some(entity),
            _ => None,
        };
        for (entity, transform, dimension, physics, is_player, gamemode, mut effects) in &mut targets {
            if dimension.0 != hit.dimension || gamemode.is_some_and(|mode| !mode.visible()) {
                continue;
            }
            let Some((feet, width, height)) = body_of(transform, physics, is_player) else { continue };
            let (min, max) = body_box(feet, width, height);
            let inflate = Vec3::splat(shattering.inflate(hit.age));
            let (min, max) = (min - inflate, max + inflate);
            let scale = if direct == Some(entity) {
                Some(1.0)
            } else {
                splash_scale(shattering.radius, hit.position.distance(hit.position.clamp(min, max)))
            };
            if let Some(scale) = scale {
                potions.apply(potion, Delivery::Splash { scale }, &mut effects, hit.owner);
            }
        }
    }
}

pub fn tick_potion_clouds(
    mut clouds: Query<(Entity, &mut PotionCloud, &Transform, &DimensionId), Without<Despawn>>,
    mut targets: Query<Splashed, SplashedFilter>,
    potions: Res<Potions>,
    mut resized: MessageWriter<CloudRadiusChangedMessage>,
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
            resized.write(CloudRadiusChangedMessage { cloud: cloud_entity });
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
        for (entity, target, target_dimension, physics, is_player, gamemode, mut effects) in &mut targets {
            if target_dimension.0 != dimension.0 || gamemode.is_some_and(|mode| !mode.visible()) {
                continue;
            }
            if body_of(target, physics, is_player).is_none() || target.position.distance(centre) > cloud.radius || !cloud.may_affect(entity) {
                continue;
            }
            potions.apply(potion, delivery, &mut effects, cloud.owner);
            cloud.used();
            resized.write(CloudRadiusChangedMessage { cloud: cloud_entity });
            if cloud.spent() {
                commands.entity(cloud_entity).insert(Despawn);
                break;
            }
        }
    }
}

pub struct PotionPlugin;

impl Plugin for PotionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Potions>()
            .add_message::<ItemUseMessage>()
            .add_message::<CloudRadiusChangedMessage>()
            .add_message::<InventoryChangedMessage>()
            .add_systems(Tick, (start_drinking, tick_drinking).chain().in_set(DamageSet::Request))
            .add_systems(
                Tick,
                (shatter_potions.after(tick_projectiles), tick_potion_clouds).chain().in_set(ActorSet::Simulate).before(update_viewers),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let rules = CloudRules {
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
        };
        let mut cloud = PotionCloud::new(14, None, rules);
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
        for _ in 0..5 {
            cloud.used();
        }
        assert!(cloud.spent());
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

    #[test]
    fn a_finished_drink_plays_the_bottle_sound_and_creative_players_still_get_the_bottle() {
        use bevy_ecs::message::Messages;
        use bevy_ecs::prelude::{Schedule, World};
        use bevy_ecs::system::RunSystemOnce;
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        let (potion, bottle) = {
            let items = world.resource::<ItemRegistry>();
            (items.get("minecraft:potion").unwrap(), items.get("minecraft:glass_bottle").unwrap())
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
        world.init_resource::<Messages<InventoryChangedMessage>>();
        world.init_resource::<Messages<LevelSoundMessage>>();
        let mut inventory = PlayerInventory::new();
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
                Gamemode::Creative,
                Transform::default(),
                DimensionId(0),
            ))
            .id();
        let mut schedule = Schedule::default();
        schedule.add_systems(tick_drinking);
        schedule.run(&mut world);
        let inventory = world.get::<PlayerInventory>(player).unwrap();
        assert_eq!(inventory.main().get(0).unwrap().id, potion);
        assert!(inventory.main().slots().iter().any(|stack| stack.id == bottle));
        let sounds: Vec<_> = world.resource_mut::<Messages<LevelSoundMessage>>().drain().map(|sound| sound.name).collect();
        assert_eq!(sounds, vec!["bottle.empty"]);
    }
}
