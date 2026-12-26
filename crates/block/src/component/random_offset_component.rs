use crate::component::block_component::BlockComponent;
use glam::{IVec3, Vec3};

const STEPS: u32 = 16;
const UNIT: f32 = 1.0 / (1 << 24) as f32;
const GOLDEN_RATIO: u64 = 0x9e37_79b9_7f4a_7c15;
const SILVER_RATIO: u64 = 0x6a09_e667_f3bc_c909;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RandomOffsetComponent {
    pub reach: Vec3,
}

impl BlockComponent for RandomOffsetComponent {}

impl RandomOffsetComponent {
    pub const fn horizontal(reach: f32) -> RandomOffsetComponent {
        Self { reach: Vec3::new(reach, 0.0, reach) }
    }

    pub fn offset(&self, position: IVec3) -> Vec3 {
        let mut random = ColumnRandom::new(position);
        let x = stepped(self.reach.x, random.next_unit());
        let y = stepped(self.reach.y, random.next_unit());
        let z = stepped(self.reach.z, random.next_unit());
        Vec3::new(x, y, z)
    }
}

fn stepped(reach: f32, unit: f32) -> f32 {
    -reach + (unit * STEPS as f32).floor() * (2.0 * reach / (STEPS - 1) as f32)
}

struct ColumnRandom {
    low: u64,
    high: u64,
}

impl ColumnRandom {
    fn new(position: IVec3) -> Self {
        let hash = (position.z as i64).wrapping_mul(0x6eb_fff5) ^ (position.x as i64).wrapping_mul(0x2f_c20f);
        let hash = hash.wrapping_mul(hash.wrapping_mul(0x285_b825).wrapping_add(11));
        let seed = (hash >> 16) as i32 as i64 as u64 ^ SILVER_RATIO;
        Self {
            low: mix(seed),
            high: mix(seed.wrapping_add(GOLDEN_RATIO)),
        }
    }

    fn next_unit(&mut self) -> f32 {
        let bits = self.low.wrapping_add(self.high).rotate_left(17).wrapping_add(self.low);
        let mixed = self.high ^ self.low;
        self.low = self.low.rotate_left(49) ^ mixed ^ (mixed << 21);
        self.high = mixed.rotate_left(28);
        (bits >> 40) as f32 * UNIT
    }
}

fn mix(value: u64) -> u64 {
    let value = (value ^ (value >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let value = (value ^ (value >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    value ^ (value >> 31)
}
