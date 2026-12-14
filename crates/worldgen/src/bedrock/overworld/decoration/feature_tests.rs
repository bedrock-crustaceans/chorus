use super::placed::PlacedFeature;
use super::registry::FeatureRegistry;
use super::rules::{self, Feature};
use super::tests::{REGISTRY, load};
use super::world::read;
use crate::shared::biome::Biome;
use crate::shared::blocks::{BlockId, BlockTable, Blocks};
use crate::shared::chunk::biome_volume::{BiomeVolume, SAMPLE_SPACING, sample_count, sample_levels, sample_origin};
use crate::shared::chunk::proto::ProtoChunk;
use crate::shared::chunk::region::Region;
use crate::shared::rng::mersenne::MersenneTwister;
use chorus_vanilla_data::block_id::*;
use glam::IVec3;
use std::sync::Arc;

const MIN_Y: i32 = -64;
const HEIGHT: i32 = 384;

fn table() -> BlockTable<'static> {
    BlockTable::new(&REGISTRY)
}

fn volume_world(blocks: &Blocks, water: BlockId, lava: BlockId, biome_at: impl Fn(i32) -> Biome) -> Region<'_> {
    let levels = sample_levels(HEIGHT);
    let samples: Vec<i32> = (0..sample_count(HEIGHT))
        .map(|index| biome_at(sample_origin(0, 0, MIN_Y).1 + (index % levels) as i32 * SAMPLE_SPACING).bedrock_id())
        .collect();
    let chunks = std::array::from_fn(|slot| {
        let volume = BiomeVolume::resolve(&samples, 0, slot as i32 / 3 - 1, slot as i32 % 3 - 1, MIN_Y, HEIGHT);
        ProtoChunk::with_biome_volume(slot as i32 / 3 - 1, slot as i32 % 3 - 1, MIN_Y, HEIGHT, water, lava, volume)
    });
    Region::new(0, 0, blocks, chunks)
}

fn world(blocks: &Blocks, water: BlockId, lava: BlockId) -> Region<'_> {
    volume_world(blocks, water, lava, |_| Biome::PLAINS)
}

#[test]
fn rules_that_run_are_supported_end_to_end() {
    let mut table = table();
    let loaded = load(&mut table);
    let runnable: Vec<&str> = loaded
        .rules
        .values()
        .filter(|rule| rule.runs() && matches!(rule.feature, Feature::Placed(_)))
        .map(|rule| rule.identifier)
        .collect();
    for name in [
        "minecraft:desert_after_surface_desert_well_feature",
        "minecraft:overworld_amethyst_geode_feature",
        "minecraft:desert_after_surface_cactus_feature_rules",
        "minecraft:jungle_after_surface_bamboo_feature",
        "minecraft:swamp_after_surface_flowers_feature_rules",
        "minecraft:sulfur_caves_surface_sulfur_pool_with_potent_sulfur_feature_rules",
    ] {
        assert!(runnable.contains(&name), "{name}");
    }
    assert!(runnable.contains(&"minecraft:plains_after_surface_flowers_feature_rules"));
    assert!(runnable.contains(&"minecraft:flower_forest_after_surface_flowers_feature_rules"));
}

fn layered_world(blocks: &Blocks, water: BlockId, lava: BlockId, lower: Biome, upper: Biome) -> Region<'_> {
    volume_world(blocks, water, lava, |y| if y < 0 { lower.clone() } else { upper.clone() })
}

#[test]
fn biomes_are_listed_bottom_up_in_first_seen_order() {
    let mut table = table();
    let (water, lava) = (table.name(WATER), table.name(LAVA));
    let blocks = table.finish();
    let region = layered_world(&blocks, water, lava, Biome::DESERT, Biome::PLAINS);
    assert_eq!(super::biome_order(&region, 0, 0), [Biome::DESERT.bedrock_id(), Biome::PLAINS.bedrock_id()]);
    let region = layered_world(&blocks, water, lava, Biome::PLAINS, Biome::DESERT);
    assert_eq!(super::biome_order(&region, 0, 0), [Biome::PLAINS.bedrock_id(), Biome::DESERT.bedrock_id()]);
    let region = world(&blocks, water, lava);
    assert_eq!(super::biome_order(&region, 0, 0), [Biome::PLAINS.bedrock_id()]);
}

#[derive(Debug)]
struct FillFeature {
    block: BlockId,
}

impl PlacedFeature for FillFeature {
    fn run(&self, region: &mut Region, _random: &mut MersenneTwister, pos: IVec3) -> crate::shared::structure::Probed<bool> {
        Ok(region.set(pos, self.block))
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}

const FILL_DOCUMENTS: &str = r#"{
    "test:fill_stone": {
        "format_version": "1.0.0",
        "test:fill_feature": {"description": {"identifier": "test:fill_stone"}, "block": "minecraft:stone"}
    }
}"#;

