use crate::shared::blocks::{BlockId, Blocks};
use chorus_block::tick::Liquid;
use chorus_block::tick::vanilla::liquid as vanilla_liquid;

pub struct Kinds {
    liquid: Vec<Option<Liquid>>,
    named_liquid: Vec<bool>,
}

impl Kinds {
    pub fn new(blocks: &Blocks) -> Self {
        let entries = blocks.entries();
        let water_flow = entries
            .iter()
            .filter_map(|entry| entry.fluid.as_ref())
            .find(|liquid| liquid.flow.liquid == vanilla_liquid::WATER)
            .map(|liquid| liquid.flow.clone());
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
                water_flow.clone().map(|flow| Liquid { depth: 0, flow })
            } else {
                None
            };
            kinds.liquid.push(liquid);
            kinds.named_liquid.push(named);
        }
        kinds
    }

    pub fn liquid(&self, block: BlockId) -> Option<&Liquid> {
        self.liquid.get(block as usize).and_then(Option::as_ref)
    }

    pub fn is_named_water(&self, block: BlockId) -> bool {
        self.named_liquid.get(block as usize).copied().unwrap_or(false) && self.liquid(block).is_some_and(|liquid| liquid.flow.liquid == vanilla_liquid::WATER)
    }

    pub fn is_water_source_block(&self, block: BlockId) -> bool {
        self.is_named_water(block) && self.liquid(block).is_some_and(|liquid| liquid.depth == 0)
    }
}
