use glam::{IVec3, Vec3};
use std::ops::{Add, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockPos {
    pub x: i32,
    pub y: i32,
    pub z: i32,
}

impl BlockPos {
    pub const ZERO: Self = Self::new(0, 0, 0);

    pub const fn new(x: i32, y: i32, z: i32) -> Self {
        Self { x, y, z }
    }

    pub const fn as_ivec3(self) -> IVec3 {
        IVec3::new(self.x, self.y, self.z)
    }

    pub fn as_vec3(self) -> Vec3 {
        self.as_ivec3().as_vec3()
    }

    pub fn containing(point: Vec3) -> Self {
        point.floor().as_ivec3().into()
    }

    pub fn offset(self, delta: IVec3) -> Self {
        self + delta
    }

    pub const fn chunk(self) -> (i32, i32) {
        (self.x >> 4, self.z >> 4)
    }
}

impl From<IVec3> for BlockPos {
    fn from(value: IVec3) -> Self {
        Self::new(value.x, value.y, value.z)
    }
}

impl From<BlockPos> for IVec3 {
    fn from(value: BlockPos) -> Self {
        value.as_ivec3()
    }
}

impl Add<IVec3> for BlockPos {
    type Output = Self;

    fn add(self, rhs: IVec3) -> Self {
        Self::new(self.x + rhs.x, self.y + rhs.y, self.z + rhs.z)
    }
}

impl Sub<IVec3> for BlockPos {
    type Output = Self;

    fn sub(self, rhs: IVec3) -> Self {
        Self::new(self.x - rhs.x, self.y - rhs.y, self.z - rhs.z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_to_and_from_ivec3_and_offsets() {
        let pos = BlockPos::new(1, -2, 3);
        assert_eq!(IVec3::from(pos), IVec3::new(1, -2, 3));
        assert_eq!(BlockPos::from(IVec3::new(1, -2, 3)), pos);
        assert_eq!(pos + IVec3::Y, BlockPos::new(1, -1, 3));
        assert_eq!(pos.offset(IVec3::NEG_X), BlockPos::new(0, -2, 3));
        assert_eq!(BlockPos::containing(Vec3::new(-0.5, 64.9, 15.99)), BlockPos::new(-1, 64, 15));
        assert_eq!(BlockPos::new(-1, 0, 17).chunk(), (-1, 1));
    }
}
