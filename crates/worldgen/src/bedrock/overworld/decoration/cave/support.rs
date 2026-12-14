use super::super::world::read;
use crate::shared::blocks::{BlockId, Blocks};
use crate::shared::chunk::region::Region;
use crate::shared::survival::{Fluid, fluid_at};
use chorus_block::component::support_component::SupportFace;
use chorus_core::math::enums::block_face::BlockFace;
use chorus_vanilla_data::block_id::{LAVA, WATER};
use glam::IVec3;

pub fn is_water_source(blocks: &Blocks, block: BlockId) -> bool {
    blocks.name_of(block) == WATER
}

pub fn is_open(blocks: &Blocks, block: BlockId) -> bool {
    blocks.is_air(block) || is_water_source(blocks, block)
}

pub fn is_wet(blocks: &Blocks, block: BlockId) -> bool {
    fluid_at(blocks, block) == Some(Fluid::Water)
}

pub fn holds_toward(region: &Region, pos: IVec3, toward: IVec3) -> bool {
    BlockFace::ALL
        .into_iter()
        .find(|face| face.offset() == toward)
        .is_some_and(|face| region.blocks.holds(read(region, pos), face, Some(SupportFace::Inner), None))
}

pub fn holds_vine(blocks: &Blocks, block: BlockId) -> bool {
    blocks.entry(block).vine_support
}

pub fn is_lava(blocks: &Blocks, block: BlockId) -> bool {
    blocks.name_of(block) == LAVA
}

pub fn is_open_or_wet(blocks: &Blocks, block: BlockId) -> bool {
    blocks.is_air(block) || is_wet(blocks, block)
}
