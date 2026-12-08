use crate::actor::viewers::Despawn;
use crate::level::DimensionId;
use crate::level::chunk::Chunk;
use crate::level::dimension_definition::DimensionDefinition;
use crate::level::dimension_type::DimensionType;
use crate::level::generator::dimension::{Dimension, Generator};
use crate::level::generator::stock::void::VoidGenerator;
use crate::level::level::Level;
use crate::level::storage::{LevelStorage, StorageResult};
use crate::player::{Player, Teleport};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::save::SaveHold;
use crate::world::block_entity::{ActiveBlockEntities, persist_leaving};
use crate::world::dimensions::RegisteredDimension;
use bevy_ecs::prelude::{Commands, Entity, Has, Query, Res, ResMut, Resource};
use bevy_ecs::system::SystemParam;
use glam::Vec3;
use std::path::{Path, PathBuf};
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
    pub folder: Option<PathBuf>,
    pub registered: Vec<RegisteredDimension>,
}

impl<G: Generator> WorldBuilder<G> {
    pub fn new(dimension_type: DimensionType, generator: G) -> Self {
        Self {
            dimension_type,
            generator,
            template: None,
            folder: None,
            registered: Vec::new(),
        }
    }

    pub fn from_template(mut self, template: &WorldTemplate) -> Self {
        self.template = Some(template.clone());
        self
    }

    pub fn in_dimensions(mut self, registered: impl IntoIterator<Item = RegisteredDimension>) -> Self {
        self.registered = registered.into_iter().collect();
        assert!(
            self.registered.windows(2).all(|pair| pair[0].definition() == pair[1].definition()),
            "the dimensions of one world must share a definition"
        );
        self
    }

    pub fn stored_in(mut self, folder: impl Into<PathBuf>) -> Self {
        self.folder = Some(folder.into());
        self
    }
}

impl WorldBuilder<VoidGenerator> {
    pub fn void(dimension_type: DimensionType, biome: i32, blocks: &BlockRegistry) -> Self {
        Self::void_shaped(dimension_type, dimension_type.definition(), biome, blocks)
    }

    pub fn void_in(dimension_type: DimensionType, registered: impl IntoIterator<Item = RegisteredDimension>, biome: i32, blocks: &BlockRegistry) -> Self {
        let registered: Vec<RegisteredDimension> = registered.into_iter().collect();
        let definition = registered.first().map_or(dimension_type.definition(), |first| first.definition());
        Self::void_shaped(dimension_type, definition, biome, blocks).in_dimensions(registered)
    }

