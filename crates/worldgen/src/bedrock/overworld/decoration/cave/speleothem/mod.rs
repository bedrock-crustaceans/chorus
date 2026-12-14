mod cluster;
mod large;

pub use cluster::Config;

use super::super::world::read;
use super::support::{is_lava, is_open_or_wet, is_water_source};
use super::{BlockSet, CaveDraw};
use crate::shared::blocks::{BlockId, BlockTable, flag, state, text};
use crate::shared::chunk::region::Region;
use crate::shared::survival::Direction;
use crate::shared::tags::Tag;
use chorus_block::state::common::{ATTACHED_BIT, DRIPSTONE_THICKNESS, HANGING};
use chorus_vanilla_data::block_id::*;
use glam::IVec3;

const THICKNESSES: [&str; 5] = ["tip", "frustum", "middle", "base", "merge"];
const THICKNESS_TIP: usize = 0;
const THICKNESS_FRUSTUM: usize = 1;
const THICKNESS_MIDDLE: usize = 2;
const THICKNESS_BASE: usize = 3;
const THICKNESS_MERGE: usize = 4;
const DRIPSTONE_REPLACEABLE: [&str; 5] = [DIRT, COARSE_DIRT, STONE, TUFF, DEEPSLATE];
const ICICLE_REPLACEABLE: [&str; 1] = [PACKED_ICE];
const LARGE_ICICLE_REPLACEABLE: [&str; 4] = [CALCITE, STONE, DEEPSLATE, PACKED_ICE];
const SPELEOTHEMS: [&str; 3] = [POINTED_DRIPSTONE, SULFUR_SPIKE, ICICLE];
const FACE_SKIP_CHANCE: f32 = 0.3;
const TALL_CHANCE: f32 = 0.2;
const FACE_COUNT: i32 = 6;

#[derive(Debug)]
pub struct Family {
    base: BlockId,
    spike_kinds: Vec<u16>,
    spikes: [[BlockId; 5]; 2],
    anchors: Option<[[BlockId; 5]; 2]>,
    replaceable: BlockSet,
}

impl Family {
    fn new(table: &mut BlockTable, base: &'static str, spike: &'static str, replaceable: &[&'static str], recognised: &[&'static str], anchored: bool) -> Self {
        let build = |table: &mut BlockTable, attached: Option<bool>| {
            [false, true].map(|hanging| {
                THICKNESSES.map(|thickness| {
                    let mut states = vec![state(&HANGING, flag(hanging)), state(&DRIPSTONE_THICKNESS, text(thickness))];
                    if let Some(attached) = attached {
                        states.push(state(&ATTACHED_BIT, flag(attached)));
                    }
                    let block = table.get(spike, &states);
                    table.flooded(block);
                    block
                })
            })
        };
        let spikes = build(table, anchored.then_some(false));
        let anchors = anchored.then(|| build(table, Some(true)));
        let spike_kinds = recognised.iter().map(|name| table.kind(*name)).collect();
        Self {
            base: table.name(base),
            spike_kinds,
            spikes,
            anchors,
            replaceable: BlockSet::from_names(table, replaceable),
        }
    }

    pub fn dripstone(table: &mut BlockTable) -> Self {
        Self::new(table, DRIPSTONE_BLOCK, POINTED_DRIPSTONE, &DRIPSTONE_REPLACEABLE, &[POINTED_DRIPSTONE], false)
    }

    pub fn sulfur(table: &mut BlockTable) -> Self {
        Self::new(table, SULFUR, SULFUR_SPIKE, Tag::SulfurSpikeReplaceableBlocks.members(), &[SULFUR_SPIKE], false)
    }

    pub fn icicle(table: &mut BlockTable) -> Self {
        Self::new(table, PACKED_ICE, ICICLE, &ICICLE_REPLACEABLE, &SPELEOTHEMS, true)
    }

    pub fn large_icicle(table: &mut BlockTable) -> Self {
        Self::new(table, PACKED_ICE, ICICLE, &LARGE_ICICLE_REPLACEABLE, &SPELEOTHEMS, true)
    }

    fn is_base(&self, region: &Region, pos: IVec3) -> bool {
        let block = read(region, pos);
        self.replaceable.contains(region.blocks, block) || block == self.base
    }

    fn is_spike(&self, region: &Region, block: BlockId) -> bool {
        self.spike_kinds.iter().any(|&kind| region.blocks.is_kind(block, kind))
    }

    fn replace(&self, region: &mut Region, pos: IVec3) -> bool {
        let fits = self.replaceable.contains(region.blocks, read(region, pos));
        if fits {
            region.set(pos, self.base);
        }
        fits
    }

    fn grow(&self, region: &mut Region, origin: IVec3, up: bool, height: i32, merge: bool) {
        let direction = if up { Direction::Up } else { Direction::Down };
        for index in 0..height.max(0) {
            let pos = origin + direction.offset() * index;
            let block = read(region, pos);
            if !is_open_or_wet(region.blocks, block) || is_lava(region.blocks, block) {
                return;
            }
            let thickness = match height - index {
                1 if merge => THICKNESS_MERGE,
                1 => THICKNESS_TIP,
                2 => THICKNESS_FRUSTUM,
                _ if index == 0 => THICKNESS_BASE,
                _ => THICKNESS_MIDDLE,
            };
            let table = match &self.anchors {
                Some(anchors) if index == 0 => anchors,
                _ => &self.spikes,
            };
            let spike = table[usize::from(!up)][thickness];
            let spike = if is_water_source(region.blocks, block) { region.blocks.flooded(spike) } else { spike };
            region.set(pos, spike);
        }
    }

    pub fn place_pointed<D: CaveDraw>(&self, region: &mut Region, random: &mut D, at: IVec3) -> bool {
        let below = self.is_base(region, at - IVec3::Y);
        let above = self.is_base(region, at + IVec3::Y);
        let up = match (below, above) {
            (true, true) => random.boolean(),
            (true, false) => true,
            (false, true) => false,
            (false, false) => return false,
        };
        let root = at + if up { IVec3::NEG_Y } else { IVec3::Y };
        self.replace(region, root);
        for face in Direction::ALL {
            if random.float() < FACE_SKIP_CHANCE {
                continue;
            }
            let near = root + face.offset();
            self.replace(region, near);
            if random.boolean() {
                continue;
            }
            let far = near + Direction::ALL[random.below(FACE_COUNT) as usize].offset();
            self.replace(region, far);
            if random.boolean() {
                continue;
            }
            let farthest = far + Direction::ALL[random.below(FACE_COUNT) as usize].offset();
            self.replace(region, farthest);
        }
        let step = if up { IVec3::Y } else { IVec3::NEG_Y };
        let taller = random.float() < TALL_CHANCE && is_open_or_wet(region.blocks, read(region, at + step));
        self.grow(region, at, up, if taller { 2 } else { 1 }, false);
        true
    }
}

#[derive(Debug)]
pub enum Speleothem {
    Pointed(Family),
    Cluster { family: Family, config: Config },
    Large(Family),
}

impl Speleothem {
    pub fn place<D: CaveDraw>(&self, region: &mut Region, random: &mut D, at: IVec3) -> bool {
        match self {
            Self::Pointed(family) => family.place_pointed(region, random, at),
            Self::Cluster { family, config } => cluster::place(family, region, random, config, at),
            Self::Large(family) => large::place(family, region, random, at),
        }
    }
}
