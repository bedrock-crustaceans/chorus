use super::devices::{Contacts, Environment};
use super::engine::{Destroyed, Engine, Limits, RedstoneState};
use super::inventory::sync_active_containers;
use super::reaction::SignalDispatch;
use super::signal::{Connection, Kind, Signal};
use super::table::RedstoneBlocks;
use crate::block::BlockId;
use crate::block::component::block_entity_component::BlockEntityComponent;
use crate::block::state::block_state::BlockState;
use crate::block::support;
use crate::core::config::LevelConfig;
use crate::core::math::enums::block_face::BlockFace;
use crate::level::Dimension;
use crate::level::DimensionId;
use crate::math::BlockPos;
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::registry::recipe_registry::RecipeRegistry;
use crate::world::block_entity::{ActiveBlockEntities, BlockEntityKey};
use chorus_vanilla_data::block_id;
use glam::IVec3;
use rustc_hash::FxHashMap;

const DIMENSION: DimensionId = DimensionId(0);
const FLOOR: i32 = 4;

pub struct Sim {
    pub level: Dimension,
    pub registry: BlockRegistry,
    pub items: ItemRegistry,
    pub recipes: RecipeRegistry,
    pub blocks: RedstoneBlocks,
    pub state: RedstoneState,
    pub now: i64,
    pub sounds: Vec<String>,
    pub sound_data: Vec<i32>,
    pub destroyed: Vec<Destroyed>,
    pub ejections: Vec<super::engine::Ejection>,
    pub shoves: Vec<super::engine::Shove>,
    pub collections: Vec<super::engine::Collection>,
    pub ignitions: Vec<crate::world::tnt::Ignition>,
    pub still_pistons: bool,
}

fn load_surroundings(dimension: &mut crate::level::generator::dimension::Dimension) {
    for x in -1..=1 {
        for z in -1..=1 {
            dimension.request_chunk(x, z);
        }
    }
    while dimension.loaded_chunks().count() < 9 {
        dimension.tick();
        std::thread::yield_now();
    }
}

pub fn at(x: i32, z: i32) -> IVec3 {
    IVec3::new(x, FLOOR, z)
}

pub fn above(position: IVec3) -> IVec3 {
    position + IVec3::Y
}

#[derive(Clone, Debug)]
pub struct Device {
    identifier: &'static str,
    states: Vec<(&'static str, BlockState)>,
    facing: Option<BlockFace>,
}

impl Device {
    pub fn new(identifier: &'static str) -> Self {
        Self {
            identifier,
            states: Vec::new(),
            facing: None,
        }
    }

    pub fn with(mut self, name: &'static str, value: impl Into<BlockState>) -> Self {
        self.states.push((name, value.into()));
        self
    }

    pub fn facing(mut self, facing: BlockFace) -> Self {
        self.facing = Some(facing);
        self
    }
}

pub fn wire(power: u8) -> Device {
    Device::new(block_id::REDSTONE_WIRE).with("redstone_signal", power as i32)
}

impl Sim {
    pub fn new() -> Self {
        let mut registry = BlockRegistry::new();
        registry.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let mut level = flat_dimension(&registry);
        load_surroundings(&mut level);
        let blocks = RedstoneBlocks::from_registry(&registry, &crate::tests::vanilla_dispatch());
        let items = ItemRegistry::vanilla();
        let recipes = RecipeRegistry::vanilla(&items);
        Self {
            level,
            registry,
            items,
            recipes,
            blocks,
            state: RedstoneState::default(),
            now: 0,
            sounds: Vec::new(),
            sound_data: Vec::new(),
            destroyed: Vec::new(),
            ejections: Vec::new(),
            shoves: Vec::new(),
            collections: Vec::new(),
            ignitions: Vec::new(),
            still_pistons: false,
        }
    }

    fn with_engine<R>(&mut self, act: impl FnOnce(&mut Engine<'_>) -> R) -> R {
        let mut engine = Engine::new(
            &mut self.level,
            super::power::Registries {
                signals: &self.blocks,
                blocks: &self.registry,
                items: &self.items,
                recipes: &self.recipes,
            },
            &mut self.state,
            self.now,
            FxHashMap::from_iter([(DimensionId(0), daytime())]),
            Limits::default(),
        )
        .without_pistons(self.still_pistons.then_some(DimensionId(0)));
        let result = act(&mut engine);
        for sound in engine.sounds.drain(..) {
            self.sounds.push(sound.name.to_string());
            self.sound_data.push(sound.data);
        }
        self.destroyed.append(&mut engine.destroyed);
        self.ejections.append(&mut engine.ejections);
        self.shoves.append(&mut engine.shoves);
        self.collections.append(&mut engine.collections);
        self.ignitions.append(&mut engine.ignitions);
        result
    }

    pub fn place_block(&mut self, position: IVec3, block: BlockId) {
        self.level.set_block(position.into(), 0, block);
        self.with_engine(|engine| engine.block_changed(DIMENSION, position));
    }

    pub fn place(&mut self, position: IVec3, identifier: &str) {
        let block = self.registry.get_block_id(identifier).unwrap_or_else(|| panic!("unknown block {identifier}"));
        self.place_block(position, block);
    }

    pub fn block_entity(&self, block: BlockId) -> Option<BlockEntityComponent> {
        self.registry.component(block).cloned()
    }

    pub fn registries(&self) -> super::power::Registries<'_> {
        super::power::Registries {
            signals: &self.blocks,
            blocks: &self.registry,
            items: &self.items,
            recipes: &self.recipes,
        }
    }

    pub fn grid(&self) -> super::power::Grid<'_> {
        super::power::Grid::new(&self.level, self.registries(), DIMENSION)
    }

    pub fn block_of(&self, device: &Device) -> BlockId {
        let block = self
            .registry
            .get_block_id_with_states(device.identifier, &device.states)
            .unwrap_or_else(|| panic!("no block for {device:?}"));
        match device.facing {
            Some(facing) => self.blocks.signals().with_facing(block, facing).unwrap_or_else(|| panic!("{device:?} cannot face {facing:?}")),
            None => block,
        }
    }

    pub fn place_device(&mut self, position: IVec3, device: Device) {
        let block = self.block_of(&device);
        self.place_block(position, block);
    }

    pub fn clear(&mut self, position: IVec3) {
        let air = self.blocks.air();
        self.place_block(position, air);
    }

    pub fn block_at(&self, position: IVec3) -> Option<BlockId> {
        self.level.get_block(position.into(), 0)
    }

    pub fn signal(&self, position: IVec3) -> Signal {
        self.block_at(position).map_or(super::signal::INERT, |block| *self.blocks.signals().get(block))
    }

    pub fn is_device(&self, position: IVec3) -> bool {
        self.signal(position).is_participant()
    }

    pub fn is(&self, position: IVec3, device: &Device) -> bool {
        self.block_at(position) == Some(self.block_of(device))
    }

    pub fn flag(&self, position: IVec3, name: &str) -> Option<bool> {
        self.blocks.flag(self.block_at(position)?, name)
    }

    pub fn power(&self, position: IVec3) -> u8 {
        let signal = self.signal(position);
        assert!(signal.is_wire(), "expected a wire at {position}, found {signal:?}");
        signal.wire.power
    }

    pub fn is_lit(&self, position: IVec3) -> bool {
        let signal = self.signal(position);
        assert!(signal.is_participant(), "expected a lamp or torch at {position}");
        signal.active
    }

    pub fn tick(&mut self) {
        let dimension = &mut self.level;
        dimension.advance_ticks(LevelConfig::default().scheduled_ticks_per_chunk);
        let due: Vec<IVec3> = dimension.due_ticks().map(|tick| tick.pos).collect();
        self.with_engine(|engine| {
            for position in due {
                engine.due(DIMENSION, position);
            }
            engine.run();
        });
        self.now += 1;
    }

    pub fn tick_sensing(&mut self, sensed: &[(IVec3, Contacts)]) {
        self.state.clear_contacts();
        let dimension = &mut self.level;
        dimension.advance_ticks(LevelConfig::default().scheduled_ticks_per_chunk);
        let due = dimension.due_ticks().map(|tick| (DIMENSION, tick.pos)).collect();
        let contacts = sensed.iter().map(|&(position, contacts)| ((DIMENSION, position), contacts)).collect();
        self.with_engine(|engine| {
            engine.process(super::engine::Inbox { due, contacts, ..Default::default() });
            engine.run();
        });
        self.now += 1;
    }

    pub fn run(&mut self, ticks: usize) {
        for _ in 0..ticks {
            self.tick();
        }
    }

