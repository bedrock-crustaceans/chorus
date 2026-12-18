mod bubbles;
mod dimension;
mod melts;
mod queue;
mod spreads;

pub use bubbles::{ColumnDrag, FeedsBubbleColumn};
pub use dimension::DimensionInfo;
pub use melts::{Melts, ThawsAbove};
pub use queue::{QueuedTick, TickQueue};
pub use spreads::SpreadsOnto;

pub fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut value = *state;
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    value ^ (value >> 31)
}

pub fn random_below(state: &mut u64, bound: u32) -> u32 {
    (((splitmix64(state) >> 32) * bound as u64) >> 32) as u32
}
