use crate::actor::ai::{Brain, GoalDef, Goals};
use crate::actor::identifiers::{ClientActor, client_actors_packet};
use crate::actor::locomotion::MobMovement;
use crate::actor::physics::{BlocksBuilding, Collidable, Physics};
use crate::actor::storage::{ActorIdentifier, LoadActor, SaveActor};
use crate::actor::viewers::Viewers;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::level::player_data::{HEALTH_ATTRIBUTE, attribute_to_nbt, read_attribute};
use crate::player::health::Health;
use crate::protocol::BedrockProtocol;
use crate::registry::command_registry::CommandRegistry;
use crate::server::ServerState;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Commands, Component, Entity, EntityCommands, Local, Res, ResMut, Resource, World};
use bevy_ecs::world::CommandQueue;
use glam::{Vec2, Vec3};
use std::collections::HashMap;

pub const SUMMON_ENUM: &str = "EntityType";

use crate::protocol::identifiers::DEFAULT_NAMESPACE;

pub struct SpawnContext {
    pub actor: ActorId,
    pub position: Vec3,
    pub rotation: Vec2,
    pub velocity: Vec3,
    pub dimension: DimensionId,
}

impl SpawnContext {
    pub fn new(server_state: &mut ServerState, position: Vec3, dimension: DimensionId) -> Self {
        Self {
            actor: ActorId {
                unique_id: server_state.get_unique_id(),
                runtime_id: server_state.get_runtime_id(),
            },
            position,
            rotation: Vec2::ZERO,
            velocity: Vec3::ZERO,
            dimension,
        }
    }
}

pub type SpawnActor = fn(&ActorKind, &mut Commands, SpawnContext) -> Entity;

pub trait KindComponent: Sync {
    fn insert_into(&self, entity: &mut EntityCommands);
}

impl<C: Component + Clone> KindComponent for C {
    fn insert_into(&self, entity: &mut EntityCommands) {
        entity.insert(self.clone());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActorFlag {
    Gravity,
    Collision,
    Breathing,
    Walking,
    Ignited,
}

#[derive(Clone, Copy, Debug)]
pub struct KindAttribute {
    pub name: &'static str,
    pub min: f32,
    pub value: f32,
    pub max: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct KindPhysics {
    pub gravity: f32,
    pub drag: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct KindMovement {
    pub speed: f32,
    pub knockback_resistance: f32,
}

#[derive(Clone, Copy)]
pub struct ActorKind {
    pub identifier: &'static str,
    pub width: f32,
    pub height: f32,
    pub physics: Option<KindPhysics>,
    pub movement: Option<KindMovement>,
    pub health: Option<f32>,
    pub components: &'static [&'static dyn KindComponent],
    pub blocks_building: bool,
    pub collidable: bool,
    pub summonable: bool,
    pub attributes: &'static [KindAttribute],
    pub goals: &'static [GoalDef],
    pub flags: &'static [ActorFlag],
    pub families: &'static [&'static str],
    pub spawn: SpawnActor,
    pub save: SaveActor,
    pub load: LoadActor,
}

impl ActorKind {
    pub const fn new(identifier: &'static str, width: f32, height: f32) -> Self {
        Self {
            identifier,
            width,
            height,
            physics: None,
            movement: None,
            health: None,
            components: &[],
            blocks_building: false,
            collidable: false,
            summonable: true,
            attributes: &[],
            goals: &[],
            flags: &[],
            families: &[],
            spawn: spawn_kind,
            save: save_actor,
            load: load_actor,
        }
    }

    pub const fn physics(mut self, gravity: f32, drag: f32) -> Self {
        self.physics = Some(KindPhysics { gravity, drag });
        self
    }

    pub const fn mob(mut self, speed: f32, knockback_resistance: f32) -> Self {
        self.movement = Some(KindMovement { speed, knockback_resistance });
        self
    }

    pub const fn health(mut self, max: f32) -> Self {
        self.health = Some(max);
        self
    }

    pub const fn components(mut self, components: &'static [&'static dyn KindComponent]) -> Self {
        self.components = components;
        self
    }

    pub const fn spawner(mut self, spawn: SpawnActor) -> Self {
        self.spawn = spawn;
        self
    }

    pub fn attribute(&self, name: &str) -> Option<f32> {
        self.attributes.iter().find(|attribute| attribute.name == name).map(|attribute| attribute.value)
    }

    pub const fn blocks_building(mut self) -> Self {
        self.blocks_building = true;
        self
    }

    pub const fn collidable(mut self) -> Self {
        self.collidable = true;
        self
    }

    pub const fn attributes(mut self, attributes: &'static [KindAttribute]) -> Self {
        self.attributes = attributes;
        self
    }

    pub const fn goals(mut self, goals: &'static [GoalDef]) -> Self {
        self.goals = goals;
        self
    }

    pub const fn flags(mut self, flags: &'static [ActorFlag]) -> Self {
        self.flags = flags;
        self
    }

    pub const fn families(mut self, families: &'static [&'static str]) -> Self {
        self.families = families;
        self
    }

