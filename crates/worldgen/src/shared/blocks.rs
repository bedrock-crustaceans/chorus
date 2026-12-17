use std::collections::HashMap;

use atomicow::CowArc;
use tracing::debug;

use super::tags::Tag;
use chorus_block::BlockId as RuntimeId;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::component::collision_box_component::CollisionBoxComponent;
use chorus_block::component::gravity_component::GravityComponent;
use chorus_block::component::light_dampening_component::{DEFAULT_LIGHT_DAMPENING, LightDampeningComponent};
use chorus_block::component::liquid_detection_component::{LiquidDetectionComponent, LiquidTouch, LiquidType};
use chorus_block::component::map_color_component::MapColorComponent;
use chorus_block::component::obstacle_component::{Obstacle, ObstacleComponent};
use chorus_block::component::porous_component::PorousComponent;
use chorus_block::component::replaceable_component::ReplaceableComponent;
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::component::support_component::{SupportComponent, SupportFace, SupportFaces, SupportKind};
use chorus_block::component::survival_component::{Rule, SurvivalComponent};
use chorus_block::component::tags_component::TagsComponent;
use chorus_block::component::transparent_component::TransparentComponent;
use chorus_block::orientation::Orientation;
use chorus_block::state::block_state::{BlockState, BlockStateDefinition};
use chorus_block::state::common::{SEA_GRASS_TYPE, UPPER_BLOCK_BIT, VINE_DIRECTION_BITS};
use chorus_core::math::Aabb;
use chorus_core::math::enums::block_face::BlockFace;
use chorus_vanilla_data::block_id::*;
use chorus_vanilla_data::tick::liquid as vanilla_liquid;
use glam::{IVec3, Vec3};

pub type BlockId = u16;

pub const COMPASS: [&str; 4] = ["north", "east", "south", "west"];

pub const AIR: BlockId = 0;

pub type State = (CowArc<'static, str>, BlockState);

pub fn key(definition: &BlockStateDefinition) -> CowArc<'static, str> {
    definition.identifier().clone()
}

pub fn state(definition: &BlockStateDefinition, value: BlockState) -> State {
    (key(definition), value)
}

pub fn flag(value: bool) -> BlockState {
    BlockState::Bool(value)
}

pub fn int(value: i32) -> BlockState {
    BlockState::Int(value)
}

pub fn text(value: &'static str) -> BlockState {
    BlockState::Enum(CowArc::Static(value))
}

pub struct Entry {
    pub kind: u16,
    pub runtime: i32,
    pub canonical: bool,
    pub name: CowArc<'static, str>,
    pub states: Vec<State>,
    tags: u128,
    pub block_tags: Vec<CowArc<'static, str>>,
    pub solid: bool,
    pub obstacle: Obstacle,
    pub dampens_light: bool,
    pub porous: bool,
    pub transparent: bool,
    pub vine_support: bool,
    pub face_support: SupportFaces,
    pub support_kinds: CowArc<'static, [(SupportKind, SupportFaces)]>,
    pub collision_cube: bool,
    pub top_centre: bool,
    pub holds_snow: bool,
    pub falls: bool,
    pub replaceable: bool,
    pub liquid: bool,
    pub fluid: Option<(LiquidType, u8)>,
    pub waterloggable: bool,
    pub water_touch: LiquidTouch,
    pub lava_touch: LiquidTouch,
    pub flooded: bool,
    pub upper: Option<bool>,
    pub survival: Option<Rule>,
    pub map_color: (u8, u8, u8, u8),
    flooded_id: BlockId,
    variants: Vec<(CowArc<'static, str>, BlockState, BlockId)>,
}

fn upper_half(states: &[State]) -> Option<bool> {
    states.iter().find_map(|(name, value)| match value {
        BlockState::Bool(upper) if *name == key(&UPPER_BLOCK_BIT) => Some(*upper),
        BlockState::Enum(kind) if *name == key(&SEA_GRASS_TYPE) => match kind.as_ref() {
            "double_top" => Some(true),
            "double_bot" => Some(false),
            _ => None,
        },
        _ => None,
    })
}

pub struct BlockTable<'a> {
    registry: &'a BlockRegistry,
    entries: Vec<Entry>,
    index: HashMap<String, BlockId>,
    kinds: HashMap<CowArc<'static, str>, u16>,
}

