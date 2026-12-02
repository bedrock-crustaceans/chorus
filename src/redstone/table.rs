use super::component::Component;
use crate::block::block_permutation::BlockPermutation;
use crate::block::component::block_entity_component::BlockEntityComponent;
use crate::block::component::collision_box_component::CollisionBoxComponent;
use crate::block::component::collision_boxes_component::CollisionBoxesComponent;
use crate::block::component::explosive_component::ExplosiveComponent;
use crate::block::component::furnace_component::FurnaceComponent;
use crate::block::component::interactable_component::InteractableComponent;
use crate::block::component::inventory_component::InventoryComponent;
use crate::block::component::moveable_component::{MoveableComponent, Movement};
use crate::block::component::note_instrument_component::NoteInstrumentComponent;
use crate::block::component::placed_by_item_component::PlacedByItemComponent;
use crate::block::component::redstone_component::RedstoneComponent;
use crate::block::component::solid_component::SolidComponent;
use crate::block::component::support_component::{SupportComponent, SupportFaces};
use crate::block::component::transparent_component::TransparentComponent;
use crate::block::state::block_state::BlockState;
use crate::core::math::enums::block_face::BlockFace;
use crate::item::item_registry::ItemRegistry;
use crate::registry::block_registry::{BlockRegistry, PermutationTable};
use bevy_ecs::prelude::{Commands, Res, ResMut, Resource};
use glam::Vec3;
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Inert,
    Wire,
    Device,
    Facing(u8, BlockFace),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Topology {
    conducts: bool,
    shape: Shape,
}

#[derive(Resource, Default)]
pub struct RedstoneBlocks {
    components: FxHashMap<i32, Component>,
    ids: FxHashMap<Component, i32>,
    variants: FxHashMap<Component, Vec<i32>>,
    conductors: FxHashSet<i32>,
    supports: FxHashMap<i32, SupportFaces>,
    flips: FxHashMap<(i32, &'static str), i32>,
    mobilities: FxHashMap<i32, MoveableComponent>,
    inventories: FxHashMap<i32, InventoryComponent>,
    entities: FxHashMap<i32, BlockEntityComponent>,
    instruments: FxHashMap<i32, i32>,
    explosives: FxHashMap<i32, ExplosiveComponent>,
    igniters: FxHashMap<i32, &'static [&'static str]>,
    explosive_items: FxHashMap<&'static str, ExplosiveComponent>,
    record_signals: FxHashMap<String, u8>,
    permutations: Arc<PermutationTable>,
    smeltables: FxHashSet<String>,
    fuels: FxHashSet<String>,
    experience: FxHashMap<String, f32>,
    durability: FxHashMap<String, i32>,
    banks_experience: FxHashSet<i32>,
    air: i32,
}

const DEFAULT_MOBILITY: MoveableComponent = MoveableComponent {
    movement: Movement::Both,
    sticky: false,
};

pub const OPEN: &str = "open_bit";
pub const POWERED: &str = "powered_bit";
pub const LIT: &str = "lit";
pub const ATTACHED: &str = "attached_bit";
pub const TOGGLE: &str = "toggle_bit";
pub const RAIL_POWERED: &str = "rail_data_bit";

fn flip(state: &BlockState) -> BlockState {
    match state {
        BlockState::Bool(value) => BlockState::Bool(!value),
        BlockState::Int(value) => BlockState::Int(1 - value.clamp(&0, &1)),
        other => other.clone(),
    }
}

fn flipped_variant(registry: &BlockRegistry, permutation: &BlockPermutation, name: &str) -> Option<i32> {
    permutation.get_state_value(name)?;
    let states: Vec<(&str, BlockState)> = permutation
        .get_states()
        .iter()
        .map(|(key, value)| (key.as_ref(), if key.as_ref() == name { flip(value) } else { value.clone() }))
        .collect();
    registry.get_block_id_with_states(permutation.get_identifier(), &states)
}