    pub fn has_family(&self, family: &str) -> bool {
        self.families.contains(&family)
    }

    pub const fn storage(mut self, save: SaveActor, load: LoadActor) -> Self {
        self.save = save;
        self.load = load;
        self
    }

    pub const fn hidden(mut self) -> Self {
        self.summonable = false;
        self
    }

    pub fn spawn_base<'a>(&self, commands: &'a mut Commands, context: &SpawnContext) -> EntityCommands<'a> {
        let mut entity = commands.spawn((
            context.actor,
            Transform {
                position: context.position,
                rotation: context.rotation,
                velocity: context.velocity,
            },
            context.dimension,
            Viewers::default(),
            ActorIdentifier(self.identifier),
        ));
        if let Some(physics) = self.physics {
            entity.insert(Physics::new(self.width, self.height, physics.gravity, physics.drag));
        }
        if let Some(movement) = self.movement {
            entity.insert(MobMovement::new(self.width, self.height, movement.speed, movement.knockback_resistance));
        }
        if self.blocks_building {
            entity.insert(BlocksBuilding);
        }
        if self.collidable {
            entity.insert(Collidable {
                width: self.width,
                height: self.height,
            });
        }
        if !self.goals.is_empty() {
            entity.insert((Goals(self.goals), Brain::default()));
        }
        if let Some(max) = self.health {
            entity.insert(Health::new(max));
        }
        for component in self.components {
            component.insert_into(&mut entity);
        }
        entity
    }

    pub fn spawn_with(&self, commands: &mut Commands, context: SpawnContext) -> Entity {
        (self.spawn)(self, commands, context)
    }

    pub fn spawn_in_world(&self, world: &mut World, context: SpawnContext) -> Entity {
        let mut queue = CommandQueue::default();
        let entity = self.spawn_with(&mut Commands::new(&mut queue, world), context);
        queue.apply(world);
        entity
    }
}

struct ActorEntry {
    client: ClientActor,
    kind: Option<ActorKind>,
}

#[derive(Resource, Default)]
pub struct ActorRegistry {
    entries: Vec<ActorEntry>,
    index: HashMap<String, usize>,
    simulated: Vec<usize>,
}

impl ActorRegistry {
    fn push(&mut self, client: ClientActor) {
        self.index.insert(client.identifier.clone(), self.entries.len());
        self.entries.push(ActorEntry { client, kind: None });
    }

    pub fn register(&mut self, kind: ActorKind) -> Option<ActorKind> {
        let position = match self.index.get(kind.identifier) {
            Some(&position) => position,
            None => {
                self.push(ClientActor::new(kind.identifier).summonable(kind.summonable));
                self.entries.len() - 1
            }
        };
        let previous = self.entries[position].kind.replace(kind);
        if previous.is_none() {
            self.simulated.push(position);
        }
        previous
    }

    pub fn register_all(&mut self, kinds: impl IntoIterator<Item = ActorKind>) {
        for kind in kinds {
            self.register(kind);
        }
    }

    pub fn register_client(&mut self, actor: ClientActor) -> Option<ClientActor> {
        match self.index.get(&actor.identifier) {
            Some(&position) => Some(std::mem::replace(&mut self.entries[position].client, actor)),
            None => {
                self.push(actor);
                None
            }
        }
    }

    pub fn register_all_clients(&mut self, actors: impl IntoIterator<Item = ClientActor>) {
        for actor in actors {
            self.register_client(actor);
        }
    }

    pub fn get(&self, identifier: &str) -> Option<&ActorKind> {
        self.index.get(identifier).and_then(|&position| self.entries[position].kind.as_ref())
    }

    pub fn client(&self, identifier: &str) -> Option<&ClientActor> {
        self.index.get(identifier).map(|&position| &self.entries[position].client)
    }