    pub fn fill(&mut self, position: IVec3, name: &str, count: u8) {
        use crate::level::player_data::{StoredItem, StoredSlot, slots_to_nbt};
        let mut tag = nbtx::Compound::new();
        tag.insert("id".into(), nbtx::Value::String("Chest".into()));
        tag.insert("x".into(), nbtx::Value::Int(position.x));
        tag.insert("y".into(), nbtx::Value::Int(position.y));
        tag.insert("z".into(), nbtx::Value::Int(position.z));
        let item = StoredItem {
            name: name.into(),
            count,
            damage: 0,
            block: None,
            tag: None,
        };
        tag.insert("Items".into(), slots_to_nbt(&[StoredSlot { slot: 0, item }]));
        self.level.set_block_entity(position.into(), nbtx::Value::Compound(tag));
    }

    pub fn fill_slots(&mut self, position: IVec3, name: &str, slots: u8) {
        use crate::level::player_data::{StoredItem, StoredSlot, slots_to_nbt};
        let block = self.level.get_block(position.into(), 0).expect("a block");
        let mut tag = match self.level.get_block_entity(position.into()) {
            Some(nbtx::Value::Compound(tag)) => tag.clone(),
            _ => self.block_entity(block).expect("a block entity").base_tag(position.x, position.y, position.z),
        };
        let stored: Vec<StoredSlot> = (0..slots)
            .map(|slot| StoredSlot {
                slot,
                item: StoredItem {
                    name: name.into(),
                    count: 64,
                    damage: 0,
                    block: None,
                    tag: None,
                },
            })
            .collect();
        tag.insert("Items".into(), slots_to_nbt(&stored));
        self.level.set_block_entity(position.into(), nbtx::Value::Compound(tag));
    }

    pub fn pair(&mut self, lead: IVec3, follower: IVec3) {
        for (position, partner, is_lead) in [(lead, follower, 1), (follower, lead, 0)] {
            let block = self.level.get_block(position.into(), 0).expect("a block");
            let mut tag = self.block_entity(block).expect("a block entity").base_tag(position.x, position.y, position.z);
            tag.insert("pairlead".into(), nbtx::Value::Byte(is_lead));
            tag.insert("pairx".into(), nbtx::Value::Int(partner.x));
            tag.insert("pairz".into(), nbtx::Value::Int(partner.z));
            self.level.set_block_entity(position.into(), nbtx::Value::Compound(tag));
        }
    }

    pub fn stored(&self, position: IVec3) -> Vec<crate::level::player_data::StoredSlot> {
        match self.level.get_block_entity(position.into()) {
            Some(nbtx::Value::Compound(tag)) => crate::level::player_data::slots_from_nbt(tag, "Items"),
            _ => Vec::new(),
        }
    }

    pub fn count(&self, position: IVec3, name: &str) -> u32 {
        super::inventory::Contents::read(&self.level, &self.registry, DIMENSION, position).map_or(0, |contents| contents.count_of(name))
    }

    pub fn settle(&mut self) {
        self.run(1);
    }

    pub fn use_block(&mut self, position: IVec3) {
        self.with_engine(|engine| engine.use_block(DIMENSION, position));
        self.settle();
    }

    pub fn contact(&mut self, position: IVec3, contacts: Contacts) {
        self.with_engine(|engine| engine.contact(DIMENSION, position, contacts));
        self.settle();
    }
}

pub fn vanilla_dispatch() -> SignalDispatch {
    let mut app = bevy_app::App::new();
    app.add_plugins(crate::vanilla::VanillaSignalPlugin);
    app.world_mut().remove_resource::<SignalDispatch>().unwrap_or_default()
}

pub fn daytime() -> Environment {
    Environment {
        day_progress: 0.5,
        raining: false,
        thundering: false,
    }
}

pub fn lever(direction: &'static str, on: bool) -> Device {
    Device::new(block_id::LEVER).with("lever_direction", direction).with("open_bit", on)
}

pub fn lever_on_floor(on: bool) -> Device {
    lever("up_north_south", on)
}

pub fn floor_torch(lit: bool) -> Device {
    Device::new(if lit { block_id::REDSTONE_TORCH } else { block_id::UNLIT_REDSTONE_TORCH }).facing(BlockFace::Down)
}

pub fn repeater(input: BlockFace, delay: u8, powered: bool) -> Device {
    Device::new(if powered { block_id::POWERED_REPEATER } else { block_id::UNPOWERED_REPEATER })
        .with("repeater_delay", delay as i32)
        .facing(input)
}

pub fn comparator(input: BlockFace, subtract: bool, lit: bool) -> Device {
    Device::new(if lit { block_id::POWERED_COMPARATOR } else { block_id::UNPOWERED_COMPARATOR })
        .with("output_lit_bit", lit)
        .with("output_subtract_bit", subtract)
        .facing(input)
}

pub fn button(facing: BlockFace, pressed: bool) -> Device {
    Device::new(block_id::STONE_BUTTON).with("button_pressed_bit", pressed).facing(facing)
}

pub fn observer(facing: BlockFace, powered: bool) -> Device {
    Device::new(block_id::OBSERVER).with("powered_bit", powered).facing(facing)
}

pub fn stone_plate(power: i32) -> Device {
    Device::new(block_id::STONE_PRESSURE_PLATE).with("redstone_signal", power)
}

pub fn launcher(identifier: &'static str, facing: BlockFace, triggered: bool) -> Device {
    Device::new(identifier).with("triggered_bit", triggered).facing(facing)
}

#[test]
fn a_lever_powers_a_wire_line_with_decay() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 0), lever_on_floor(false));
    for x in 1..=4 {
        sim.place_device(at(x, 0), wire(0));
    }
    sim.settle();
    sim.use_block(at(0, 0));
    assert_eq!((1..=4).map(|x| sim.power(at(x, 0))).collect::<Vec<_>>(), vec![15, 14, 13, 12]);
    sim.use_block(at(0, 0));
    assert_eq!((1..=4).map(|x| sim.power(at(x, 0))).collect::<Vec<_>>(), vec![0, 0, 0, 0]);
}

#[test]
fn wire_signal_dies_after_fifteen_blocks() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 0), lever_on_floor(false));
    for x in 1..=15 {
        sim.place_device(at(x, 0), wire(0));
    }
    sim.place_device(at(15, 1), wire(0));
    sim.use_block(at(0, 0));
    assert_eq!(sim.power(at(15, 0)), 1);
    assert_eq!(sim.power(at(15, 1)), 0);
}

#[test]
fn a_redstone_block_powers_an_adjacent_lamp() {
    let mut sim = Sim::new();
    sim.place(at(0, 0), block_id::REDSTONE_LAMP);
    sim.settle();
    assert!(!sim.is_lit(at(0, 0)));
    sim.place(at(1, 0), block_id::REDSTONE_BLOCK);
    sim.settle();
    assert!(sim.is_lit(at(0, 0)));
    sim.clear(at(1, 0));
    sim.run(2);
    assert!(sim.is_lit(at(0, 0)), "lamps keep burning for a moment");
    sim.run(6);
    assert!(!sim.is_lit(at(0, 0)));
}

#[test]
fn a_torch_inverts_the_signal_of_its_support() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 0), lever("west", false));
    sim.place(at(1, 0), block_id::STONE);
    sim.place_device(above(at(1, 0)), floor_torch(true));
    sim.settle();
    assert!(sim.is_lit(above(at(1, 0))));
    sim.use_block(at(0, 0));
    sim.run(4);
    assert!(!sim.is_lit(above(at(1, 0))), "a powered support turns the torch off");
    sim.use_block(at(0, 0));
    sim.run(4);
    assert!(sim.is_lit(above(at(1, 0))));
}

#[test]
fn a_torch_powers_the_wire_beside_it_and_the_block_above() {
    let mut sim = Sim::new();
    sim.place(at(1, 0), block_id::STONE);
    sim.place(at(2, 0), block_id::STONE);
    sim.place_device(above(at(1, 0)), floor_torch(true));
    sim.place_device(above(at(2, 0)), wire(0));
    sim.place(above(above(at(1, 0))), block_id::STONE);
    sim.place_device(above(above(above(at(1, 0)))), wire(0));
    sim.settle();
    assert_eq!(sim.power(above(at(2, 0))), 15);
    assert_eq!(sim.power(above(above(above(at(1, 0))))), 15, "the block above a torch is strongly powered");
}

#[test]
fn a_repeater_delays_and_restores_full_strength() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 0), lever_on_floor(false));
    sim.place_device(at(1, 0), wire(0));
    sim.place_device(at(2, 0), repeater(BlockFace::West, 1, false));
    sim.place_device(at(3, 0), wire(0));
    sim.place_device(at(4, 0), wire(0));
    sim.settle();
    sim.use_block(at(0, 0));
    assert_eq!(sim.power(at(1, 0)), 15);
    assert_eq!(sim.power(at(3, 0)), 0);
    sim.run(2);
    assert_eq!(sim.power(at(3, 0)), 0);
    sim.run(6);
    assert_eq!(sim.power(at(3, 0)), 15);
    assert_eq!(sim.power(at(4, 0)), 14);
}