fn is_conductor(registry: &BlockRegistry, block_id: i32) -> bool {
    let Some(components) = registry.get_components(block_id) else {
        return true;
    };
    let solid = components.get::<SolidComponent>().is_none_or(|component| component.solid);
    let opaque = components.get::<TransparentComponent>().is_none_or(|component| !component.transparent);
    let full_cube = match components.get::<CollisionBoxesComponent>() {
        Some(boxes) => boxes.volumes.iter().any(|volume| volume.size.cmpge(Vec3::ONE).all()),
        None => components
            .get::<CollisionBoxComponent>()
            .is_none_or(|component| component.enabled && component.size.cmpge(Vec3::ONE).all()),
    };
    solid && opaque && full_cube
}

impl RedstoneBlocks {
    pub fn from_registry(registry: &BlockRegistry) -> Self {
        let mut permutations: Vec<_> = registry.permutations().collect();
        permutations.sort_unstable_by(|first, second| (first.get_identifier(), first.get_index()).cmp(&(second.get_identifier(), second.get_index())));

        let mut table = Self {
            permutations: registry.permutation_table(),
            air: registry.get_block_id(crate::block::block_id::AIR).unwrap_or_default(),
            ..Self::default()
        };
        for permutation in permutations {
            let block_id = permutation.get_hash();
            let device = registry.component::<RedstoneComponent>(block_id).map(|component| component.device);
            if let Some(component) = device.and_then(|device| Component::decode(block_id, device, permutation.get_states())) {
                table.components.insert(block_id, component);
                if !super::component::is_unplaced_torch(permutation.get_states()) {
                    table.ids.entry(component).or_insert(block_id);
                    table.variants.entry(component).or_default().push(block_id);
                }
                if matches!(
                    component,
                    Component::Door(_) | Component::Trapdoor(_) | Component::Gate(_) | Component::Bulb(_) | Component::Bell(_) | Component::Rail(_) | Component::Tripwire(_) | Component::Hook(_)
                ) {
                    for name in [OPEN, POWERED, LIT, TOGGLE, RAIL_POWERED, ATTACHED] {
                        if let Some(flipped) = flipped_variant(registry, permutation, name) {
                            table.flips.insert((block_id, name), flipped);
                        }
                    }
                }
            }
            if is_conductor(registry, block_id) {
                table.conductors.insert(block_id);
            }
            if let Some(support) = registry.component::<SupportComponent>(block_id) {
                table.supports.insert(block_id, support.faces);
            }
            if let Some(explosive) = registry.component::<ExplosiveComponent>(block_id) {
                table.explosives.insert(block_id, *explosive);
                if let Some(interactable) = registry.component::<InteractableComponent>(block_id) {
                    table.igniters.insert(block_id, interactable.items);
                }
                if let Some(placed) = registry.component::<PlacedByItemComponent>(block_id) {
                    table.explosive_items.insert(placed.item, *explosive);
                }
            }
            if let Some(note) = registry.component::<NoteInstrumentComponent>(block_id) {
                table.instruments.insert(block_id, note.instrument as i32);
            }
            if let Some(inventory) = registry.component::<InventoryComponent>(block_id) {
                table.inventories.insert(block_id, *inventory);
            }
            if let Some(entity) = registry.component::<BlockEntityComponent>(block_id) {
                table.entities.insert(block_id, *entity);
            }
            if let Some(moveable) = registry.component::<MoveableComponent>(block_id) {
                table.mobilities.insert(block_id, *moveable);
            }
            if registry.component::<FurnaceComponent>(block_id).is_some() {
                table.banks_experience.insert(block_id);
            }
        }
        table
    }

    pub fn init(registry: Res<BlockRegistry>, mut commands: Commands) {
        commands.insert_resource(Self::from_registry(&registry));
    }

    pub fn flipped(&self, block_id: i32, state: &'static str) -> Option<i32> {
        self.flips.get(&(block_id, state)).copied()
    }

    pub fn learn_items(&mut self, items: &ItemRegistry) {
        let table = items.smelting();
        for definition in items.items() {
            if table.recipe(definition.runtime_id).is_some() {
                self.smeltables.insert(definition.identifier.clone());
            }
            if let Some(signal) = items.record_signal(&definition.identifier) {
                self.record_signals.insert(definition.identifier.clone(), signal);
            }
            if table.fuel(definition.runtime_id).is_some() {
                self.fuels.insert(definition.identifier.clone());
            }
            let experience = table.experience(definition.runtime_id);
            if experience > 0.0 {
                self.experience.insert(definition.identifier.clone(), experience);
            }
            if let Some(durability) = items.max_durability(definition.runtime_id) {
                self.durability.insert(definition.identifier.clone(), durability);
            }
        }
    }