    fn void_shaped(dimension_type: DimensionType, definition: DimensionDefinition, biome: i32, blocks: &BlockRegistry) -> Self {
        Self::new(
            dimension_type,
            VoidGenerator {
                biome,
                air_id: blocks.air().raw(),
                min_sub_chunk_y: definition.min_sub_chunk_y(),
                sub_chunk_count: definition.sub_chunk_count(),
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
    items: Option<Res<'w, ItemRegistry>>,
    recipes: Option<Res<'w, RecipeRegistry>>,
    hold: Option<ResMut<'w, SaveHold>>,
    occupants: Query<'w, 's, (Entity, &'static DimensionId, Has<Player>)>,
    commands: Commands<'w, 's>,
}

impl Worlds<'_, '_> {
    pub fn blocks(&self) -> &BlockRegistry {
        &self.blocks
    }

    pub fn create<G: Generator>(&mut self, builder: WorldBuilder<G>) -> StorageResult<DimensionId> {
        let storage = builder.folder.as_deref().map(|folder| self.open_storage(folder)).transpose()?;
        let id = DimensionId(FIRST_INSTANCE_ID.0 + self.instances.next);
        self.instances.next += 1;
        self.instances.live.push(id);
        let dimension = match builder.registered.first() {
            Some(first) => {
                Dimension::with_definition(builder.dimension_type, first.definition(), builder.generator).with_network_ids(builder.registered.iter().map(|registered| registered.network_id()))
            }
            None => Dimension::new(builder.dimension_type, builder.generator),
        };
        let dimension = self.level.insert_world_in(id, dimension, storage);
        if let Some(template) = builder.template {
            for (x, z, chunk) in template.chunks {
                dimension.insert_chunk(x, z, chunk);
            }
        }
        Ok(id)
    }

    fn open_storage(&mut self, folder: &Path) -> StorageResult<Arc<LevelStorage>> {
        if let Some(storage) = self.hold.as_deref().and_then(|hold| hold.storage_at(folder)) {
            return Ok(storage);
        }
        let storage = self.level.open_world_storage(folder, &self.blocks)?;
        if let Some(hold) = self.hold.as_deref_mut() {
            hold.include(&storage);
        }
        Ok(storage)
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
            if let (Some(items), Some(recipes)) = (self.items.as_deref(), self.recipes.as_deref())
                && self.level.dimension(id).is_some_and(|dimension| dimension.is_persistent())
            {
                persist_leaving(block_entities, &mut self.level, &self.blocks, items, recipes, id, |_, _| true);
            }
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
    use crate::math::BlockPos;
    use crate::player::PendingTeleport;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;
    use chorus_vanilla_data::VanillaBlocks;
    use std::path::Path;

    struct TempFolder(PathBuf);

    impl TempFolder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("chorus_stored_world_{name}_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            Self(path)
        }
    }

    impl Drop for TempFolder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn level_world() -> World {
        bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
        let mut world = World::new();
        world.insert_resource(BlockRegistry::vanilla());
        world.insert_resource(Level::in_memory("test", 0));
        world.init_resource::<WorldInstances>();
        world
    }

    fn create_stored(world: &mut World, folder: &Path) -> DimensionId {
        let folder = folder.to_path_buf();
        world
            .run_system_once(move |mut worlds: Worlds| {
                let builder = WorldBuilder::void(DimensionType::Overworld, 1, worlds.blocks()).stored_in(folder.clone());
                worlds.create(builder)
            })
            .unwrap()
            .expect("the world folder opens")
    }

    #[test]
    fn a_world_in_registered_dimensions_reports_their_network_ids_and_definition() {
        let mut world = level_world();
        let registered = {
            let mut registry = crate::world::dimensions::DimensionRegistry::default();
            let tall = DimensionDefinition::new(-64, 512);
            [registry.register("plugin:tall_a", tall).unwrap(), registry.register("plugin:tall_b", tall).unwrap()]
        };
        let id = world
            .run_system_once(move |mut worlds: Worlds| {
                let builder = WorldBuilder::void_in(DimensionType::Overworld, registered, 1, worlds.blocks());
                worlds.create(builder)
            })
            .unwrap()
            .unwrap();
        let level = world.resource::<Level>();
        assert_eq!(level.network_ids(id), Some([1000, 1001].as_slice()));
        let dimension = level.dimension(id).unwrap();
        assert_eq!(dimension.definition().height, 512);
        assert_eq!(dimension.dimension_type, DimensionType::Overworld);
    }

    #[test]
    fn a_new_world_folder_is_created_as_a_world_and_opens_again() {
        let folder = TempFolder::new("new");
        let mut world = level_world();
        let id = create_stored(&mut world, &folder.0);
        assert!(world.resource::<Level>().dimension(id).unwrap().is_persistent());
        assert!(folder.0.join("db").is_dir());
        let data = world.resource::<Level>().dimension(id).unwrap().storage().unwrap().read_level_data().unwrap().expect("a level.dat");
        assert_eq!(data.name, folder.0.file_name().unwrap().to_string_lossy());
        assert!(world.run_system_once(move |mut worlds: Worlds| worlds.unload(id)).unwrap());
        let reopened = create_stored(&mut world, &folder.0);
        assert_ne!(reopened, id);
        assert!(world.resource::<Level>().dimension(reopened).unwrap().is_persistent());
    }

    #[test]
    fn chunks_edited_in_a_stored_world_survive_unloading_and_reopening() {
        let folder = TempFolder::new("edits");
        let mut world = level_world();
        let blocks = world.resource::<BlockRegistry>();
        let (air, stone) = (blocks.air(), blocks.get_block_id("minecraft:stone").unwrap());
        let id = create_stored(&mut world, &folder.0);
        let position = BlockPos::new(3, 70, -5);
        {
            let mut level = world.resource_mut::<Level>();
            let dimension = level.dimension_mut(id).unwrap();
            let chunk = Chunk::new(0, -1, DimensionType::Overworld.min_sub_chunk_y(), DimensionType::Overworld.sub_chunk_count(), air.raw(), 1);
            dimension.insert_chunk(0, -1, Arc::new(chunk));
            assert!(dimension.set_block(position, 0, stone));
            assert_eq!(dimension.unsaved_count(), 1);
        }
        assert!(world.run_system_once(move |mut worlds: Worlds| worlds.unload(id)).unwrap());
        let reopened = create_stored(&mut world, &folder.0);
        let level = world.resource::<Level>();
        let storage = level.dimension(reopened).unwrap().storage().unwrap();
        let chunk = storage
            .load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 0, -1)
            .unwrap()
            .expect("the edited chunk was saved");
        assert_eq!(chunk.get_block(3, 70, 11, 0), Some(stone.raw()));
    }

    #[test]
    fn a_stored_world_unloaded_during_a_hold_keeps_its_writes_until_resume() {
        let folder = TempFolder::new("held");
        let mut world = level_world();
        world.init_resource::<SaveHold>();
        let blocks = world.resource::<BlockRegistry>();
        let (air, stone) = (blocks.air(), blocks.get_block_id("minecraft:stone").unwrap());
        let id = create_stored(&mut world, &folder.0);
        let storage = world.resource::<Level>().dimension(id).unwrap().storage().cloned().unwrap();
        assert!(crate::save::hold_saves(&mut world));
        let started = std::time::Instant::now();
        while !matches!(world.resource::<SaveHold>().query(), crate::save::SaveQuery::Ready(_)) {
            assert!(started.elapsed() < std::time::Duration::from_secs(10));
            std::thread::yield_now();
        }
        let files = storage.files().unwrap();
        {
            let mut level = world.resource_mut::<Level>();
            let chunk = Chunk::new(2, 2, DimensionType::Overworld.min_sub_chunk_y(), DimensionType::Overworld.sub_chunk_count(), air.raw(), 1);
            level.dimension_mut(id).unwrap().insert_chunk(2, 2, Arc::new(chunk));
            level.dimension_mut(id).unwrap().set_block(BlockPos::new(33, 70, 33), 0, stone);
        }
        assert!(world.run_system_once(move |mut worlds: Worlds| worlds.unload(id)).unwrap());
        assert!(storage.pending_writes() > 0);
        assert_eq!(storage.files().unwrap(), files);

        let reopened = create_stored(&mut world, &folder.0);
        assert!(Arc::ptr_eq(world.resource::<Level>().dimension(reopened).unwrap().storage().unwrap(), &storage));
        assert!(crate::save::resume_saves(&mut world));
        let started = std::time::Instant::now();
        while storage.pending_writes() > 0 {
            assert!(started.elapsed() < std::time::Duration::from_secs(10));
            std::thread::yield_now();
        }
        assert!(storage.load_chunk(DimensionType::Overworld, DimensionType::Overworld.definition(), 2, 2).unwrap().is_some());
    }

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
            .unwrap()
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
