use crate::level::dimension_type::DimensionType;
use crate::level::{DefaultLevel, Dimension, InLevel, Level};
use crate::registry::block_registry::BlockRegistry;
use bevy_ecs::prelude::{Entity, World};
use chorus_worldgen::flat::{FlatGenerator, FlatLayer};

pub(crate) fn store_block_entity(dimension: &mut Dimension, position: glam::IVec3, tag: nbtx::Compound) {
    let (x, z) = (position.x >> 4, position.z >> 4);
    let mut chunk = dimension.get_chunk(x, z).expect("the chunk is loaded").clone();
    chunk.set_block_entity(position.x, position.y, position.z, nbtx::Value::Compound(tag));
    dimension.insert_chunk(x, z, std::sync::Arc::new(chunk));
}

pub(crate) fn flat_dimension(blocks: &BlockRegistry) -> Dimension {
    flat_dimension_on(blocks, "minecraft:stone")
}

pub(crate) fn flat_dimension_on(blocks: &BlockRegistry, top: &str) -> Dimension {
    bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
    let id = |name: &str| blocks.get_block_id(name).expect(name);
    let mut dimension = Dimension::new(
        DimensionType::Overworld,
        FlatGenerator {
            layers: vec![
                FlatLayer {
                    block_id: id("minecraft:stone").raw(),
                    height: 3,
                },
                FlatLayer { block_id: id(top).raw(), height: 1 },
            ],
            biome: 1,
            air_id: id("minecraft:air").raw(),
            min_sub_chunk_y: DimensionType::Overworld.min_sub_chunk_y(),
            sub_chunk_count: DimensionType::Overworld.sub_chunk_count(),
        },
    );
    dimension.request_chunk(0, 0);
    while dimension.tick().is_empty() {
        std::thread::yield_now();
    }
    dimension
}

pub(crate) fn spawn_level(world: &mut World, dimension: Dimension) -> Entity {
    let level = {
        let level = world.spawn(Level::in_memory("test", 0)).id();
        world.insert_resource(DefaultLevel(level));
        level
    };
    world.spawn((dimension, InLevel(level)));
    level
}

