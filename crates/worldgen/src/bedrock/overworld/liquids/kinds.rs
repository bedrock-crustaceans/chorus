use crate::shared::blocks::{BlockId, Blocks};
use chorus_block::component::liquid_detection_component::LiquidType;
use chorus_vanilla_data::tick::liquid as vanilla_liquid;

pub struct Kinds {
    liquid: Vec<Option<(LiquidType, u8)>>,
    named_liquid: Vec<bool>,
}

impl Kinds {
    pub fn new(blocks: &Blocks) -> Self {
        let entries = blocks.entries();
        let has_water = entries.iter().filter_map(|entry| entry.fluid.as_ref()).any(|(liquid, _)| *liquid == vanilla_liquid::WATER);
        let mut kinds = Self {
            liquid: Vec::with_capacity(entries.len()),
            named_liquid: Vec::with_capacity(entries.len()),
        };
        for entry in entries {
            let named = entry.fluid.is_some();
            let waterlogged = entry.flooded && !named;
            let liquid = if named {
                entry.fluid.clone()
            } else if waterlogged {
                has_water.then_some((vanilla_liquid::WATER, 0))
            } else {
                None
            };
            kinds.liquid.push(liquid);
            kinds.named_liquid.push(named);
        }
        kinds
    }

    pub fn liquid(&self, block: BlockId) -> Option<&(LiquidType, u8)> {
        self.liquid.get(block as usize).and_then(Option::as_ref)
    }

    pub fn is_named_water(&self, block: BlockId) -> bool {
        self.named_liquid.get(block as usize).copied().unwrap_or(false) && self.liquid(block).is_some_and(|(liquid, _)| *liquid == vanilla_liquid::WATER)
    }

    pub fn is_water_source_block(&self, block: BlockId) -> bool {
        self.is_named_water(block) && self.liquid(block).is_some_and(|&(_, depth)| depth == 0)
    }
}