    pub fn resolve(&self, name: &str) -> Option<&ActorKind> {
        self.get(name)
            .or_else(|| self.get(&format!("{DEFAULT_NAMESPACE}{}", name.to_ascii_lowercase())))
            .or_else(|| self.get(&name.to_ascii_lowercase()))
    }

    pub fn iter(&self) -> impl Iterator<Item = &ActorKind> {
        self.simulated.iter().filter_map(|&position| self.entries[position].kind.as_ref())
    }

    pub fn clients(&self) -> impl Iterator<Item = &ClientActor> {
        self.entries.iter().map(|entry| &entry.client)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn to_packet(&self) -> BedrockProtocol {
        client_actors_packet(self.clients())
    }

    pub fn summonable_names(&self) -> Vec<String> {
        self.iter()
            .filter(|kind| kind.summonable)
            .flat_map(|kind| {
                let short = kind.identifier.strip_prefix(DEFAULT_NAMESPACE).map(str::to_owned);
                short.into_iter().chain(std::iter::once(kind.identifier.to_owned()))
            })
            .collect()
    }

    pub fn spawn(&self, identifier: &str, commands: &mut Commands, context: SpawnContext) -> Option<Entity> {
        Some(self.get(identifier)?.spawn_with(commands, context))
    }
}

fn spawn_kind(kind: &ActorKind, commands: &mut Commands, context: SpawnContext) -> Entity {
    kind.spawn_base(commands, &context).id()
}

pub fn sync_summon_enum(kinds: Res<ActorRegistry>, registry: Option<ResMut<CommandRegistry>>, mut synced: Local<bool>) {
    if *synced && !kinds.is_changed() {
        return;
    }
    let Some(mut registry) = registry else { return };
    registry.set_soft_enum(SUMMON_ENUM, kinds.summonable_names());
    *synced = true;
}

fn floats(values: &[f32]) -> nbtx::Value {
    nbtx::Value::List(nbtx::ValueList::Float(values.to_vec()))
}

fn read_floats<const N: usize>(tag: &nbtx::Compound, key: &str) -> Option<[f32; N]> {
    match tag.get(key.as_bytes()) {
        Some(nbtx::Value::List(nbtx::ValueList::Float(values))) if values.len() >= N && values[..N].iter().all(|value| value.is_finite()) => Some(std::array::from_fn(|index| values[index])),
        _ => None,
    }
}

pub fn base_tag(identifier: &str, actor: &ActorId, transform: &Transform, on_ground: bool, position_offset: f32) -> nbtx::Compound {
    let (position, velocity, rotation) = (transform.position, transform.velocity, transform.rotation);
    let mut tag = nbtx::Compound::new();
    tag.insert("identifier".into(), nbtx::Value::String(identifier.into()));
    tag.insert("UniqueID".into(), nbtx::Value::Long(actor.unique_id));
    tag.insert("Pos".into(), floats(&[position.x, position.y + position_offset, position.z]));
    tag.insert("Motion".into(), floats(&[velocity.x, velocity.y, velocity.z]));
    tag.insert("Rotation".into(), floats(&[rotation.y, rotation.x]));
    tag.insert("OnGround".into(), nbtx::Value::Byte(on_ground as i8));
    tag
}

pub fn read_spawn_context(world: &mut World, tag: &nbtx::Compound, dimension: DimensionId, position_offset: f32) -> Option<SpawnContext> {
    let [x, y, z] = read_floats::<3>(tag, "Pos")?;
    let [motion_x, motion_y, motion_z] = read_floats::<3>(tag, "Motion").unwrap_or_default();
    let [yaw, pitch] = read_floats::<2>(tag, "Rotation").unwrap_or_default();
    let mut server_state = world.resource_mut::<ServerState>();
    let unique_id = match tag.get("UniqueID".as_bytes()) {
        Some(nbtx::Value::Long(unique_id)) => *unique_id,
        _ => server_state.get_unique_id(),
    };
    Some(SpawnContext {
        actor: ActorId {
            unique_id,
            runtime_id: server_state.get_runtime_id(),
        },
        position: Vec3::new(x, y - position_offset, z),
        rotation: Vec2::new(pitch, yaw),
        velocity: Vec3::new(motion_x, motion_y, motion_z),
        dimension,
    })
}

pub fn save_actor(world: &World, entity: Entity) -> Option<nbtx::Value> {
    let entity = world.get_entity(entity).ok()?;
    let (identifier, actor, transform) = (entity.get::<ActorIdentifier>()?, entity.get::<ActorId>()?, entity.get::<Transform>()?);
    let on_ground = entity.get::<Physics>().is_some_and(|physics| physics.on_ground);
    let mut tag = base_tag(identifier.0, actor, transform, on_ground, 0.0);
    if let Some(health) = entity.get::<Health>() {
        let attributes = vec![attribute_to_nbt(HEALTH_ATTRIBUTE, health.current(), health.max())];
        tag.insert("Attributes".into(), nbtx::Value::List(nbtx::ValueList::Compound(attributes)));
    }
    Some(nbtx::Value::Compound(tag))
}

pub fn load_actor(world: &mut World, nbt: &nbtx::Value, dimension: DimensionId) -> Option<Entity> {
    let nbtx::Value::Compound(tag) = nbt else { return None };
    let Some(nbtx::Value::String(identifier)) = tag.get("identifier".as_bytes()) else { return None };
    let kind = *world.resource::<ActorRegistry>().get(&identifier.to_string())?;
    let context = read_spawn_context(world, tag, dimension, 0.0)?;
    let entity = kind.spawn_in_world(world, context);
    if let Some(current) = read_attribute(tag, HEALTH_ATTRIBUTE)
        && let Some(mut health) = world.get_mut::<Health>(entity)
    {
        health.set_current(current);
    }
    Some(entity)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registering_looks_up_by_identifier_and_replaces_duplicates() {
        let mut kinds = ActorRegistry::default();
        assert!(kinds.is_empty());
        assert!(kinds.register(ActorKind::new("test:thing", 1.0, 2.0)).is_none());
        assert_eq!(kinds.get("test:thing").map(|kind| kind.height), Some(2.0));
        assert!(kinds.get("test:other").is_none());

        let previous = kinds.register(ActorKind::new("test:thing", 3.0, 4.0)).expect("duplicate returns the old definition");
        assert_eq!(previous.width, 1.0);
        assert_eq!(kinds.len(), 1);
        assert_eq!(kinds.get("test:thing").map(|kind| kind.width), Some(3.0));
    }

    #[derive(Component, Clone, PartialEq, Debug)]
    struct Loot(u8);

    #[test]
    fn a_kind_spawns_its_health_movement_and_components_from_data() {
        const SLIME: ActorKind = ActorKind::new("test:slime", 1.0, 1.0).mob(0.3, 0.5).health(4.0).components(&[&Loot(2)]);
        let mut world = World::new();
        let context = SpawnContext {
            actor: ActorId { unique_id: 1, runtime_id: 1 },
            position: Vec3::ZERO,
            rotation: Vec2::ZERO,
            velocity: Vec3::ZERO,
            dimension: DimensionId(0),
        };
        let slime = SLIME.spawn_in_world(&mut world, context);
        let slime = world.entity(slime);

        assert_eq!(slime.get::<Health>().map(Health::max), Some(4.0));
        assert_eq!(slime.get::<Loot>(), Some(&Loot(2)));
        assert_eq!(slime.get::<MobMovement>().map(|movement| movement.knockback_resistance), Some(0.5));
        assert_eq!(slime.get::<ActorIdentifier>().map(|identifier| identifier.0), Some("test:slime"));
    }

    #[test]
    fn kinds_carry_their_families() {
        let spider = ActorKind::new("test:spider", 1.0, 1.0).families(&["arthropod", "monster"]);
        assert!(spider.has_family("arthropod") && spider.has_family("monster"));
        assert!(!ActorKind::new("test:pig", 1.0, 1.0).has_family("arthropod"));
    }

    #[test]
    fn non_finite_floats_are_not_read() {
        let mut tag = nbtx::Compound::new();
        tag.insert("Pos".into(), floats(&[1.0, f32::NAN, 3.0]));
        tag.insert("Motion".into(), floats(&[0.0, f32::INFINITY, 0.0]));
        tag.insert("Rotation".into(), floats(&[90.0, 10.0]));
        assert_eq!(read_floats::<3>(&tag, "Pos"), None);
        assert_eq!(read_floats::<3>(&tag, "Motion"), None);
        assert_eq!(read_floats::<2>(&tag, "Rotation"), Some([90.0, 10.0]));
    }
}
