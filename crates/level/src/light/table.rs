use chorus_block::BlockId;
use chorus_block::block_registry::BlockRegistry;
use rustc_hash::FxHashMap;

pub const MAX_LIGHT: u8 = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LightProps {
    pub dampening: u8,
    pub emission: u8,
}

impl LightProps {
    pub const OPAQUE: Self = Self { dampening: MAX_LIGHT, emission: 0 };
    pub const CLEAR: Self = Self { dampening: 0, emission: 0 };
}

#[derive(Clone, Debug, Default)]
pub struct LightTable {
    props: FxHashMap<i32, LightProps>,
}

impl LightTable {
    pub fn from_registry(registry: &BlockRegistry) -> Self {
        let clamp = |value: i32| value.clamp(0, i32::from(MAX_LIGHT)) as u8;
        let props = registry
            .permutations()
            .map(|permutation| permutation.get_hash())
            .map(|hash| {
                let props = LightProps {
                    dampening: clamp(registry.light_dampening(BlockId(hash))),
                    emission: clamp(registry.light_emission(BlockId(hash))),
                };
                (hash, props)
            })
            .collect();
        Self { props }
    }

    pub fn get(&self, block: i32) -> LightProps {
        self.props.get(&block).copied().unwrap_or(LightProps::OPAQUE)
    }

    pub fn insert(&mut self, block: i32, props: LightProps) {
        self.props.insert(block, props);
    }

    pub fn combined(&self, primary: i32, extra: i32) -> LightProps {
        let (primary, extra) = (self.get(primary), self.get(extra));
        LightProps {
            dampening: primary.dampening.max(extra.dampening),
            emission: primary.emission.max(extra.emission),
        }
    }
}
