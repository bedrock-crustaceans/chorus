use chorus_block::block_id::{AIR, BUBBLE_COLUMN, COBBLESTONE, FLOWING_LAVA, FLOWING_WATER, LAVA, MAGMA, OBSIDIAN, STONE, WATER};
use chorus_block::block_registry::BlockRegistry;
use chorus_block::component::fluid_component::{FluidComponent, FluidType};
use chorus_block::component::liquid_detection_component::{LiquidDetectionComponent, LiquidTouch, LiquidType};
use chorus_block::component::solid_component::SolidComponent;
use chorus_block::state::block_state::BlockState;

use super::{CellRules, DEPTHS, FluidBlocks, FluidRules, Liquid, LiquidMotion};

const LIQUID_DEPTH_STATE: &str = "liquid_depth";

impl FluidRules {
    pub fn from_registry(registry: &BlockRegistry) -> Option<Self> {
        let id = |identifier: &str| registry.get_block_id(identifier);
        let table = |still: &str, flowing: &str| -> Option<[i32; DEPTHS]> {
            let mut blocks = [0; DEPTHS];
            for (depth, slot) in blocks.iter_mut().enumerate() {
                let identifier = if depth == 0 { still } else { flowing };
                *slot = registry.get_block_id_with_states(identifier, &[(LIQUID_DEPTH_STATE, BlockState::Int(depth as i32))])?;
            }
            Some(blocks)
        };
        let blocks = FluidBlocks {
            air: id(AIR)?,
            stone: id(STONE)?,
            obsidian: id(OBSIDIAN)?,
            cobblestone: id(COBBLESTONE)?,
            bubble_column: id(BUBBLE_COLUMN)?,
            water: table(WATER, FLOWING_WATER)?,
            lava: table(LAVA, FLOWING_LAVA)?,
            water_motion: LiquidMotion::WATER,
            lava_motion: LiquidMotion::LAVA,
        };
        let magma = id(MAGMA);
        let mut cells = rustc_hash::FxHashMap::default();
        for permutation in registry.permutations() {
            let block = permutation.get_hash();
            let liquid = registry.component::<FluidComponent>(block).map(|fluid| {
                let depth = match permutation.get_state_value(LIQUID_DEPTH_STATE) {
                    Some(BlockState::Int(depth)) => (*depth).clamp(0, 15) as u8,
                    _ => 0,
                };
                Liquid {
                    lava: fluid.kind == FluidType::Lava,
                    depth,
                }
            });
            let detection = registry.component::<LiquidDetectionComponent>(block);
            let stops = |liquid| liquid_blocks(detection, liquid);
            cells.insert(
                block,
                CellRules {
                    liquid,
                    waterlogged: false,
                    stops_water: liquid.is_none() && stops(LiquidType::Water),
                    stops_lava: liquid.is_none() && stops(LiquidType::Lava),
                    solid: registry.component::<SolidComponent>(block).is_none_or(|solid| solid.solid),
                    water_source: liquid == Some(Liquid { lava: false, depth: 0 }),
                    magma: Some(block) == magma,
                },
            );
        }
        Some(Self::new(blocks, cells))
    }
}

fn liquid_blocks(detection: Option<&LiquidDetectionComponent>, liquid: LiquidType) -> bool {
    detection.is_none_or(|rules| rules.touches(liquid) == LiquidTouch::Blocking)
}
