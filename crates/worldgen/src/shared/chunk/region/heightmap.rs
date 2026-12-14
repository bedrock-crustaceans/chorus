use super::{Region, SPAN};
use crate::shared::blocks::{BlockId, Blocks};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Heightmap {
    WorldSurface,
    WorldSurfaceWg,
    AboveTopSolid,
    Precipitation,
}

impl Heightmap {
    pub(super) const TRACKED: [Heightmap; 3] = [Self::WorldSurface, Self::AboveTopSolid, Self::Precipitation];

    pub(super) fn index(self) -> usize {
        match self {
            Self::WorldSurface | Self::WorldSurfaceWg => 0,
            Self::AboveTopSolid => 1,
            Self::Precipitation => 2,
        }
    }

    pub(super) fn matches(self, blocks: &Blocks, block: BlockId) -> bool {
        let entry = blocks.entry(block);
        match self {
            Self::WorldSurface | Self::WorldSurfaceWg => entry.dampens_light,
            Self::Precipitation => !entry.porous,
            Self::AboveTopSolid => blocks.is_top_solid(block),
        }
    }
}

impl Region<'_> {
    pub(super) fn column_index(&self, x: i32, z: i32) -> usize {
        let (rx, rz) = (x - (self.owner_x << 4) + 16, z - (self.owner_z << 4) + 16);
        (rx.clamp(0, SPAN as i32 - 1) as usize) * SPAN + rz.clamp(0, SPAN as i32 - 1) as usize
    }

    pub fn highest_block(&mut self, x: i32, z: i32) -> Option<i32> {
        let slot = self.slot(x, z)?;
        if let Some(top) = self.highest[slot] {
            return Some(top);
        }
        let (cx, cz) = ((x >> 4) << 4, (z >> 4) << 4);
        let built = (0..16)
            .flat_map(|lx| (0..16).map(move |lz| (lx, lz)))
            .filter_map(|(lx, lz)| self.chunks[slot].worldgen_height(lx, lz))
            .max()
            .unwrap_or(self.min_y());
        let mut top = built;
        for lx in 0..16 {
            for lz in 0..16 {
                top = top.max(self.height(Heightmap::WorldSurface, cx + lx, cz + lz) - 1);
            }
        }
        self.highest[slot] = Some(top);
        Some(top)
    }

    pub fn height(&mut self, kind: Heightmap, x: i32, z: i32) -> i32 {
        let Some(slot) = self.slot(x, z) else { return self.min_y() };
        if let (Heightmap::WorldSurfaceWg, Some(height)) = (kind, self.chunks[slot].worldgen_height(x & 15, z & 15)) {
            return height;
        }
        let index = kind.index() * SPAN * SPAN + self.column_index(x, z);
        if let Some(height) = self.heights[index] {
            return height;
        }
        let chunk = &self.chunks[slot];
        let (lx, lz) = (x & 15, z & 15);
        let mut y = chunk.top(lx, lz) - 1;
        let height = loop {
            if y < self.min_y() {
                break self.min_y();
            }
            if kind.matches(self.blocks, chunk.get(lx, y, lz)) {
                break y + 1;
            }
            y -= 1;
        };
        self.heights[index] = Some(height);
        height
    }
}