#[test]
fn a_repeater_only_outputs_forward() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 2), lever_on_floor(false));
    sim.place_device(at(1, 2), repeater(BlockFace::West, 0, false));
    sim.place_device(at(2, 2), wire(0));
    sim.place_device(at(1, 1), wire(0));
    sim.place_device(at(1, 3), wire(0));
    sim.settle();
    sim.use_block(at(0, 2));
    sim.run(4);
    assert_eq!(sim.power(at(2, 2)), 15);
    assert_eq!(sim.power(at(1, 1)), 0);
    assert_eq!(sim.power(at(1, 3)), 0);
}

#[test]
fn a_locked_repeater_ignores_its_input() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 2), lever_on_floor(false));
    sim.place_device(at(1, 2), repeater(BlockFace::West, 0, false));
    sim.place_device(at(2, 2), wire(0));
    sim.place_device(at(1, 1), repeater(BlockFace::North, 0, true));
    sim.place(at(1, 0), block_id::REDSTONE_BLOCK);
    sim.settle();
    sim.use_block(at(0, 2));
    sim.run(6);
    assert_eq!(sim.power(at(2, 2)), 0);
}

#[test]
fn a_pressed_button_releases_after_its_duration() {
    let mut sim = Sim::new();
    sim.place(at(1, 0), block_id::STONE);
    sim.place_device(above(at(1, 0)), button(BlockFace::Up, false));
    sim.settle();
    sim.use_block(above(at(1, 0)));
    assert_eq!(sim.flag(above(at(1, 0)), "button_pressed_bit"), Some(true));
    sim.run(10);
    assert_eq!(sim.flag(above(at(1, 0)), "button_pressed_bit"), Some(true));
    sim.run(15);
    assert_eq!(sim.flag(above(at(1, 0)), "button_pressed_bit"), Some(false));
}

#[test]
fn an_observer_pulses_when_the_block_it_watches_changes() {
    let mut sim = Sim::new();
    sim.place_device(at(2, 0), observer(BlockFace::East, false));
    sim.place_device(at(1, 0), wire(0));
    sim.settle();
    sim.place(at(3, 0), block_id::STONE);
    sim.run(3);
    assert!(sim.flag(at(2, 0), "powered_bit") == Some(true));
    assert_eq!(sim.power(at(1, 0)), 15);
    sim.run(4);
    assert!(sim.flag(at(2, 0), "powered_bit") == Some(false));
    assert_eq!(sim.power(at(1, 0)), 0);
}

#[test]
fn a_pressure_plate_follows_its_contacts() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 0), stone_plate(0));
    sim.place_device(at(1, 0), wire(0));
    sim.settle();
    sim.contact(at(0, 0), Contacts { living: 1, other: 0 });
    assert_eq!(sim.power(at(1, 0)), 15);
    sim.contact(at(0, 0), Contacts::default());
    sim.run(21);
    assert_eq!(sim.power(at(1, 0)), 0);
}

#[test]
fn an_occupied_pressure_plate_stays_on_through_its_recheck() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 0), stone_plate(0));
    sim.place_device(at(1, 0), wire(0));
    sim.settle();
    let standing = [(at(0, 0), Contacts { living: 1, other: 0 })];
    sim.tick_sensing(&standing);
    let sounds = sim.sounds.len();
    for _ in 0..45 {
        sim.tick_sensing(&standing);
        assert_eq!(sim.power(at(1, 0)), 15);
    }
    assert_eq!(sim.sounds.len(), sounds, "no off and on again while someone stands on it");
}

#[test]
fn a_strongly_powered_block_powers_the_wire_beside_it() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 0), lever("west", false));
    sim.place(at(1, 0), block_id::STONE);
    sim.place_device(at(2, 0), wire(0));
    sim.settle();
    sim.use_block(at(0, 0));
    assert_eq!(sim.power(at(2, 0)), 15);
}

#[test]
fn a_weakly_powered_block_does_not_power_the_wire_beside_it() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 0), lever_on_floor(false));
    sim.place(at(1, 0), block_id::STONE);
    sim.place_device(at(2, 0), wire(0));
    sim.settle();
    sim.use_block(at(0, 0));
    assert_eq!(sim.power(at(2, 0)), 0);
}

#[test]
fn neighbouring_wires_connect_and_dead_ends_stay_straight() {
    let mut sim = Sim::new();
    sim.place_device(at(1, 1), wire(0));
    sim.place_device(at(2, 1), wire(0));
    sim.settle();
    let sides = |sim: &Sim, position| {
        assert!(sim.signal(position).is_wire());
        sim.signal(position).wire.connections.map(Connection::is_connected)
    };
    assert_eq!(sides(&sim, at(1, 1)), [false, true, false, true]);
    assert_eq!(sides(&sim, at(2, 1)), [false, true, false, true]);
}

#[test]
fn a_lone_wire_is_a_dot() {
    let mut sim = Sim::new();
    sim.place_device(at(1, 1), wire(0));
    sim.settle();
    assert!(sim.signal(at(1, 1)).wire.is_dot() && sim.signal(at(1, 1)).is_wire());
}

#[test]
fn dust_points_at_power_components_but_not_at_consumers() {
    let is_dot = |neighbour: &str| {
        let mut sim = Sim::new();
        sim.place_device(at(1, 1), wire(0));
        sim.place(at(2, 1), neighbour);
        sim.settle();
        sim.signal(at(1, 1)).wire.is_dot() && sim.signal(at(1, 1)).is_wire()
    };
    assert!(is_dot(block_id::REDSTONE_LAMP));
    assert!(is_dot(block_id::NOTEBLOCK));
    assert!(!is_dot(block_id::REDSTONE_BLOCK));
}

#[test]
fn wire_climbs_a_block_and_descends_again() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 0), lever_on_floor(false));
    sim.place_device(at(1, 0), wire(0));
    sim.place(at(2, 0), block_id::STONE);
    sim.place_device(above(at(2, 0)), wire(0));
    sim.place_device(at(3, 0), wire(0));
    sim.settle();
    sim.use_block(at(0, 0));
    assert_eq!(sim.power(above(at(2, 0))), 14);
    assert_eq!(sim.power(at(3, 0)), 13);
}

#[test]
fn a_comparator_passes_a_signal_and_subtracts_a_side_signal() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 2), lever_on_floor(false));
    sim.place_device(at(1, 2), wire(0));
    sim.place_device(at(2, 2), wire(0));
    sim.place_device(at(3, 2), comparator(BlockFace::West, false, false));
    sim.place_device(at(4, 2), wire(0));
    sim.settle();
    sim.use_block(at(0, 2));
    sim.run(4);
    assert_eq!(sim.power(at(4, 2)), 14);
    sim.use_block(at(3, 2));
    sim.place(at(3, 1), block_id::REDSTONE_BLOCK);
    sim.run(4);
    assert_eq!(sim.power(at(4, 2)), 0, "a 14 input minus a side input of 15 leaves nothing");
}

#[test]
fn a_lit_comparator_passes_on_a_changed_signal() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 2), lever_on_floor(false));
    sim.place_device(at(1, 2), wire(0));
    sim.place_device(at(2, 2), wire(0));
    sim.place_device(at(3, 2), comparator(BlockFace::West, false, false));
    sim.place_device(at(4, 2), wire(0));
    sim.settle();
    sim.use_block(at(0, 2));
    sim.run(4);
    assert_eq!(sim.power(at(4, 2)), 14);
    sim.place(at(2, 1), block_id::REDSTONE_BLOCK);
    sim.run(4);
    assert_eq!(sim.power(at(4, 2)), 15);
}

fn place_with(sim: &mut Sim, position: IVec3, identifier: &str, states: &[(&str, crate::block::state::block_state::BlockState)]) {
    let block = sim.registry.get_block_id_with_states(identifier, states).expect("block permutation exists");
    sim.place_block(position, block);
}

#[test]
fn a_trapdoor_and_a_fence_gate_follow_their_power() {
    let mut sim = Sim::new();
    sim.place(at(0, 0), "minecraft:trapdoor");
    sim.place(at(0, 2), "minecraft:fence_gate");
    sim.settle();
    sim.place(at(1, 0), block_id::REDSTONE_BLOCK);
    sim.place(at(1, 2), block_id::REDSTONE_BLOCK);
    sim.settle();
    assert!(sim.flag(at(0, 0), "open_bit") == Some(true));
    assert!(sim.flag(at(0, 2), "open_bit") == Some(true));
    sim.clear(at(1, 0));
    sim.clear(at(1, 2));
    sim.settle();
    assert!(sim.flag(at(0, 0), "open_bit") == Some(false));
    assert!(sim.flag(at(0, 2), "open_bit") == Some(false));
}