    pub fn index_items(items: Res<ItemRegistry>, mut blocks: ResMut<RedstoneBlocks>) {
        blocks.learn_items(&items);
    }

    #[cfg(test)]
    pub fn add_rules(&mut self, smeltable: &str, fuel: &str) {
        self.smeltables.insert(smeltable.into());
        self.fuels.insert(fuel.into());
    }

    pub fn moving(&self) -> Option<i32> {
        self.ids.get(&Component::Moving).copied()
    }

    pub fn block_nbt(&self, block_id: i32) -> Option<nbtx::Value> {
        self.permutations.get(&block_id).map(BlockPermutation::to_nbt)
    }

    pub fn explosive(&self, block_id: i32) -> Option<ExplosiveComponent> {
        self.explosives.get(&block_id).copied()
    }

    pub fn explosive_item(&self, name: &str) -> Option<ExplosiveComponent> {
        self.explosive_items.get(name).copied()
    }

    pub fn ignites(&self, block_id: i32, item: &str) -> bool {
        self.igniters.get(&block_id).is_some_and(|items| items.contains(&item))
    }

    pub fn record_signal(&self, name: &str) -> Option<u8> {
        self.record_signals.get(name).copied()
    }

    pub fn is_smeltable(&self, name: &str) -> bool {
        self.smeltables.contains(name)
    }

    pub fn is_fuel(&self, name: &str) -> bool {
        self.fuels.contains(name)
    }

    pub fn max_durability(&self, name: &str) -> Option<i32> {
        self.durability.get(name).copied()
    }

    pub fn smelting_experience(&self, name: &str) -> f32 {
        self.experience.get(name).copied().unwrap_or(0.0)
    }

    pub fn banks_experience(&self, block_id: i32) -> bool {
        self.banks_experience.contains(&block_id)
    }

    pub fn instrument(&self, block_id: i32) -> i32 {
        self.instruments.get(&block_id).copied().unwrap_or(0)
    }

    pub fn inventory(&self, block_id: i32) -> Option<InventoryComponent> {
        self.inventories.get(&block_id).copied()
    }

    pub fn block_entity(&self, block_id: i32) -> Option<BlockEntityComponent> {
        self.entities.get(&block_id).copied()
    }

    pub fn mobility(&self, block_id: i32) -> MoveableComponent {
        self.mobilities.get(&block_id).copied().unwrap_or(DEFAULT_MOBILITY)
    }

    pub fn emits(&self, block_id: i32) -> bool {
        !matches!(
            self.components.get(&block_id),
            None | Some(
                Component::Lamp { .. }
                    | Component::Door(_)
                    | Component::Trapdoor(_)
                    | Component::Gate(_)
                    | Component::Bulb(_)
                    | Component::PistonArm(_)
                    | Component::NoteBlock
                    | Component::Jukebox
                    | Component::Moving
                    | Component::Tnt
                    | Component::Bell(_)
                    | Component::Tripwire(_)
                    | Component::Hopper(_)
                    | Component::Dropper(_)
                    | Component::Dispenser(_)
            )
        )
    }

    pub fn topology(&self, block_id: i32) -> Topology {
        let shape = match self.components.get(&block_id) {
            None | Some(Component::Lamp { .. }) => Shape::Inert,
            Some(Component::Wire(_)) => Shape::Wire,
            Some(Component::Repeater(repeater)) => Shape::Facing(1, repeater.input),
            Some(Component::Observer(observer)) => Shape::Facing(2, observer.facing),
            Some(_) => Shape::Device,
        };
        Topology {
            conducts: self.conductors.contains(&block_id),
            shape,
        }
    }

    pub fn with_flag(&self, block_id: i32, state: &'static str, current: bool, wanted: bool) -> Option<i32> {
        if current == wanted { Some(block_id) } else { self.flipped(block_id, state) }
    }

    pub fn air(&self) -> i32 {
        self.air
    }

    pub fn component(&self, block_id: i32) -> Option<Component> {
        self.components.get(&block_id).copied()
    }

