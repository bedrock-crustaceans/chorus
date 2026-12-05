#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(pub i32);

impl BlockId {
    pub const fn raw(self) -> i32 {
        self.0
    }
}

impl From<i32> for BlockId {
    fn from(raw: i32) -> Self {
        Self(raw)
    }
}

impl From<BlockId> for i32 {
    fn from(id: BlockId) -> Self {
        id.0
    }
}

pub const AIR: &str = "minecraft:air";
