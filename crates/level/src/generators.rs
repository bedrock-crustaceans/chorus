use crate::Level;
use crate::dimension_type::DimensionType;
use crate::generator::dimension::{Dimension, Generator};
use crate::generator::stock::void::VoidGenerator;
use bevy_app::App;
use bevy_ecs::prelude::Resource;
use chorus_block::block_registry::BlockRegistry;
use chorus_core::schedule::Budget;
use glam::IVec3;
use std::collections::HashMap;
use std::fmt::Display;

pub struct GeneratorContext<'a> {
    pub dimension_type: DimensionType,
    pub seed: i64,
    pub blocks: &'a BlockRegistry,
    pub level: &'a mut Level,
}

type GeneratorFactory = Box<dyn Fn(&mut GeneratorContext) -> Result<Dimension, String> + Send + Sync>;
type SpawnFinderFactory = Box<dyn Fn(&GeneratorContext) -> Box<dyn SpawnFinder> + Send + Sync>;

#[derive(Resource)]
pub struct DimensionGenerators {
    generators: HashMap<DimensionType, GeneratorFactory>,
    default: GeneratorFactory,
    spawn_finders: HashMap<DimensionType, SpawnFinderFactory>,
}

impl Default for DimensionGenerators {
    fn default() -> Self {
        Self {
            generators: HashMap::new(),
            default: factory(|context: &mut GeneratorContext| Ok::<_, String>(void(context))),
            spawn_finders: HashMap::new(),
        }
    }
}

fn void(context: &GeneratorContext) -> VoidGenerator {
    VoidGenerator {
        biome: 0,
        air_id: context.blocks.air().raw(),
        min_sub_chunk_y: context.dimension_type.min_sub_chunk_y(),
        sub_chunk_count: context.dimension_type.sub_chunk_count(),
    }
}

fn factory<G: Generator, E: Display>(build: impl Fn(&mut GeneratorContext) -> Result<G, E> + Send + Sync + 'static) -> GeneratorFactory {
    Box::new(move |context| build(context).map(|generator| Dimension::new(context.dimension_type, generator)).map_err(|err| err.to_string()))
}

impl DimensionGenerators {
    pub fn build(&self, context: &mut GeneratorContext) -> Result<Dimension, String> {
        self.generators.get(&context.dimension_type).unwrap_or(&self.default)(context)
    }

    pub fn has_generator(&self, dimension_type: DimensionType) -> bool {
        self.generators.contains_key(&dimension_type)
    }

    pub fn spawn_finder(&self, context: &GeneratorContext) -> Option<Box<dyn SpawnFinder>> {
        self.spawn_finders.get(&context.dimension_type).map(|finder| finder(context))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpawnStep {
    Searching,
    Found(IVec3),
    NotFound,
}

pub trait SpawnFinder: Send + Sync + 'static {
    fn step(&mut self, dimension: &mut Dimension, budget: Budget) -> SpawnStep;
}

impl<F: FnMut(&mut Dimension, Budget) -> SpawnStep + Send + Sync + 'static> SpawnFinder for F {
    fn step(&mut self, dimension: &mut Dimension, budget: Budget) -> SpawnStep {
        self(dimension, budget)
    }
}

pub struct LocateSpawn {
    target: &'static str,
    job: Option<u64>,
}

impl LocateSpawn {
    pub fn new(target: &'static str) -> Self {
        Self { target, job: None }
    }
}

impl SpawnFinder for LocateSpawn {
    fn step(&mut self, dimension: &mut Dimension, _budget: Budget) -> SpawnStep {
        let job = match self.job {
            Some(job) => job,
            None => match dimension.start_locate(self.target, (0, 0), 0) {
                Some(job) => *self.job.insert(job),
                None => return SpawnStep::NotFound,
            },
        };
        dimension.tick();
        match dimension.take_located().into_iter().find(|(id, _)| *id == job) {
            None => SpawnStep::Searching,
            Some((_, Some(located))) => located.y.map_or(SpawnStep::NotFound, |y| SpawnStep::Found(IVec3::new(located.x, y, located.z))),
            Some((_, None)) => SpawnStep::NotFound,
        }
    }
}

#[derive(Resource, Clone, Copy)]
pub struct SeedParser(pub fn(&str) -> i64);

impl Default for SeedParser {
    fn default() -> Self {
        Self(chorus_core::config::LevelSeed::parse_text)
    }
}

pub trait AppGeneratorExt {
    fn set_generator<G: Generator>(&mut self, dimension_type: DimensionType, build: impl Fn(&mut GeneratorContext) -> G + Send + Sync + 'static) -> &mut Self;
    fn try_set_generator<G: Generator, E: Display>(&mut self, dimension_type: DimensionType, build: impl Fn(&mut GeneratorContext) -> Result<G, E> + Send + Sync + 'static) -> &mut Self;
    fn set_default_generator<G: Generator>(&mut self, build: impl Fn(&mut GeneratorContext) -> G + Send + Sync + 'static) -> &mut Self;
    fn set_spawn_finder<S: SpawnFinder>(&mut self, dimension_type: DimensionType, finder: impl Fn(&GeneratorContext) -> S + Send + Sync + 'static) -> &mut Self;
    fn set_seed_parser(&mut self, parse: fn(&str) -> i64) -> &mut Self;
}

impl AppGeneratorExt for App {
    fn set_generator<G: Generator>(&mut self, dimension_type: DimensionType, build: impl Fn(&mut GeneratorContext) -> G + Send + Sync + 'static) -> &mut Self {
        self.try_set_generator(dimension_type, move |context| Ok::<_, String>(build(context)))
    }

    fn try_set_generator<G: Generator, E: Display>(&mut self, dimension_type: DimensionType, build: impl Fn(&mut GeneratorContext) -> Result<G, E> + Send + Sync + 'static) -> &mut Self {
        self.world_mut().get_resource_or_init::<DimensionGenerators>().generators.insert(dimension_type, factory(build));
        self
    }

    fn set_default_generator<G: Generator>(&mut self, build: impl Fn(&mut GeneratorContext) -> G + Send + Sync + 'static) -> &mut Self {
        self.world_mut().get_resource_or_init::<DimensionGenerators>().default = factory(move |context| Ok::<_, String>(build(context)));
        self
    }

    fn set_spawn_finder<S: SpawnFinder>(&mut self, dimension_type: DimensionType, finder: impl Fn(&GeneratorContext) -> S + Send + Sync + 'static) -> &mut Self {
        self.world_mut()
            .get_resource_or_init::<DimensionGenerators>()
            .spawn_finders
            .insert(dimension_type, Box::new(move |context| Box::new(finder(context))));
        self
    }

    fn set_seed_parser(&mut self, parse: fn(&str) -> i64) -> &mut Self {
        self.insert_resource(SeedParser(parse))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chorus_core::config::LevelSeed;

    #[test]
    fn a_seed_parser_reads_text_seeds_and_numbers_stay_as_they_are() {
        let mut app = App::new();
        app.set_seed_parser(|text| text.len() as i64);
        let parser = app.world().resource::<SeedParser>().0;

        assert_eq!(LevelSeed::Text("abc".into()).parse_with(parser), 3);
        assert_eq!(LevelSeed::Number(9).parse_with(parser), 9);
    }

    #[test]
    fn the_default_seed_parser_matches_the_config_reading() {
        let seed = LevelSeed::Text("chorus".into());

        assert_eq!(seed.parse_with(SeedParser::default().0), seed.value());
    }
}