#[test]
fn both_halves_of_a_door_open_together() {
    use crate::block::state::block_state::BlockState;
    let mut sim = Sim::new();
    let lower = at(0, 0);
    let upper = above(lower);
    place_with(&mut sim, lower, "minecraft:wooden_door", &[("upper_block_bit", BlockState::Bool(false))]);
    place_with(&mut sim, upper, "minecraft:wooden_door", &[("upper_block_bit", BlockState::Bool(true))]);
    sim.settle();
    sim.place(at(1, 0), block_id::REDSTONE_BLOCK);
    sim.settle();
    assert!(sim.flag(lower, "open_bit") == Some(true) && sim.flag(lower, "upper_block_bit") == Some(false));
    assert!(sim.flag(upper, "open_bit") == Some(true) && sim.flag(upper, "upper_block_bit") == Some(true));
}

#[test]
fn an_iron_door_is_not_interactable_but_obeys_power() {
    use crate::block::component::interactable_component::InteractableComponent;
    use crate::block::state::block_state::BlockState;
    let mut sim = Sim::new();
    let lower = at(0, 0);
    place_with(&mut sim, lower, "minecraft:iron_door", &[("upper_block_bit", BlockState::Bool(false))]);
    place_with(&mut sim, above(lower), "minecraft:iron_door", &[("upper_block_bit", BlockState::Bool(true))]);
    sim.settle();
    let iron = sim.registry.get_block_id("minecraft:iron_door").unwrap();
    let wooden = sim.registry.get_block_id("minecraft:wooden_door").unwrap();
    assert!(!sim.registry.has_component::<InteractableComponent>(iron));
    assert!(sim.registry.has_component::<InteractableComponent>(wooden));
    sim.place(at(1, 0), block_id::REDSTONE_BLOCK);
    sim.settle();
    assert!(sim.flag(lower, "open_bit") == Some(true));
}

#[test]
fn a_copper_bulb_toggles_on_each_rising_edge() {
    let mut sim = Sim::new();
    sim.place(at(0, 0), "minecraft:copper_bulb");
    sim.settle();
    let lit = |sim: &Sim| sim.flag(at(0, 0), "lit") == Some(true);
    assert!(!lit(&sim));
    sim.place(at(1, 0), block_id::REDSTONE_BLOCK);
    sim.settle();
    assert!(lit(&sim));
    sim.clear(at(1, 0));
    sim.settle();
    assert!(lit(&sim), "losing power keeps the bulb lit");
    sim.place(at(1, 0), block_id::REDSTONE_BLOCK);
    sim.settle();
    assert!(!lit(&sim));
}

fn piston(facing: BlockFace, sticky: bool) -> Device {
    Device::new(if sticky { block_id::STICKY_PISTON } else { block_id::PISTON }).facing(facing)
}

fn piston_arm(facing: BlockFace, sticky: bool) -> Device {
    Device::new(if sticky { block_id::STICKY_PISTON_ARM_COLLISION } else { block_id::PISTON_ARM_COLLISION }).facing(facing)
}

fn is_arm(sim: &Sim, position: IVec3) -> bool {
    sim.signal(position).kind == Kind::PistonArm
}

fn is_block(sim: &Sim, position: IVec3, identifier: &str) -> bool {
    sim.level.get_block(position.into(), 0) == sim.registry.get_block_id(identifier)
}

#[test]
fn a_piston_pushes_a_block_and_leaves_it_when_it_retracts() {
    let mut sim = Sim::new();
    sim.place_device(at(2, 0), piston(BlockFace::East, false));
    sim.place(at(3, 0), block_id::STONE);
    sim.settle();
    sim.place(at(2, 1), block_id::REDSTONE_BLOCK);
    sim.run(4);
    assert!(is_arm(&sim, at(3, 0)));
    assert!(is_block(&sim, at(4, 0), block_id::STONE));
    sim.clear(at(2, 1));
    sim.run(4);
    assert!(!sim.is_device(at(3, 0)));
    assert!(is_block(&sim, at(4, 0), block_id::STONE));
}

#[test]
fn dust_running_past_a_piston_powers_it_whatever_its_shape() {
    let mut sim = Sim::new();
    sim.place_device(at(2, 0), piston(BlockFace::East, false));
    sim.place(at(3, 0), block_id::STONE);
    for x in 1..=3 {
        sim.place_device(at(x, 1), wire(0));
    }
    sim.settle();
    sim.place(at(0, 1), block_id::REDSTONE_BLOCK);
    sim.run(4);
    assert!(is_arm(&sim, at(3, 0)));
    assert!(is_block(&sim, at(4, 0), block_id::STONE));
}

#[test]
fn power_beside_the_space_above_a_piston_does_not_extend_it() {
    let mut sim = Sim::new();
    sim.place_device(at(2, 0), piston(BlockFace::East, false));
    sim.settle();
    sim.place(above(at(1, 0)), block_id::REDSTONE_BLOCK);
    sim.run(4);
    assert!(!is_arm(&sim, at(3, 0)), "Bedrock pistons have no quasi-connectivity");
}

#[test]
fn a_sticky_piston_pulls_the_block_in_front_of_its_head() {
    let mut sim = Sim::new();
    sim.place_device(at(2, 0), piston(BlockFace::East, true));
    sim.place(at(4, 0), block_id::STONE);
    sim.settle();
    sim.place(at(2, 1), block_id::REDSTONE_BLOCK);
    sim.run(4);
    assert!(is_arm(&sim, at(3, 0)));
    assert!(is_block(&sim, at(4, 0), block_id::STONE));
    sim.clear(at(2, 1));
    sim.run(4);
    assert!(is_block(&sim, at(3, 0), block_id::STONE));
    assert!(sim.level.get_block(BlockPos::new(4, FLOOR, 0), 0) == Some(sim.blocks.air()));
}

#[test]
fn a_piston_pushes_a_chest_with_its_contents() {
    let mut sim = Sim::new();
    sim.place_device(at(2, 0), piston(BlockFace::East, false));
    sim.place(at(3, 0), block_id::CHEST);
    sim.fill(at(3, 0), "minecraft:stone", 5);
    sim.settle();
    sim.place(at(2, 1), block_id::REDSTONE_BLOCK);
    sim.run(4);
    assert!(is_arm(&sim, at(3, 0)));
    assert!(is_block(&sim, at(4, 0), block_id::CHEST));
    assert_eq!(sim.count(at(4, 0), "minecraft:stone"), 5);
    let moved = sim.level.get_block_entity(BlockPos::new(4, FLOOR, 0));
    assert!(matches!(moved, Some(nbtx::Value::Compound(tag)) if tag.get("x".as_bytes()) == Some(&nbtx::Value::Int(4))));
}

#[test]
fn a_piston_pushes_a_retracted_piston() {
    let mut sim = Sim::new();
    sim.place_device(at(2, 0), piston(BlockFace::East, false));
    sim.place_device(at(3, 0), piston(BlockFace::South, false));
    sim.settle();
    sim.place(at(2, 1), block_id::REDSTONE_BLOCK);
    sim.run(4);
    assert!(is_arm(&sim, at(3, 0)));
    assert!(sim.is(at(4, 0), &piston(BlockFace::South, false)));
}

#[test]
fn a_piston_cannot_push_more_than_twelve_blocks() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 2), piston(BlockFace::East, false));
    for x in 1..=13 {
        sim.place(at(x, 2), block_id::STONE);
    }
    sim.settle();
    sim.place(at(0, 3), block_id::REDSTONE_BLOCK);
    sim.run(4);
    assert!(is_block(&sim, at(1, 2), block_id::STONE));
    assert!(!is_arm(&sim, at(1, 2)));
}

#[test]
fn a_piston_pushes_twelve_blocks() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 2), piston(BlockFace::East, false));
    for x in 1..=12 {
        sim.place(at(x, 2), block_id::STONE);
    }
    sim.settle();
    sim.place(at(0, 3), block_id::REDSTONE_BLOCK);
    sim.run(4);
    assert!(is_arm(&sim, at(1, 2)));
    assert!(is_block(&sim, at(13, 2), block_id::STONE));
}

#[test]
fn obsidian_blocks_a_piston() {
    let mut sim = Sim::new();
    sim.place_device(at(2, 0), piston(BlockFace::East, false));
    sim.place(at(3, 0), block_id::OBSIDIAN);
    sim.settle();
    sim.place(at(2, 1), block_id::REDSTONE_BLOCK);
    sim.run(4);
    assert!(is_block(&sim, at(3, 0), block_id::OBSIDIAN));
    assert!(!is_arm(&sim, at(3, 0)));
}

