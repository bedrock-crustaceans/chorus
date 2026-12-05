pub mod sync;

use bevy_ecs::prelude::Component;
use std::ops::{BitOr, BitOrAssign};

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct InputLocks(u32);

impl InputLocks {
    pub const NONE: Self = Self(0);
    pub const CAMERA: Self = Self(1 << 1);
    pub const MOVEMENT: Self = Self(1 << 2);
    pub const LATERAL_MOVEMENT: Self = Self(1 << 4);
    pub const SNEAK: Self = Self(1 << 5);
    pub const JUMP: Self = Self(1 << 6);
    pub const MOUNT: Self = Self(1 << 7);
    pub const DISMOUNT: Self = Self(1 << 8);
    pub const MOVE_FORWARD: Self = Self(1 << 9);
    pub const MOVE_BACKWARD: Self = Self(1 << 10);
    pub const MOVE_LEFT: Self = Self(1 << 11);
    pub const MOVE_RIGHT: Self = Self(1 << 12);
    pub const ALL_MOVEMENT: Self = Self(Self::MOVEMENT.0 | Self::LATERAL_MOVEMENT.0 | Self::MOVE_FORWARD.0 | Self::MOVE_BACKWARD.0 | Self::MOVE_LEFT.0 | Self::MOVE_RIGHT.0);

    pub const fn from_bits(bits: u32) -> Self {
        Self(bits)
    }

    pub const fn bits(self) -> u32 {
        self.0
    }

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn lock(&mut self, locks: Self) {
        self.0 |= locks.0;
    }

    pub fn unlock(&mut self, locks: Self) {
        self.0 &= !locks.0;
    }
}

impl BitOr for InputLocks {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl BitOrAssign for InputLocks {
    fn bitor_assign(&mut self, other: Self) {
        self.lock(other);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walking_locks_leave_the_camera_and_jumping_free() {
        for flag in [
            InputLocks::MOVEMENT,
            InputLocks::LATERAL_MOVEMENT,
            InputLocks::MOVE_FORWARD,
            InputLocks::MOVE_BACKWARD,
            InputLocks::MOVE_LEFT,
            InputLocks::MOVE_RIGHT,
        ] {
            assert!(InputLocks::ALL_MOVEMENT.contains(flag));
        }
        assert!(!InputLocks::ALL_MOVEMENT.contains(InputLocks::CAMERA));
        assert!(!InputLocks::ALL_MOVEMENT.contains(InputLocks::JUMP));
    }

    #[test]
    fn unlocking_keeps_the_other_locks() {
        let mut locks = InputLocks::MOVEMENT | InputLocks::JUMP;
        locks.unlock(InputLocks::JUMP);
        assert_eq!(locks, InputLocks::MOVEMENT);
        locks.unlock(InputLocks::MOVEMENT);
        assert!(locks.is_empty());
    }
}