pub struct Blocks {
    entries: Vec<Entry>,
}

fn index_key(name: &str, states: &[State], flooded: bool) -> String {
    let mut sorted: Vec<_> = states.iter().map(|(k, v)| format!("{k}={v:?}")).collect();
    sorted.sort();
    format!("{name}[{}]{}", sorted.join(","), if flooded { "~" } else { "" })
}

fn without<'e>(states: &[&'e State], skip: usize) -> Vec<(&'e str, &'e BlockState)> {
    states.iter().enumerate().filter(|(i, _)| *i != skip).map(|(_, state)| (state.0.as_ref(), &state.1)).collect()
}

type Variant = (CowArc<'static, str>, BlockState, BlockId);

fn keyed_variants(entries: &[Entry], members: &[usize]) -> Vec<Vec<Variant>> {
    let sorted: Vec<Vec<&State>> = members
        .iter()
        .map(|&id| {
            let mut states: Vec<&State> = entries[id].states.iter().collect();
            states.sort_by(|a, b| a.0.as_ref().cmp(b.0.as_ref()));
            states
        })
        .collect();
    let mut neighbours: HashMap<Vec<(&str, &BlockState)>, Vec<(usize, usize)>> = HashMap::new();
    for (member, states) in sorted.iter().enumerate() {
        for skip in 0..states.len() {
            neighbours.entry(without(states, skip)).or_default().push((member, skip));
        }
    }
    sorted
        .iter()
        .enumerate()
        .map(|(from, states)| {
            let mut found: Vec<(usize, usize)> = Vec::new();
            let full = without(states, usize::MAX);
            if let Some(extended) = neighbours.get(&full) {
                found.extend(extended.iter().copied());
            }
            for skip in 0..states.len() {
                let Some(siblings) = neighbours.get(&without(states, skip)) else { continue };
                for &(to, at) in siblings {
                    if to != from && sorted[to][at].0 == states[skip].0 && sorted[to][at].1 != states[skip].1 {
                        found.push((to, at));
                    }
                }
            }
            found.sort_by_key(|&(to, _)| to);
            found
                .into_iter()
                .map(|(to, at)| {
                    let (k, v) = sorted[to][at];
                    (k.clone(), v.clone(), members[to] as BlockId)
                })
                .collect()
        })
        .collect()
}

impl<'a> BlockTable<'a> {
    pub fn registry(&self) -> &'a BlockRegistry {
        self.registry
    }

    pub fn new(registry: &'a BlockRegistry) -> Self {
        let mut table = Self {
            registry,
            entries: Vec::new(),
            index: HashMap::new(),
            kinds: HashMap::new(),
        };
        table.name(chorus_vanilla_data::block_id::AIR);
        table
    }

    pub fn registered(&self) -> &[Entry] {
        &self.entries
    }

    pub fn name(&mut self, name: impl Into<CowArc<'static, str>>) -> BlockId {
        self.get(name, &[])
    }

    pub fn get(&mut self, name: impl Into<CowArc<'static, str>>, states: &[State]) -> BlockId {
        self.register(name, states, false)
    }

    pub fn get_flooded(&mut self, name: impl Into<CowArc<'static, str>>, states: &[State]) -> BlockId {
        let id = self.get(name, states);
        self.flooded(id)
    }

    pub fn is_collision_cube(&self, id: BlockId) -> bool {
        self.entries[id as usize].collision_cube
    }

    pub fn is_waterloggable(&self, id: BlockId) -> bool {
        self.entries[id as usize].waterloggable
    }

    pub fn flooded(&mut self, id: BlockId) -> BlockId {
        let entry = &self.entries[id as usize];
        let (name, states) = (entry.name.clone(), entry.states.clone());
        self.register(name, &states, true)
    }

    fn register(&mut self, name: impl Into<CowArc<'static, str>>, states: &[State], flooded: bool) -> BlockId {
        let name = name.into();
        let index_key = index_key(&name, states, flooded);
        if let Some(&id) = self.index.get(&index_key) {
            return id;
        }
        let runtime = resolve(self.registry, &name, states);
        let block_tags: Vec<CowArc<'static, str>> = self
            .registry
            .component::<TagsComponent>(RuntimeId(runtime))
            .map(|component| component.tags.to_vec())
            .unwrap_or_default();
        let tags = Tag::ALL
            .iter()
            .enumerate()
            .filter(|(_, tag)| tag.members().iter().any(|member| *member == name.as_ref()) || tag.block_tag().is_some_and(|wanted| block_tags.iter().any(|own| own.as_ref() == wanted)))
            .fold(0u128, |mask, (i, _)| mask | 1 << i);
        let liquid = name.as_ref() == WATER || name.as_ref() == LAVA;
        let next_kind = self.kinds.len() as u16;
        let kind = *self.kinds.entry(name.clone()).or_insert(next_kind);
        let components = self.registry.get_components(RuntimeId(runtime));
        let face_support = chorus_block::support::anchor_faces(self.registry, RuntimeId(runtime));
        let support_kinds = components
            .and_then(|components| components.get::<SupportComponent>())
            .map_or(CowArc::Static(&[][..]), |support| support.kinds.clone());
        let solid = components.is_none_or(|components| components.get::<SolidComponent>().is_none_or(|component| component.solid));
        let dampens_light = components
            .and_then(|components| components.get::<LightDampeningComponent>())
            .map_or(DEFAULT_LIGHT_DAMPENING, |component| component.dampening)
            > 0;
        let porous = components.is_some_and(|components| components.get::<PorousComponent>().is_some());
        let obstacle = components.and_then(|components| components.get::<ObstacleComponent>()).copied().unwrap_or_default().0;
        let map_color = components
            .and_then(|components| components.get::<MapColorComponent>())
            .map(|color| (color.r, color.g, color.b, color.a))
            .unwrap_or((0, 0, 0, 255));
        let touch = |liquid: &LiquidType| {
            components
                .and_then(|components| components.get::<LiquidDetectionComponent>())
                .map_or(LiquidTouch::Blocking, |rules| rules.touches(liquid))
        };
        let vine_support = self.supports_on_every_side(VINE, &VINE_DIRECTION_BITS, RuntimeId(runtime));
        let collision_cube = components.is_none_or(|components| {
            components.get::<SolidComponent>().is_none_or(|component| component.solid)
                && components
                    .get::<CollisionBoxComponent>()
                    .is_none_or(|collision| collision.shape(IVec3::ZERO, None).is_some_and(|shape| shape == Aabb::new(Vec3::ZERO, Vec3::ONE)))
        });
        let transparent = components
            .and_then(|components| components.get::<TransparentComponent>())
            .is_some_and(|component| component.transparent);
        let holds_snow = self.supports_from_below(SNOW_LAYER, RuntimeId(runtime));
        let survival = components.and_then(|components| components.get::<SurvivalComponent>()).map(|survival| survival.rule.clone());
        self.entries.push(Entry {
            kind,
            runtime,
            canonical: false,
            name,
            states: states.to_vec(),
            tags,
            block_tags,
            solid,
            obstacle,
            dampens_light,
            porous,
            transparent,
            vine_support,
            face_support,
            support_kinds,
            collision_cube,
            top_centre: face_support.holds(BlockFace::Up, SupportFace::Inner),
            holds_snow,
            replaceable: components
                .and_then(|components| components.get::<ReplaceableComponent>())
                .is_some_and(|component| component.replaceable),
            falls: components.is_some_and(|components| components.get::<GravityComponent>().is_some()),
            liquid,
            fluid: chorus_block::component::liquid_component::liquid_of(self.registry, RuntimeId(runtime)).map(|found| (found.component.liquid_type.clone(), found.depth)),
            waterloggable: components
                .and_then(|components| components.get::<LiquidDetectionComponent>())
                .is_some_and(|rules| rules.can_contain(&vanilla_liquid::WATER)),
            water_touch: touch(&vanilla_liquid::WATER),
            lava_touch: touch(&vanilla_liquid::LAVA),
            flooded,
            upper: upper_half(states),
            survival,
            flooded_id: 0,
            variants: Vec::new(),
            map_color,
        });
        let id = (self.entries.len() - 1) as BlockId;
        self.index.insert(index_key, id);
        id
    }

    fn supports_from_below(&self, name: &str, anchor: RuntimeId) -> bool {
        let Some(block) = self.registry.get_block_id(name) else {
            return false;
        };
        let air = self.registry.air();
        chorus_block::support::is_supported(self.registry, block, IVec3::ZERO, |at| Some(if at == IVec3::NEG_Y { anchor } else { air }))
    }

    fn supports_on_every_side(&self, name: &str, bits: &BlockStateDefinition, anchor: RuntimeId) -> bool {
        let BlockStateDefinition::Int { max, .. } = bits else {
            return false;
        };
        let Some(block) = self.registry.get_block_id_with_states(name, &[(bits.identifier().as_ref(), BlockState::Int(*max))]) else {
            return false;
        };
        let air = self.registry.air();
        let held = chorus_block::support::held_faces(self.registry, block, IVec3::ZERO, |at| Some(if at.y == 0 && at != IVec3::ZERO { anchor } else { air }));
        held.is_some_and(|(_, held)| held == *max)
    }

    pub fn kind(&mut self, name: impl Into<CowArc<'static, str>>) -> u16 {
        let id = self.name(name);
        self.entries[id as usize].kind
    }

    pub fn finish(mut self) -> Blocks {
        for id in 0..self.entries.len() {
            let entry = &self.entries[id];
            let canonical = self.registry.get_block_id_with_states(entry.name.as_ref(), &as_registry_states(&entry.states)) == Some(RuntimeId(entry.runtime));
            let flooded_key = index_key(entry.name.as_ref(), &entry.states, true);
            self.entries[id].canonical = canonical;
            self.entries[id].flooded_id = self.index.get(&flooded_key).copied().unwrap_or(id as BlockId);
        }
        let mut groups: HashMap<(CowArc<'static, str>, bool), Vec<usize>> = HashMap::new();
        for (id, entry) in self.entries.iter().enumerate() {
            groups.entry((entry.name.clone(), entry.flooded)).or_default().push(id);
        }
        for members in groups.values() {
            let keyed = keyed_variants(&self.entries, members);
            for (&from, variants) in members.iter().zip(keyed) {
                self.entries[from].variants = variants;
            }
        }
        Blocks { entries: self.entries }
    }
}

impl Blocks {
    pub fn is_top_solid(&self, block: BlockId) -> bool {
        let entry = self.entry(block);
        entry.obstacle != Obstacle::Passable && !entry.liquid && !self.is(block, Tag::Leaves)
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    pub fn entry(&self, id: BlockId) -> &Entry {
        &self.entries[id as usize]
    }

    pub fn runtime(&self, id: BlockId) -> i32 {
        self.entries[id as usize].runtime
    }

    pub fn map_color(&self, id: BlockId) -> (u8, u8, u8, u8) {
        self.entries[id as usize].map_color
    }

    pub fn canonical_runtime_ids(&self) -> impl Iterator<Item = (i32, BlockId)> + '_ {
        self.entries.iter().enumerate().filter(|(_, entry)| entry.canonical).map(|(id, entry)| (entry.runtime, id as BlockId))
    }

    pub fn runtime_name(&self, runtime: i32) -> Option<&str> {
        self.entries.iter().find(|entry| entry.runtime == runtime).map(|entry| entry.name.as_ref())
    }

    pub fn holds(&self, anchor: BlockId, face: BlockFace, need: Option<SupportFace>, kind: Option<&SupportKind>) -> bool {
        let entry = &self.entries[anchor as usize];
        chorus_block::support::faces_hold(entry.face_support, &entry.support_kinds, face, need, kind)
    }

    pub fn buildable(&self, block: BlockId) -> bool {
        self.holds(block, BlockFace::Up, Some(SupportFace::All), Some(&chorus_vanilla_data::support_kind::BUILDABLE))
    }

    pub fn facing(&self, id: BlockId, orientation: &Orientation) -> Option<BlockFace> {
        let state = self.entries[id as usize].states.iter().find(|(name, _)| name.as_ref() == orientation.state()).map(|(_, value)| value)?;
        orientation.face_of(state)
    }

    pub fn is(&self, id: BlockId, tag: Tag) -> bool {
        self.entries[id as usize].tags & (1 << tag as u32) != 0
    }

    pub fn has_block_tag(&self, id: BlockId, tag: &str) -> bool {
        self.entries[id as usize].block_tags.iter().any(|own| own.as_ref() == tag)
    }

    pub fn is_air(&self, id: BlockId) -> bool {
        self.is(id, Tag::Air)
    }

    pub fn is_kind(&self, id: BlockId, kind: u16) -> bool {
        self.entries[id as usize].kind == kind
    }

    pub fn same_kind(&self, a: BlockId, b: BlockId) -> bool {
        self.entries[a as usize].kind == self.entries[b as usize].kind
    }

    pub fn name_of(&self, id: BlockId) -> &str {
        self.entries[id as usize].name.as_ref()
    }

    pub fn state(&self, id: BlockId, definition: &BlockStateDefinition) -> Option<&BlockState> {
        let wanted = key(definition);
        self.entries[id as usize].states.iter().find(|(k, _)| *k == wanted).map(|(_, v)| v)
    }

    pub fn flag(&self, id: BlockId, definition: &BlockStateDefinition) -> bool {
        matches!(self.state(id, definition), Some(BlockState::Bool(true)))
    }

    pub fn int(&self, id: BlockId, definition: &BlockStateDefinition) -> Option<i32> {
        match self.state(id, definition) {
            Some(BlockState::Int(value)) => Some(*value),
            _ => None,
        }
    }

    pub fn text(&self, id: BlockId, definition: &BlockStateDefinition) -> Option<&str> {
        match self.state(id, definition) {
            Some(BlockState::Enum(value)) => Some(value.as_ref()),
            _ => None,
        }
    }

    pub fn with(&self, id: BlockId, (wanted, value): State) -> BlockId {
        let entry = &self.entries[id as usize];
        entry.variants.iter().find(|(k, v, _)| *k == wanted && *v == value).map_or(id, |&(_, _, variant)| variant)
    }

    pub fn flooded(&self, id: BlockId) -> BlockId {
        self.entries[id as usize].flooded_id
    }
}

fn as_registry_states(states: &[State]) -> Vec<(&str, BlockState)> {
    states.iter().map(|(key, value)| (key.as_ref(), value.clone())).collect()
}

fn resolve(registry: &BlockRegistry, name: &str, states: &[State]) -> i32 {
    let air = registry.get_block_id(chorus_vanilla_data::block_id::AIR).map_or(0, RuntimeId::raw);
    let Some(default) = registry.get_block_id(name).map(RuntimeId::raw) else {
        debug!("no bedrock block for {name}, using air");
        return air;
    };
    if states.is_empty() {
        return default;
    }
    registry.get_block_id_with_states(name, &as_registry_states(states)).map(RuntimeId::raw).unwrap_or_else(|| {
        debug!("no {name} state matching {states:?}, using its default");
        default
    })
}