#[test]
fn slime_drags_the_blocks_stuck_to_its_sides() {
    let mut sim = Sim::new();
    let high = |x, z| at(x, z) + IVec3::new(0, 3, 0);
    sim.place_device(high(2, 0), piston(BlockFace::East, false));
    sim.place(high(3, 0), block_id::SLIME);
    sim.place(high(3, 1), block_id::STONE);
    sim.settle();
    sim.place(high(1, 0), block_id::REDSTONE_BLOCK);
    sim.run(4);
    assert!(is_block(&sim, high(4, 0), block_id::SLIME));
    assert!(is_block(&sim, high(4, 1), block_id::STONE));
}

#[test]
fn slime_on_the_ground_cannot_be_pushed_because_the_ground_is_stuck_to_it() {
    let mut sim = Sim::new();
    sim.place_device(at(2, 0), piston(BlockFace::East, false));
    sim.place(at(3, 0), block_id::SLIME);
    sim.settle();
    sim.place(at(1, 0), block_id::REDSTONE_BLOCK);
    sim.run(4);
    assert!(is_block(&sim, at(3, 0), block_id::SLIME));
}

#[test]
fn a_piston_keeps_its_state_in_a_block_entity() {
    let mut sim = Sim::new();
    sim.place_device(at(2, 0), piston(BlockFace::East, false));
    sim.settle();
    sim.place(at(2, 1), block_id::REDSTONE_BLOCK);
    sim.run(4);
    assert!(super::pistons::is_extended(&sim.grid(), at(2, 0)));
    sim.clear(at(2, 1));
    sim.run(4);
    assert!(!super::pistons::is_extended(&sim.grid(), at(2, 0)));
}

#[test]
fn a_torch_toggled_too_fast_burns_out() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 0), lever("west", false));
    sim.place(at(1, 0), block_id::STONE);
    sim.place_device(above(at(1, 0)), floor_torch(true));
    sim.settle();
    for _ in 0..5 {
        sim.use_block(at(0, 0));
        sim.run(4);
        sim.use_block(at(0, 0));
        sim.run(4);
    }
    assert!(!sim.is_lit(above(at(1, 0))), "eight toggles within a minute burn a torch out");
    sim.run(200);
    assert!(sim.is_lit(above(at(1, 0))), "a burnt out torch relights once it cools down");
}

#[test]
fn a_note_block_plays_on_each_rising_edge_and_can_be_tuned() {
    let mut sim = Sim::new();
    sim.place(at(0, 0), block_id::NOTEBLOCK);
    sim.settle();
    sim.place(at(1, 0), block_id::REDSTONE_BLOCK);
    sim.settle();
    assert_eq!(sim.sounds.iter().filter(|sound| **sound == super::sound::NOTE).count(), 1);
    sim.clear(at(1, 0));
    sim.settle();
    assert_eq!(sim.sounds.iter().filter(|sound| **sound == super::sound::NOTE).count(), 1);
    sim.place(at(1, 0), block_id::REDSTONE_BLOCK);
    sim.settle();
    assert_eq!(sim.sounds.iter().filter(|sound| **sound == super::sound::NOTE).count(), 2);
    sim.use_block(at(0, 0));
    assert_eq!(sim.sounds.iter().filter(|sound| **sound == super::sound::NOTE).count(), 3);
}

#[test]
fn a_lever_click_makes_a_sound_for_its_new_state() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 0), lever_on_floor(false));
    sim.settle();
    sim.use_block(at(0, 0));
    let on = sim.block_at(at(0, 0)).unwrap().raw();
    sim.use_block(at(0, 0));
    let off = sim.block_at(at(0, 0)).unwrap().raw();
    assert_eq!(sim.sounds, vec![chorus_vanilla_data::signal::sound::CLICK_ON, chorus_vanilla_data::signal::sound::CLICK_OFF]);
    assert_eq!(sim.sound_data, vec![on, off]);
}

#[test]
fn a_button_press_and_release_play_the_sound_of_their_new_block() {
    let mut sim = Sim::new();
    sim.place(at(1, 0), block_id::STONE);
    sim.place_device(above(at(1, 0)), button(BlockFace::Up, false));
    sim.settle();
    sim.use_block(above(at(1, 0)));
    let pressed = sim.block_at(above(at(1, 0))).unwrap().raw();
    sim.run(25);
    let released = sim.block_at(above(at(1, 0))).unwrap().raw();
    assert_eq!(sim.sounds, vec![chorus_vanilla_data::signal::sound::CLICK_ON, chorus_vanilla_data::signal::sound::CLICK_OFF]);
    assert_eq!(sim.sound_data, vec![pressed, released]);
}

#[test]
fn an_unsupported_device_is_left_to_the_support_rule() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 0), lever_on_floor(false));
    sim.place_device(at(2, 0), wire(0));
    sim.settle();
    sim.place(at(0, 0) + IVec3::NEG_Y, block_id::AIR);
    sim.place(at(2, 0) + IVec3::NEG_Y, block_id::AIR);
    sim.settle();
    assert!(sim.destroyed.is_empty());
    assert!(sim.is_device(at(0, 0)));
    assert!(sim.is_device(at(2, 0)));
}

fn hopper(facing: BlockFace) -> Device {
    Device::new(block_id::HOPPER).with("toggle_bit", false).facing(facing)
}

#[test]
fn a_hopper_moves_items_from_the_chest_above_into_the_chest_below() {
    let mut sim = Sim::new();
    let top = above(above(at(0, 0)));
    let middle = above(at(0, 0));
    let bottom = at(0, 0);
    sim.place(top, block_id::CHEST);
    sim.place_device(middle, hopper(BlockFace::Down));
    sim.place(bottom, block_id::CHEST);
    sim.fill(top, "minecraft:stone", 3);
    sim.run(40);
    assert_eq!(sim.count(bottom, "minecraft:stone"), 3);
    assert_eq!(sim.count(top, "minecraft:stone"), 0);
}

#[test]
fn a_hopper_moves_one_item_per_eight_ticks() {
    let mut sim = Sim::new();
    let top = above(above(at(0, 0)));
    sim.place(top, block_id::CHEST);
    sim.place_device(above(at(0, 0)), hopper(BlockFace::Down));
    sim.place(at(0, 0), block_id::CHEST);
    sim.fill(top, "minecraft:stone", 10);
    sim.run(33);
    let moved = sim.count(at(0, 0), "minecraft:stone");
    assert!((3..=5).contains(&moved), "{moved}");
}

#[test]
fn a_hopper_collects_dropped_items_on_its_own_cycle() {
    let mut sim = Sim::new();
    sim.place_device(above(at(0, 0)), hopper(BlockFace::Down));
    sim.run(33);
    let collections = sim.collections.len();
    assert!((3..=5).contains(&collections), "{collections}");
    assert!(sim.collections.iter().all(|collection| collection.hopper == above(at(0, 0))));
}

#[test]
fn a_hopper_under_a_container_does_not_collect_dropped_items() {
    let mut sim = Sim::new();
    sim.place(above(above(at(0, 0))), block_id::CHEST);
    sim.place_device(above(at(0, 0)), hopper(BlockFace::Down));
    sim.run(33);
    assert!(sim.collections.is_empty());
}

#[test]
fn a_powered_hopper_stops_moving_items() {
    let mut sim = Sim::new();
    let top = above(above(at(0, 0)));
    sim.place(top, block_id::CHEST);
    sim.place_device(above(at(0, 0)), hopper(BlockFace::Down));
    sim.place(at(0, 0), block_id::CHEST);
    sim.place(above(at(1, 0)), block_id::REDSTONE_BLOCK);
    sim.fill(top, "minecraft:stone", 3);
    sim.run(40);
    assert_eq!(sim.count(at(0, 0), "minecraft:stone"), 0);
    sim.clear(above(at(1, 0)));
    sim.run(40);
    assert_eq!(sim.count(at(0, 0), "minecraft:stone"), 3);
}

#[test]
fn a_sideways_hopper_feeds_the_container_it_faces() {
    let mut sim = Sim::new();
    sim.place(above(at(0, 0)), block_id::CHEST);
    sim.place_device(above(at(1, 0)), hopper(BlockFace::East));
    sim.place(above(at(2, 0)), block_id::CHEST);
    sim.fill(above(at(1, 0)), "minecraft:stone", 2);
    sim.run(30);
    assert_eq!(sim.count(above(at(2, 0)), "minecraft:stone"), 2);
}

#[test]
fn a_comparator_reads_the_fill_level_of_a_chest() {
    let mut sim = Sim::new();
    sim.place(at(0, 0), block_id::CHEST);
    sim.place_device(at(1, 0), comparator(BlockFace::West, false, false));
    sim.place_device(at(2, 0), wire(0));
    sim.settle();
    sim.fill(at(0, 0), "minecraft:stone", 64);
    sim.place_device(at(1, 0), comparator(BlockFace::West, false, false));
    sim.run(6);
    assert_eq!(sim.power(at(2, 0)), 1);
}