#[test]
fn untouched_vanilla_block_entities_store_back_byte_identical() {
    use crate::block::component::brewing_stand_component::BrewingStandComponent;
    use crate::block::component::furnace_component::FurnaceComponent;
    use crate::block::component::inventory_component::InventoryComponent;
    use crate::block::component::record_player_component::RecordPlayerComponent;
    use crate::inventory::container::{ChestPair, Container, StoredExperience};
    use crate::level::DimensionId;
    use crate::level::block_entity::{BlockEntityPlugin, block_entity_at, stored_nbt, track_block_entity_chunks};
    use crate::registry::item_registry::ItemRegistry;
    use crate::world::brewing::state::{Brewing, load_stand_slots};
    use crate::world::furnace::Smelting;
    use crate::world::jukebox::Record;
    use bevy_ecs::system::RunSystemOnce;
    use glam::IVec3;
    use nbtx::{Compound, Value, ValueList};

    fn item(slot: Option<i8>, name: &str, count: i8) -> Compound {
        let mut tag = Compound::new();
        tag.insert("Count".into(), Value::Byte(count));
        tag.insert("Damage".into(), Value::Short(0));
        tag.insert("Name".into(), Value::String(name.into()));
        if let Some(slot) = slot {
            tag.insert("Slot".into(), Value::Byte(slot));
        }
        tag.insert("WasPickedUp".into(), Value::Byte(0));
        tag
    }
    fn tag(id: &str, position: IVec3, movable: bool, fields: Vec<(&str, Value)>) -> Compound {
        let mut tag = Compound::new();
        for (key, value) in fields {
            tag.insert(key.into(), value);
        }
        tag.insert("id".into(), Value::String(id.into()));
        tag.insert("isMovable".into(), Value::Byte(movable as i8));
        tag.insert("x".into(), Value::Int(position.x));
        tag.insert("y".into(), Value::Int(position.y));
        tag.insert("z".into(), Value::Int(position.z));
        tag
    }
    let items = |entries: Vec<Compound>| Value::List(ValueList::Compound(entries));

    let mut blocks = BlockRegistry::new();
    blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
    let y = 4;
    let cases = [
        (
            "minecraft:furnace",
            tag(
                "Furnace",
                IVec3::new(0, y, 0),
                true,
                vec![
                    ("BurnDuration", Value::Short(1600)),
                    ("BurnTime", Value::Short(900)),
                    ("CookTime", Value::Short(42)),
                    ("Items", items(vec![item(Some(0), "minecraft:iron_ore", 5), item(Some(1), "minecraft:coal", 3)])),
                    ("StoredXPInt", Value::Int(350)),
                ],
            ),
        ),
        (
            "minecraft:brewing_stand",
            tag(
                "BrewingStand",
                IVec3::new(2, y, 0),
                true,
                vec![
                    ("CookTime", Value::Short(120)),
                    ("FuelAmount", Value::Short(10)),
                    ("FuelTotal", Value::Short(20)),
                    ("Items", items(vec![item(Some(4), "minecraft:blaze_powder", 2)])),
                ],
            ),
        ),
        (
            "minecraft:jukebox",
            tag("Jukebox", IVec3::new(4, y, 0), true, vec![("RecordItem", Value::Compound(item(None, "minecraft:music_disc_cat", 1)))]),
        ),
        (
            "minecraft:chest",
            tag(
                "Chest",
                IVec3::new(6, y, 0),
                true,
                vec![("Findable", Value::Byte(0)), ("Items", items(vec![item(Some(3), "minecraft:stone", 64)]))],
            ),
        ),
        (
            "minecraft:standing_sign",
            tag(
                "Sign",
                IVec3::new(8, y, 0),
                true,
                vec![
                    ("BackText", Value::Compound(Compound::new())),
                    (
                        "FrontText",
                        Value::Compound({
                            let mut text = Compound::new();
                            text.insert("SignTextColor".into(), Value::Int(-16777216));
                            text.insert("Text".into(), Value::String("kept as is".into()));
                            text
                        }),
                    ),
                    ("IsWaxed", Value::Byte(0)),
                ],
            ),
        ),
        (
            "minecraft:standing_banner",
            tag(
                "Banner",
                IVec3::new(12, y, 0),
                true,
                vec![
                    ("Base", Value::Int(11)),
                    (
                        "Patterns",
                        items(vec![
                            {
                                let mut layer = Compound::new();
                                layer.insert("Color".into(), Value::Int(15));
                                layer.insert("Pattern".into(), Value::String("bs".into()));
                                layer
                            },
                            {
                                let mut layer = Compound::new();
                                layer.insert("Pattern".into(), Value::String("cre".into()));
                                layer.insert("Color".into(), Value::Int(2));
                                layer.insert("Extra".into(), Value::Byte(1));
                                layer
                            },
                        ]),
                    ),
                    ("Type", Value::Int(0)),
                    ("CustomName", Value::String("Flag".into())),
                ],
            ),
        ),
        (
            "minecraft:wall_banner",
            tag("Banner", IVec3::new(14, y, 0), true, vec![("Base", Value::Int(0)), ("Type", Value::Int(1))]),
        ),
        (
            "minecraft:oak_hanging_sign",
            tag(
                "HangingSign",
                IVec3::new(10, y, 0),
                true,
                vec![
                    (
                        "FrontText",
                        Value::Compound({
                            let mut text = Compound::new();
                            text.insert("IgnoreLighting".into(), Value::Byte(0));
                            text.insert("HideGlowOutline".into(), Value::Byte(0));
                            text.insert("SignTextColor".into(), Value::Int(-14013910));
                            text.insert("PersistFormatting".into(), Value::Byte(1));
                            text.insert("TextOwner".into(), Value::String("2535400000000000".into()));
                            text.insert("Text".into(), Value::String("front".into()));
                            text.insert("FilteredText".into(), Value::String("front".into()));
                            text
                        }),
                    ),
                    ("BackText", Value::Compound(Compound::new())),
                    ("IsWaxed", Value::Byte(1)),
                ],
            ),
        ),
    ];
    let mut dimension = flat_dimension(&blocks);
    for (identifier, tag) in &cases {
        let Some(Value::Int(x)) = tag.get("x".as_bytes()) else { unreachable!() };
        assert!(dimension.set_block(IVec3::new(*x, y, 0).into(), 0, blocks.get_block_id(identifier).unwrap()));
        store_block_entity(&mut dimension, IVec3::new(*x, y, 0), tag.clone());
    }

    let mut app = bevy_app::App::new();
    app.add_plugins((
        BlockEntityPlugin::<InventoryComponent, Container>::new(Container::load, Container::save),
        BlockEntityPlugin::<InventoryComponent, ChestPair>::new(ChestPair::load, ChestPair::save),
        BlockEntityPlugin::<FurnaceComponent, StoredExperience>::new(StoredExperience::load, StoredExperience::save),
        BlockEntityPlugin::<FurnaceComponent, Smelting>::new(Smelting::load, Smelting::save),
        BlockEntityPlugin::<BrewingStandComponent, Brewing>::new(Brewing::load, Brewing::save),
        BlockEntityPlugin::<BrewingStandComponent, Container>::new(load_stand_slots, Container::save),
        BlockEntityPlugin::<RecordPlayerComponent, Record>::new(Record::load, Record::save),
        BlockEntityPlugin::<crate::block::component::sign_component::SignComponent, crate::world::sign::Sign>::new(crate::world::sign::Sign::load, crate::world::sign::Sign::save),
        BlockEntityPlugin::<crate::block::component::banner_component::BannerComponent, crate::world::banner::Banner>::new(crate::world::banner::Banner::load, crate::world::banner::Banner::save),
    ));
    let mut world = std::mem::take(app.world_mut());
    world.run_system_once(ItemRegistry::init).expect("item registry loads");
    world.insert_resource(blocks);
    spawn_level(&mut world, dimension);
    track_block_entity_chunks(&mut world);

    for (identifier, tag) in &cases {
        let Some(Value::Int(x)) = tag.get("x".as_bytes()) else { unreachable!() };
        let entity = block_entity_at(&world, DimensionId(0), IVec3::new(*x, y, 0)).unwrap_or_else(|| panic!("{identifier} has a block entity"));
        let stored = stored_nbt(&mut world, entity).unwrap_or_else(|| panic!("{identifier} saves"));
        let bytes = |tag: &Compound| nbtx::to_le_bytes(&Value::Compound(tag.clone())).expect("nbt serializes");
        assert_eq!(bytes(&stored), bytes(tag), "{identifier}");
    }
}