    pub fn id_of(&self, component: Component) -> Option<i32> {
        self.ids.get(&component).copied()
    }

    pub fn id_like(&self, component: Component, previous: Option<i32>) -> Option<i32> {
        let identifier = previous.and_then(|block| self.permutations.get(&block)).map(|permutation| permutation.get_identifier());
        identifier
            .and_then(|identifier| {
                self.variants
                    .get(&component)?
                    .iter()
                    .copied()
                    .find(|block| self.permutations.get(block).is_some_and(|permutation| permutation.get_identifier() == identifier))
            })
            .or_else(|| self.id_of(component))
    }

    pub fn is_conductor(&self, block_id: i32) -> bool {
        self.conductors.contains(&block_id)
    }

    pub fn supports(&self, block_id: i32, face: BlockFace) -> bool {
        match self.supports.get(&block_id) {
            Some(SupportFaces::All) => true,
            Some(SupportFaces::Top) => face == BlockFace::Up,
            Some(SupportFaces::None) | None => self.is_conductor(block_id),
        }
    }

    pub fn len(&self) -> usize {
        self.components.len()
    }

    pub fn is_empty(&self) -> bool {
        self.components.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::block::block_id;
    use crate::redstone::component::{Connection, Wire};

    fn registry() -> BlockRegistry {
        let mut registry = BlockRegistry::new();
        registry.register_all(crate::block::r#impl::DEFINITIONS.iter().copied());
        registry
    }

    #[test]
    fn every_wire_state_round_trips() {
        let registry = registry();
        let table = RedstoneBlocks::from_registry(&registry);
        for power in 0..=15u8 {
            for mask in 0..81u32 {
                let mut connections = [Connection::None; 4];
                for (slot, connection) in connections.iter_mut().enumerate() {
                    *connection = [Connection::None, Connection::Side, Connection::Up][(mask / 3u32.pow(slot as u32) % 3) as usize];
                }
                let wire = Component::Wire(Wire { power, connections });
                let block_id = table.id_of(wire).expect("every wire state has a block");
                assert_eq!(table.component(block_id), Some(wire));
            }
        }
    }

    #[test]
    fn plain_solid_blocks_conduct_and_glass_or_slabs_do_not() {
        let registry = registry();
        let table = RedstoneBlocks::from_registry(&registry);
        let id = |identifier: &str| registry.get_block_id(identifier).unwrap();
        assert!(table.is_conductor(id(block_id::STONE)));
        assert!(table.is_conductor(id(block_id::DIRT)));
        assert!(!table.is_conductor(id(block_id::AIR)));
        assert!(!table.is_conductor(id(block_id::REDSTONE_WIRE)));
        assert!(!table.is_conductor(id(block_id::GLASS)));
    }

    #[test]
    fn component_blocks_are_recognised_by_identifier() {
        let registry = registry();
        let table = RedstoneBlocks::from_registry(&registry);
        let id = |identifier: &str| registry.get_block_id(identifier).unwrap();
        assert_eq!(table.component(id(block_id::REDSTONE_BLOCK)), Some(Component::Block));
        assert!(matches!(table.component(id(block_id::LEVER)), Some(Component::Lever(_))));
        assert!(matches!(table.component(id(block_id::STONE_BUTTON)), Some(Component::Button(_))));
        assert!(matches!(table.component(id(block_id::UNPOWERED_REPEATER)), Some(Component::Repeater(_))));
        assert!(table.component(id(block_id::STONE)).is_none());
    }

    #[test]
    fn a_torch_in_its_default_state_is_a_floor_torch_and_never_the_written_variant() {
        let registry = registry();
        let table = RedstoneBlocks::from_registry(&registry);
        let id = |identifier: &str| registry.get_block_id(identifier).unwrap();
        let floor = crate::redstone::component::Torch {
            lit: true,
            mount: crate::core::math::enums::block_face::BlockFace::Down,
        };
        assert_eq!(table.component(id(block_id::REDSTONE_TORCH)), Some(Component::Torch(floor)));
        let written = table.id_of(Component::Torch(floor)).unwrap();
        assert_ne!(written, id(block_id::REDSTONE_TORCH));
        assert_eq!(table.component(written), Some(Component::Torch(floor)));
    }
}