#[test]
fn a_powered_dropper_ejects_one_item_after_four_ticks() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 0), launcher(block_id::DROPPER, BlockFace::East, false));
    sim.fill(at(0, 0), "minecraft:stone", 2);
    sim.place(at(0, 1), block_id::REDSTONE_BLOCK);
    sim.run(2);
    assert!(sim.ejections.is_empty());
    sim.run(6);
    assert_eq!(sim.ejections.len(), 1);
    assert_eq!(sim.count(at(0, 0), "minecraft:stone"), 1);
    sim.run(20);
    assert_eq!(sim.ejections.len(), 1, "a held signal fires once");
}

#[test]
fn a_dropper_feeds_a_container_in_front_instead_of_ejecting() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 0), launcher(block_id::DROPPER, BlockFace::East, false));
    sim.place(at(1, 0), block_id::CHEST);
    sim.fill(at(0, 0), "minecraft:stone", 2);
    sim.place(at(0, 1), block_id::REDSTONE_BLOCK);
    sim.run(10);
    assert!(sim.ejections.is_empty());
    assert_eq!(sim.count(at(1, 0), "minecraft:stone"), 1);
}

#[test]
fn a_note_block_takes_its_instrument_from_the_block_below() {
    let mut sim = Sim::new();
    sim.place(at(0, 0), block_id::GOLD_BLOCK);
    sim.place(above(at(0, 0)), block_id::NOTEBLOCK);
    sim.place(above(at(1, 0)), block_id::REDSTONE_BLOCK);
    sim.settle();
    assert!(sim.sound_data.contains(&(6 << 8)), "{:?}", sim.sound_data);
}

#[test]
fn a_bell_rings_once_when_it_becomes_powered() {
    let mut sim = Sim::new();
    sim.place(at(0, 0), block_id::BELL);
    sim.settle();
    sim.place(at(1, 0), block_id::REDSTONE_BLOCK);
    sim.settle();
    assert_eq!(sim.sounds.iter().filter(|name| **name == "bell.hit").count(), 1);
    assert_eq!(sim.sound_data, vec![-1]);
    sim.run(10);
    assert_eq!(sim.sounds.iter().filter(|name| **name == "bell.hit").count(), 1);
}

#[test]
fn a_powered_rail_passes_power_along_the_track_up_to_eight_blocks() {
    let mut sim = Sim::new();
    for z in 0..=9 {
        sim.place(at(0, z), block_id::GOLDEN_RAIL);
    }
    sim.settle();
    let powered = |sim: &Sim, z| sim.flag(at(0, z), "rail_data_bit") == Some(true);
    sim.place(at(1, 0), block_id::REDSTONE_BLOCK);
    sim.run(4);
    assert!(powered(&sim, 0) && powered(&sim, 8));
    assert!(!powered(&sim, 9));
}

#[test]
fn a_tripwire_powers_both_hooks_while_something_stands_in_it() {
    use crate::block::state::block_state::BlockState;
    let mut sim = Sim::new();
    sim.place(at(-1, 0), block_id::STONE);
    sim.place(at(5, 0), block_id::STONE);
    place_with(&mut sim, at(0, 0), "minecraft:tripwire_hook", &[("direction", BlockState::Int(3))]);
    for x in 1..=3 {
        sim.place(at(x, 0), "minecraft:trip_wire");
    }
    place_with(&mut sim, at(4, 0), "minecraft:tripwire_hook", &[("direction", BlockState::Int(1))]);
    sim.run(4);
    let hooks_powered = |sim: &Sim| [0, 4].map(|x| sim.flag(at(x, 0), "attached_bit") == Some(true) && sim.flag(at(x, 0), "powered_bit") == Some(true));
    let hooks_attached = |sim: &Sim| [0, 4].map(|x| sim.flag(at(x, 0), "attached_bit") == Some(true));
    assert_eq!(hooks_attached(&sim), [true, true]);
    assert_eq!(hooks_powered(&sim), [false, false]);
    sim.contact(at(2, 0), Contacts { living: 1, other: 0 });
    sim.run(4);
    assert_eq!(hooks_powered(&sim), [true, true]);
    sim.contact(at(2, 0), Contacts::default());
    sim.run(30);
    assert_eq!(hooks_powered(&sim), [false, false]);
}

#[test]
fn an_extending_piston_reports_the_blocks_it_moves_so_entities_can_be_pushed() {
    let mut sim = Sim::new();
    sim.place_device(at(2, 0), piston(BlockFace::East, false));
    sim.place(at(3, 0), block_id::STONE);
    sim.settle();
    sim.place(at(2, 1), block_id::REDSTONE_BLOCK);
    sim.run(4);
    assert_eq!(sim.shoves.len(), 1);
    let motion = &sim.shoves[0].motion;
    assert_eq!(motion.piston, at(2, 0));
    assert_eq!(motion.facing, BlockFace::East);
    assert!(motion.expanding);
    assert_eq!(motion.blocks.iter().map(|(cell, _)| *cell).collect::<Vec<_>>(), vec![at(4, 0)]);
}

#[test]
fn a_comparator_reads_the_disc_in_a_jukebox() {
    let mut sim = Sim::new();
    sim.place(at(0, 0), block_id::JUKEBOX);
    let mut record = nbtx::Compound::new();
    record.insert("Name".into(), nbtx::Value::String("minecraft:music_disc_cat".into()));
    let mut tag = nbtx::Compound::new();
    tag.insert("id".into(), nbtx::Value::String("Jukebox".into()));
    tag.insert("x".into(), nbtx::Value::Int(0));
    tag.insert("y".into(), nbtx::Value::Int(4));
    tag.insert("z".into(), nbtx::Value::Int(0));
    tag.insert("RecordItem".into(), nbtx::Value::Compound(record));
    sim.level.set_block_entity(BlockPos::new(0, 4, 0), nbtx::Value::Compound(tag));
    sim.place_device(at(1, 0), comparator(BlockFace::West, false, false));
    sim.place_device(at(2, 0), wire(0));
    sim.run(6);
    assert_eq!(sim.power(at(2, 0)), 2);
}

#[test]
fn powered_tnt_is_removed_and_ignited_once() {
    let mut sim = Sim::new();
    sim.place(at(0, 0), block_id::TNT);
    sim.settle();
    assert!(sim.ignitions.is_empty());
    sim.place(at(1, 0), block_id::REDSTONE_BLOCK);
    sim.run(3);
    assert_eq!(sim.ignitions.len(), 1);
    assert!(!sim.is_device(at(0, 0)));
}

#[test]
fn an_explosion_digs_a_crater_bounded_by_its_radius() {
    let sim = Sim::new();
    let center = glam::Vec3::new(8.5, 4.5, 8.5);
    let reached = crate::world::tnt::reached_blocks(&sim.level, &sim.registry, sim.blocks.air(), DimensionId(0), center, 4.0);
    assert!(reached.contains(&IVec3::new(8, 3, 8)));
    assert!(reached.iter().all(|cell| (cell.as_vec3() + glam::Vec3::splat(0.5)).distance(center) < 4.0 * 1.3 + 1.0));
}

#[test]
fn a_dispenser_places_primed_tnt_and_lights_tnt_with_flint() {
    let mut sim = Sim::new();
    sim.place_device(at(0, 0), launcher(block_id::DISPENSER, BlockFace::East, false));
    sim.fill(at(0, 0), "minecraft:tnt", 2);
    sim.place(at(0, 1), block_id::REDSTONE_BLOCK);
    sim.run(8);
    assert_eq!(sim.ignitions.len(), 1);
    assert!(sim.ejections.is_empty());
    assert_eq!(sim.count(at(0, 0), "minecraft:tnt"), 1);

    let mut sim = Sim::new();
    sim.place_device(at(0, 0), launcher(block_id::DISPENSER, BlockFace::East, false));
    sim.place(at(1, 0), block_id::TNT);
    sim.fill(at(0, 0), "minecraft:flint_and_steel", 1);
    sim.place(at(0, 1), block_id::REDSTONE_BLOCK);
    sim.run(8);
    assert_eq!(sim.ignitions.len(), 1);
    assert!(!sim.is_device(at(1, 0)));
    assert_eq!(sim.count(at(0, 0), "minecraft:flint_and_steel"), 1, "flint wears instead of being used up");
}

fn piston_state(sim: &Sim, position: IVec3) -> i8 {
    match sim.level.get_block_entity(position.into()) {
        Some(nbtx::Value::Compound(tag)) => match tag.get("State".as_bytes()) {
            Some(nbtx::Value::Byte(state)) => *state,
            _ => 0,
        },
        _ => 0,
    }
}

fn is_moving(sim: &Sim, position: IVec3) -> bool {
    sim.signal(position).kind == Kind::Moving
}