#[test]
fn custom_feature_types_load_from_extra_documents() {
    let mut registry = FeatureRegistry::vanilla().with_documents(FILL_DOCUMENTS);
    registry.register("test:fill_feature", |loader, doc| {
        let name = doc.body["block"].as_str().ok_or(doc.blocked())?;
        Ok(super::rules::arc(FillFeature { block: loader.table().name(name) }))
    });
    let mut table = table();
    let stone = table.name(STONE);
    let water = table.name(WATER);
    let lava = table.name(LAVA);
    let loaded = rules::load_with_registry(&mut table, &[Arc::from("test:fill_stone")], &registry);
    let feature = loaded.features.get("test:fill_stone").expect("custom feature loads");
    assert!(feature.as_any().is::<FillFeature>());
    let blocks = table.finish();
    let mut region = world(&blocks, water, lava);
    let at = IVec3::new(16, 60, 16);
    assert_ne!(read(&region, at), stone);
    assert!(feature.place(&mut region, &mut MersenneTwister::new(1), at).unwrap());
    assert_eq!(read(&region, at), stone);
}

#[test]
fn unregistered_custom_feature_types_stay_blocked() {
    let registry = FeatureRegistry::vanilla().with_documents(FILL_DOCUMENTS);
    let mut table = table();
    let loaded = rules::load_with_registry(&mut table, &[Arc::from("test:fill_stone")], &registry);
    assert!(!loaded.features.contains_key("test:fill_stone"));
}

fn crevasse_body(extra: &str) -> &'static serde_json::Value {
    let text = format!(r#"{{"description":{{"identifier":"test:crevasse"}}{extra}}}"#);
    Box::leak(Box::new(serde_json::from_str(&text).expect("crevasse test body")))
}

fn stone_ground(region: &mut Region, stone: BlockId, top: i32) {
    for x in -24..24 {
        for z in -24..24 {
            for y in MIN_Y..=top {
                region.set(IVec3::new(x, y, z), stone);
            }
        }
    }
}

#[test]
fn crevasse_schema_defaults_and_ranges() {
    let mut table = table();
    let parsed = super::crevasse::Crevasse::parse(&mut table, crevasse_body("")).expect("every key is optional");
    let text = format!("{parsed:?}");
    for expected in [
        "max_length: 16",
        "max_width: 4",
        "min_footprint: 10",
        "twistiness: 4.0",
        "carve: (6, 10)",
        "fill: (4, 6)",
        "surface: None",
        "fill_block: None",
    ] {
        assert!(text.contains(expected), "{expected} in {text}");
    }
    for bad in [
        r#","max_length":3"#,
        r#","max_length":17"#,
        r#","max_width":1"#,
        r#","max_width":9"#,
        r#","min_footprint":0"#,
        r#","twistiness":16.5"#,
    ] {
        assert!(super::crevasse::Crevasse::parse(&mut table, crevasse_body(bad)).is_none(), "{bad}");
    }
}

#[test]
fn crevasse_without_terrain_fails_after_drawing_every_step() {
    let mut table = table();
    let (water, lava) = (table.name(WATER), table.name(LAVA));
    let crevasse = super::crevasse::Crevasse::parse(&mut table, crevasse_body("")).expect("crevasse");
    let blocks = table.finish();
    let mut region = world(&blocks, water, lava);
    let mut random = MersenneTwister::new(7);
    assert!(!crevasse.place(&mut region, &mut random, IVec3::new(0, 64, 0)));
    let mut reference = MersenneTwister::new(7);
    reference.skip(1 + 1 + 1 + 2 * 8 * 3);
    assert_eq!(random.next_u32(), reference.next_u32());
}

#[test]
fn crevasse_opens_flat_terrain_and_seals_the_top_with_the_surface_block() {
    let mut table = table();
    let (water, lava) = (table.name(WATER), table.name(LAVA));
    let stone = table.name(STONE);
    let bare = super::crevasse::Crevasse::parse(&mut table, crevasse_body("")).expect("crevasse");
    let sealed = super::crevasse::Crevasse::parse(&mut table, crevasse_body(r#","surface_block":"minecraft:brittle_ice","fill_block":"minecraft:water""#)).expect("crevasse");
    let ice = table.name(BRITTLE_ICE);
    let blocks = table.finish();
    let origin = IVec3::new(0, 64, 0);

    let mut region = world(&blocks, water, lava);
    stone_ground(&mut region, stone, 63);
    assert!(bare.place(&mut region, &mut MersenneTwister::new(11), origin));
    assert!(blocks.is_air(read(&region, IVec3::new(0, 63, 0))));
    assert_eq!(read(&region, IVec3::new(0, 40, 0)), stone);

    let mut region = world(&blocks, water, lava);
    stone_ground(&mut region, stone, 63);
    assert!(sealed.place(&mut region, &mut MersenneTwister::new(11), origin));
    assert_eq!(read(&region, IVec3::new(0, 63, 0)), ice);
    assert!((50..63).any(|y| read(&region, IVec3::new(0, y, 0)) == water));
}

#[test]
fn crevasse_does_not_place_on_liquid_terrain() {
    let mut table = table();
    let (water, lava) = (table.name(WATER), table.name(LAVA));
    let crevasse = super::crevasse::Crevasse::parse(&mut table, crevasse_body("")).expect("crevasse");
    let blocks = table.finish();
    let mut region = world(&blocks, water, lava);
    stone_ground(&mut region, water, 63);
    assert!(!crevasse.place(&mut region, &mut MersenneTwister::new(3), IVec3::new(0, 64, 0)));
    assert_eq!(read(&region, IVec3::new(0, 63, 0)), water);
}
