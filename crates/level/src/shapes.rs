use crate::generator::dimension::Dimension;
use chorus_block::block_registry::BlockRegistry;
use chorus_block::shape;
use glam::IVec3;

impl Dimension {
    pub fn recompute_shapes(&mut self, registry: &BlockRegistry, min: IVec3, max: IVec3) -> usize {
        let mut updates = Vec::new();
        for y in min.y..=max.y {
            for z in min.z..=max.z {
                for x in min.x..=max.x {
                    let position = IVec3::new(x, y, z);
                    let Some(block) = self.get_block(position.into(), 0) else {
                        continue;
                    };
                    if !shape::derives_shape(registry, block) {
                        continue;
                    }
                    let reshaped = shape::resolve(registry, block, position, |cell| self.get_block(cell.into(), 0));
                    if reshaped != block {
                        updates.push((position, reshaped));
                    }
                }
            }
        }
        updates.into_iter().filter(|(position, block)| self.set_block((*position).into(), 0, *block)).count()
    }
}
