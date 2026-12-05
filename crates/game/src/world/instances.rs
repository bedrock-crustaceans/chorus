use crate::actor::viewers::Despawn;
use crate::level::DimensionId;
use crate::level::chunk::Chunk;
use crate::level::dimension_type::DimensionType;
use crate::level::generator::dimension::Generator;
use crate::level::generator::stock::void::VoidGenerator;
use crate::level::level::Level;
use crate::level::storage::LevelStorage;
use crate::player::{Player, Teleport};
use crate::registry::block_registry::BlockRegistry;
use crate::world::block_entity::ActiveBlockEntities;
use bevy_ecs::prelude::{Commands, Entity, Has, Query, Res, ResMut, Resource};
use bevy_ecs::system::SystemParam;
use glam::Vec3;
use std::sync::Arc;
use tracing::warn;

pub const FIRST_INSTANCE_ID: DimensionId = DimensionId(1000);

#[derive(Clone, Default)]
pub struct WorldTemplate {
    chunks: Vec<(i32, i32, Arc<Chunk>)>,
}

impl WorldTemplate {
    pub fn from_chunks(chunks: impl IntoIterator<Item = (i32, i32, Chunk)>) -> Self {
        Self {
            chunks: chunks.into_iter().map(|(x, z, chunk)| (x, z, Arc::new(chunk))).collect(),
        }
    }

    pub fn read(storage: &LevelStorage, dimension: DimensionType, chunks: impl IntoIterator<Item = (i32, i32)>) -> Self {
        let chunks = chunks
            .into_iter()
            .filter_map(|(x, z)| match storage.load_chunk(dimension, dimension.definition(), x, z) {
                Ok(chunk) => chunk.map(|chunk| (x, z, Arc::new(chunk))),
                Err(error) => {
                    warn!(x, z, %error, "could not read a chunk for a world template");
                    None
                }
            })
            .collect();
        Self { chunks }
    }

    pub fn len(&self) -> usize {
        self.chunks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }
}

pub struct WorldBuilder<G: Generator> {
    pub dimension_type: DimensionType,
    pub generator: G,
    pub template: Option<WorldTemplate>,
}

impl<G: Generator> WorldBuilder<G> {
    pub fn new(dimension_type: DimensionType, generator: G) -> Self {
        Self {
            dimension_type,
            generator,
            template: None,
        }
    }

    pub fn from_template(mut self, template: &WorldTemplate) -> Self {
        self.template = Some(template.clone());
        self
    }
}

impl WorldBuilder<VoidGenerator> {
    pub fn void(dimension_type: DimensionType, biome: i32, blocks: &BlockRegistry) -> Self {
        Self::new(
            dimension_type,
            VoidGenerator {
                biome,
                air_id: blocks.air().raw(),
                min_sub_chunk_y: dimension_type.min_sub_chunk_y(),
                sub_chunk_count: dimension_type.sub_chunk_count(),
            },
        )
    }
}

#[derive(Resource, Default)]
pub struct WorldInstances {
    next: i32,
    live: Vec<DimensionId>,
}

impl WorldInstances {
    pub fn iter(&self) -> impl Iterator<Item = DimensionId> + '_ {
        self.live.iter().copied()
    }
}

#[derive(SystemParam)]
pub struct Worlds<'w, 's> {
    level: ResMut<'w, Level>,
    blocks: Res<'w, BlockRegistry>,
    instances: ResMut<'w, WorldInstances>,
    block_entities: Option<ResMut<'w, ActiveBlockEntities>>,
    occupants: Query<'w, 's, (Entity, &'static DimensionId, Has<Player>)>,
    commands: Commands<'w, 's>,
}

impl Worlds<'_, '_> {
    pub fn blocks(&self) -> &BlockRegistry {
        &self.blocks
    }

    pub fn create<G: Generator>(&mut self, builder: WorldBuilder<G>) -> DimensionId {
        let id = DimensionId(FIRST_INSTANCE_ID.0 + self.instances.next);
        self.instances.next += 1;
        self.instances.live.push(id);
        let dimension = self.level.insert_world(id, builder.dimension_type, builder.generator);
        if let Some(template) = builder.template {
            for (x, z, chunk) in template.chunks {
                dimension.insert_chunk(x, z, chunk);
            }
        }
        id
    }

    pub fn unload(&mut self, id: DimensionId) -> bool {
        let Some(index) = self.instances.live.iter().position(|live| *live == id) else {
            return false;
        };
        self.instances.live.swap_remove(index);
        let spawn = self.level.spawn.as_vec3() + Vec3::new(0.5, 0.0, 0.5);
        let overworld = DimensionId::from(DimensionType::Overworld);
        for (entity, dimension, player) in &self.occupants {
            if *dimension != id {
                continue;
            }
            if player {
                self.commands.entity(entity).queue(Teleport::to(spawn).in_dimension(overworld));
            } else {
                self.commands.entity(entity).insert(Despawn);
            }
        }
        if let Some(block_entities) = self.block_entities.as_deref_mut() {
            block_entities.remove_dimension(id);
        }
        self.level.remove_dimension(id);
        true
    }

    pub fn iter(&self) -> impl Iterator<Item = DimensionId> + '_ {
        self.instances.iter()
    }

    pub fn exists(&self, id: DimensionId) -> bool {
        self.level.has_dimension(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::components::transform::Transform;
    use crate::player::PendingTeleport;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;
    use chorus_vanilla_data::VanillaBlocks;

    #[test]
    fn a_world_is_created_and_unloading_it_moves_players_out_and_despawns_the_rest() {
        bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
        let mut world = World::new();
        world.insert_resource(BlockRegistry::vanilla());
        world.insert_resource(Level::in_memory("test", 0));
        world.init_resource::<WorldInstances>();
        let id = world
            .run_system_once(|mut worlds: Worlds| {
                let builder = WorldBuilder::void(DimensionType::Overworld, 1, worlds.blocks());
                worlds.create(builder)
            })
            .unwrap();
        assert_eq!(id, FIRST_INSTANCE_ID);
        assert!(world.resource::<Level>().has_dimension(id));
        let player = world.spawn((Player, id, Transform::default(), PendingTeleport::default())).id();
        let mob = world.spawn((id, Transform::default())).id();
        assert!(world.run_system_once(move |mut worlds: Worlds| worlds.unload(id)).unwrap());
        assert_eq!(world.get::<DimensionId>(player).unwrap().0, 0);
        assert!(world.get::<Despawn>(mob).is_some());
        assert!(!world.resource::<Level>().has_dimension(id));
        assert!(!world.run_system_once(move |mut worlds: Worlds| worlds.unload(id)).unwrap());
    }
}