#[test]
fn a_pushed_block_travels_as_a_moving_block_before_it_settles() {
    let mut sim = Sim::new();
    sim.place_device(at(2, 0), piston(BlockFace::East, false));
    sim.place(at(3, 0), block_id::STONE);
    sim.settle();
    sim.place(at(2, 1), block_id::REDSTONE_BLOCK);
    let mut seen = Vec::new();
    for _ in 0..6 {
        sim.run(1);
        seen.push((is_moving(&sim, at(4, 0)), piston_state(&sim, at(2, 0))));
    }
    assert!(seen.contains(&(true, 1)), "{seen:?}");
    assert_eq!(seen.last(), Some(&(false, 2)));
    assert!(is_block(&sim, at(4, 0), block_id::STONE));
    assert!(is_arm(&sim, at(3, 0)));
    assert!(sim.is_device(at(3, 0)));
}

fn attached_blocks(sim: &Sim, position: IVec3) -> Vec<IVec3> {
    match sim.level.get_block_entity(position.into()) {
        Some(nbtx::Value::Compound(tag)) => match tag.get("AttachedBlocks".as_bytes()) {
            Some(nbtx::Value::List(nbtx::ValueList::Int(cells))) => cells.as_chunks::<3>().0.iter().map(|cell| IVec3::new(cell[0], cell[1], cell[2])).collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

#[test]
fn a_moving_piston_lists_the_cells_its_blocks_leave_as_attached() {
    let mut sim = Sim::new();
    sim.place_device(at(2, 0), piston(BlockFace::East, true));
    sim.place(at(3, 0), block_id::STONE);
    sim.place(at(4, 0), block_id::STONE);
    sim.settle();
    sim.place(at(2, 1), block_id::REDSTONE_BLOCK);
    let mut extending = Vec::new();
    for _ in 0..6 {
        sim.run(1);
        if piston_state(&sim, at(2, 0)) == 1 {
            extending = attached_blocks(&sim, at(2, 0));
            break;
        }
    }
    extending.sort_by_key(|cell| cell.x);
    assert_eq!(extending, vec![at(3, 0), at(4, 0)]);
    sim.run(8);
    assert!(is_block(&sim, at(4, 0), block_id::STONE) && is_block(&sim, at(5, 0), block_id::STONE));

    sim.clear(at(2, 1));
    let mut retracting = Vec::new();
    for _ in 0..6 {
        sim.run(1);
        if piston_state(&sim, at(2, 0)) == 3 {
            retracting = attached_blocks(&sim, at(2, 0));
            break;
        }
    }
    assert_eq!(retracting, vec![at(4, 0)]);
    sim.run(8);
    assert!(is_block(&sim, at(3, 0), block_id::STONE) && is_block(&sim, at(5, 0), block_id::STONE));
}

#[test]
fn a_sticky_piston_pulls_through_a_moving_block_and_ends_retracted() {
    let mut sim = Sim::new();
    sim.place_device(at(2, 0), piston(BlockFace::East, true));
    sim.place(at(4, 0), block_id::STONE);
    sim.settle();
    sim.place(at(2, 1), block_id::REDSTONE_BLOCK);
    sim.run(8);
    assert_eq!(piston_state(&sim, at(2, 0)), 2);
    sim.clear(at(2, 1));
    let mut seen = Vec::new();
    for _ in 0..8 {
        sim.run(1);
        seen.push((is_moving(&sim, at(3, 0)), piston_state(&sim, at(2, 0))));
    }
    assert!(seen.contains(&(true, 3)), "{seen:?}");
    assert_eq!(seen.last(), Some(&(false, 0)));
    assert!(is_block(&sim, at(3, 0), block_id::STONE));
}

#[test]
fn a_hopper_overflows_into_the_second_half_of_a_double_chest() {
    let mut sim = Sim::new();
    let lead = at(0, 0);
    let follower = at(1, 0);
    sim.place(lead, block_id::CHEST);
    sim.place(follower, block_id::CHEST);
    sim.pair(lead, follower);
    sim.fill_slots(lead, "minecraft:stone", 27);
    let source = above(above(lead));
    sim.place(source, block_id::CHEST);
    sim.place_device(above(lead), hopper(BlockFace::Down));
    sim.fill(source, "minecraft:cobblestone", 2);
    sim.run(40);
    assert_eq!(sim.count(follower, "minecraft:cobblestone"), 2);
    assert_eq!(sim.count(lead, "minecraft:cobblestone"), 2);
    assert!(sim.stored(lead).iter().all(|slot| slot.item.name == "minecraft:stone"));
    assert_eq!(sim.stored(follower).len(), 1);
    assert_eq!(sim.stored(follower)[0].slot, 0);
}

fn store_slots(sim: &mut Sim, position: IVec3, items: &[(u8, &str, u8)]) {
    use crate::level::player_data::{StoredItem, StoredSlot, slots_to_nbt};
    let block = sim.level.get_block(position.into(), 0).expect("a block");
    let mut tag = sim.block_entity(block).expect("a block entity").base_tag(position.x, position.y, position.z);
    let stored: Vec<StoredSlot> = items
        .iter()
        .map(|&(slot, name, count)| StoredSlot {
            slot,
            item: StoredItem {
                name: name.into(),
                count,
                damage: 0,
                block: None,
                tag: None,
            },
        })
        .collect();
    tag.insert("Items".into(), slots_to_nbt(&stored));
    sim.level.set_block_entity(position.into(), nbtx::Value::Compound(tag));
}

#[test]
fn a_hopper_passes_over_an_item_its_target_refuses() {
    let mut sim = Sim::new();
    let furnace = above(at(0, 0));
    sim.place(furnace, block_id::FURNACE);
    sim.place_device(above(furnace), hopper(BlockFace::Down));
    let source = above(above(furnace));
    sim.place(source, block_id::CHEST);
    store_slots(&mut sim, source, &[(0, "minecraft:stick", 4), (1, "minecraft:raw_iron", 2)]);
    sim.run(60);
    assert!(sim.stored(furnace).iter().any(|slot| slot.item.name == "minecraft:raw_iron"));
}

#[test]
fn hoppers_leave_an_ender_chest_alone_and_empty_stacks_are_ignored() {
    let mut sim = Sim::new();
    let ender = at(0, 0);
    sim.place(ender, "minecraft:ender_chest");
    assert!(super::inventory::Contents::read(&sim.level, &sim.registry, DIMENSION, ender).is_none());
    let chest = at(2, 0);
    sim.place(chest, block_id::CHEST);
    store_slots(&mut sim, chest, &[(0, "minecraft:stone", 0)]);
    let contents = super::inventory::Contents::read(&sim.level, &sim.registry, DIMENSION, chest).expect("a chest");
    assert!(contents.is_empty());
}

#[test]
fn a_hopper_feeds_a_furnace_from_above_and_drains_its_output_from_below() {
    let mut sim = Sim::new();
    let furnace = above(at(0, 0));
    sim.place(furnace, block_id::FURNACE);
    sim.place_device(above(furnace), hopper(BlockFace::Down));
    let source = above(above(furnace));
    sim.place(source, block_id::CHEST);
    sim.fill(source, "minecraft:raw_iron", 2);
    sim.run(40);
    let slots = sim.stored(furnace);
    assert!(!slots.is_empty());
    assert!(slots.iter().all(|slot| slot.slot == 0 && slot.item.name == "minecraft:raw_iron"));

    sim.fill_slots(furnace, "minecraft:iron_ingot", 3);
    sim.place_device(at(0, 0), hopper(BlockFace::Down));
    let bucket = at(0, 0) - IVec3::Y;
    sim.place(bucket, block_id::CHEST);
    sim.run(40);
    assert!(sim.count(bucket, "minecraft:iron_ingot") > 0);
    assert_eq!(sim.stored(furnace).iter().filter(|slot| slot.slot < 2).map(|slot| slot.item.count as u32).sum::<u32>(), 128);

    let left = sim.stored(furnace).iter().filter(|slot| slot.slot == 2).map(|slot| slot.item.count as i32).sum::<i32>();
    let banked = match sim.level.get_block_entity(furnace.into()) {
        Some(nbtx::Value::Compound(tag)) => tag.get("StoredXPInt".as_bytes()).cloned(),
        _ => None,
    };
    assert_eq!(banked, Some(nbtx::Value::Int((64 - left) * 70)));
}

#[test]
fn an_open_container_takes_over_what_redstone_wrote() {
    use crate::world::block_entity::{BlockEntityBehaviors, BlockEntityEnv};
    use bevy_ecs::system::RunSystemOnce;
    use chorus_game::inventory::container::ChestBehavior;
    use std::sync::Arc;

    let mut sim = Sim::new();
    let position = at(0, 0);
    sim.place(position, block_id::CHEST);
    let mut world = bevy_ecs::world::World::new();
    world.run_system_once(ItemRegistry::init).expect("item registry loads");
    let items = world.remove_resource::<ItemRegistry>().expect("item registry inserted");
    let recipes = RecipeRegistry::vanilla(&items);
    let mut behaviors = BlockEntityBehaviors::default();
    behaviors.register("Chest", Arc::new(ChestBehavior));
    let mut active = ActiveBlockEntities::default();
    let key = BlockEntityKey::new(DimensionId(0), position);
    let env = BlockEntityEnv {
        blocks: &sim.registry,
        items: &items,
        recipes: &recipes,
        level: &sim.level,
        behaviors: &behaviors,
    };
    assert!(active.activate(env, key));
    sim.fill(position, "minecraft:stone", 3);
    sync_active_containers(&sim.level, &sim.registry, &items, &mut active, &[(DimensionId(0), position)]);
    let held: u16 = active
        .inventory(&key)
        .expect("an inventory")
        .slots()
        .iter()
        .filter(|stack| !stack.is_empty())
        .map(|stack| stack.count)
        .sum();
    assert_eq!(held, 3);
}

#[test]
fn a_powered_piston_stays_retracted_in_a_dimension_without_pistons() {
    let mut sim = Sim::new();
    sim.still_pistons = true;
    let origin = IVec3::new(3, 8, 3);
    sim.place_device(origin, piston(BlockFace::Up, false));
    sim.settle();
    sim.place(BlockFace::Down.step(origin), block_id::REDSTONE_BLOCK);
    sim.run(4);
    assert!(!is_arm(&sim, BlockFace::Up.step(origin)));
    assert_eq!(piston_state(&sim, origin), 0);
}

#[test]
fn a_piston_extends_toward_the_head_side_of_its_stored_facing_direction() {
    for facing in BlockFace::ALL {
        let mut sim = Sim::new();
        let origin = IVec3::new(3, 8, 3);
        sim.place_device(origin, piston(facing, false));
        sim.settle();
        let block = sim.level.get_block(origin.into(), 0).unwrap();
        let stored = match sim.registry.get_permutation(block).unwrap().get_state_value("facing_direction") {
            Some(crate::block::state::block_state::BlockState::Int(value)) => *value as usize,
            other => panic!("unexpected state {other:?}"),
        };
        let expected_state = if facing.is_horizontal() { facing.get_opposite() } else { facing };
        assert_eq!(stored, expected_state.get_index(), "stored state for {facing:?}");
        sim.place(facing.get_opposite().step(origin), block_id::REDSTONE_BLOCK);
        sim.run(4);
        assert!(is_arm(&sim, facing.step(origin)), "head cell for {facing:?}");
        for other in BlockFace::ALL.into_iter().filter(|other| *other != facing) {
            assert!(!is_arm(&sim, other.step(origin)), "arm on {other:?} for {facing:?}");
        }
    }
}

#[test]
fn an_extended_arm_collides_with_the_plate_on_the_head_side_and_a_thin_rod_toward_the_base() {
    use crate::movement::CollisionWorld;
    use crate::player::movement::world::LevelCollision;
    use glam::Vec3;
    for sticky in [false, true] {
        for facing in BlockFace::ALL {
            let mut sim = Sim::new();
            let origin = IVec3::new(3, 8, 3);
            sim.place_device(origin, piston_arm(facing, sticky));
            let collision = LevelCollision {
                level: &sim.level,
                blocks: &sim.registry,
                dimension: DIMENSION,
                air: Some(sim.registry.air()),
                moving: None,
                collidables: &[],
            };
            let mut boxes = Vec::new();
            collision.collision_boxes(origin, &mut |min, max| boxes.push((min - origin.as_vec3(), max - origin.as_vec3())));
            assert_eq!(boxes.len(), 3, "{facing:?}");
            let inside = |point: Vec3| boxes.iter().any(|(min, max)| point.cmpgt(*min).all() && point.cmplt(*max).all());
            let axis = facing.offset().as_vec3();
            let across = Vec3::ONE - axis.abs();
            let point = |along: f32, spread: f32| Vec3::splat(0.5) + axis * (along - 0.5) + across * spread;
            assert!(inside(point(0.9, 0.45)), "plate corner {facing:?}");
            assert!(inside(point(0.9, -0.45)), "plate corner {facing:?}");
            assert!(inside(point(0.5, 0.0)), "rod {facing:?}");
            assert!(inside(point(0.1, 0.0)), "rod root {facing:?}");
            assert!(!inside(point(0.5, 0.3)), "beside the rod {facing:?}");
            assert!(!inside(point(0.1, 0.4)), "beside the rod root {facing:?}");
            assert!(boxes.iter().all(|(min, max)| min.cmpge(Vec3::splat(-1e-6)).all() && max.cmple(Vec3::splat(1.0 + 1e-6)).all()));
        }
    }
}

#[test]
fn a_piston_whose_arm_was_broken_is_retracted_again_and_can_extend() {
    let mut sim = Sim::new();
    sim.place_device(at(2, 0), piston(BlockFace::East, false));
    sim.settle();
    sim.place(at(2, 1), block_id::REDSTONE_BLOCK);
    sim.run(6);
    fn extended(sim: &Sim) -> bool {
        super::pistons::is_extended(&sim.grid(), at(2, 0))
    }
    assert!(is_arm(&sim, at(3, 0)));
    assert!(extended(&sim));
    sim.clear(at(3, 0));
    sim.run(6);
    assert!(!extended(&sim));
    sim.clear(at(2, 1));
    sim.run(6);
    sim.place(at(2, 1), block_id::REDSTONE_BLOCK);
    sim.run(6);
    assert!(is_arm(&sim, at(3, 0)));
}

#[test]
fn dust_survives_on_glass_and_on_top_of_a_hopper() {
    let mut sim = Sim::new();
    sim.place(at(0, 0), block_id::GLASS);
    sim.place_device(above(at(0, 0)), wire(0));
    sim.place_device(at(2, 0), hopper(BlockFace::Down));
    sim.place_device(above(at(2, 0)), wire(0));
    sim.settle();
    assert!(sim.destroyed.is_empty());
    assert!(sim.signal(above(at(0, 0))).is_wire());
    assert!(sim.signal(above(at(2, 0))).is_wire());
}

impl Sim {
    fn supports(&self, position: IVec3, block: BlockId) -> bool {
        let grid = self.grid();
        support::is_supported(&self.registry, block, position, |cell| grid.block(cell))
    }
}

#[test]
fn top_slabs_and_upside_down_stairs_hold_a_plate_but_bottom_slabs_do_not() {
    let mut sim = Sim::new();
    let half = |value: &str| [("minecraft:vertical_half", BlockState::from(value))];
    let plate = at(4, 0);
    let below = plate - IVec3::Y;
    let stone_plate = sim.registry.get_block_id(block_id::STONE_PRESSURE_PLATE).unwrap();
    place_with(&mut sim, below, "minecraft:spruce_slab", &half("top"));
    assert!(sim.supports(plate, stone_plate));
    place_with(&mut sim, below, "minecraft:spruce_slab", &half("bottom"));
    assert!(!sim.supports(plate, stone_plate));
    place_with(&mut sim, below, "minecraft:oak_stairs", &[("upside_down_bit", BlockState::Bool(true))]);
    assert!(sim.supports(plate, stone_plate));
}

#[test]
fn a_wall_lever_needs_a_full_face_behind_it() {
    let mut sim = Sim::new();
    let wall_lever = sim.block_of(&lever("east", false));
    let side = support::attached_side(&sim.registry, wall_lever).unwrap();
    let behind = side.step(at(4, 0));
    sim.place(behind, block_id::GLASS);
    assert!(sim.supports(at(4, 0), wall_lever));
    sim.place_device(behind, hopper(BlockFace::Down));
    assert!(!sim.supports(at(4, 0), wall_lever));
}

#[test]
fn a_lever_whose_support_is_in_an_unloaded_chunk_stays_supported() {
    let sim = Sim::new();
    let edge = at(31, 0);
    for direction in ["east", "west"] {
        let wall_lever = sim.block_of(&lever(direction, false));
        let side = support::attached_side(&sim.registry, wall_lever).unwrap();
        if sim.grid().block(side.step(edge)).is_none() {
            assert!(sim.supports(edge, wall_lever), "{direction}");
            return;
        }
    }
    panic!("no wall lever at the edge has its support outside the loaded chunks");
}

pub(crate) fn flat_dimension(blocks: &BlockRegistry) -> Dimension {
    use crate::level::dimension_type::DimensionType;
    use chorus_worldgen::flat::{FlatGenerator, FlatLayer};
    bevy_tasks::AsyncComputeTaskPool::get_or_init(bevy_tasks::TaskPool::default);
    let id = |name: &str| blocks.get_block_id(name).expect(name);
    let mut dimension = Dimension::new(
        DimensionType::Overworld,
        FlatGenerator {
            layers: vec![FlatLayer {
                block_id: id("minecraft:stone").raw(),
                height: 4,
            }],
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
