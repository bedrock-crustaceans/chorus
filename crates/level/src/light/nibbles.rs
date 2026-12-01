pub const CELLS: usize = 4096;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Nibbles {
    Uniform(u8),
    Full(Box<[u8; CELLS / 2]>),
}

impl Nibbles {
    pub fn get(&self, index: usize) -> u8 {
        match self {
            Self::Uniform(value) => *value,
            Self::Full(data) => (data[index >> 1] >> ((index & 1) << 2)) & 0xF,
        }
    }

    pub fn set(&mut self, index: usize, value: u8) {
        debug_assert!(value <= 0xF);
        if let Self::Uniform(current) = *self {
            if current == value {
                return;
            }
            *self = Self::Full(Box::new([current | (current << 4); CELLS / 2]));
        }
        let Self::Full(data) = self else { unreachable!() };
        let shift = (index & 1) << 2;
        let byte = &mut data[index >> 1];
        *byte = (*byte & !(0xF << shift)) | (value << shift);
    }

    pub fn uniform_value(&self) -> Option<u8> {
        match self {
            Self::Uniform(value) => Some(*value),
            Self::Full(_) => None,
        }
    }

    pub fn compact(&mut self) {
        let Self::Full(data) = self else { return };
        let first = data[0];
        if first & 0xF == first >> 4 && data.iter().all(|byte| *byte == first) {
            *self = Self::Uniform(first & 0xF);
        }
    }

    pub fn is_allocated(&self) -> bool {
        matches!(self, Self::Full(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_uniform_array_allocates_on_the_first_differing_write_and_compacts_back() {
        let mut nibbles = Nibbles::Uniform(15);
        nibbles.set(7, 15);
        assert!(!nibbles.is_allocated());
        nibbles.set(7, 3);
        nibbles.set(8, 9);
        assert_eq!((nibbles.get(6), nibbles.get(7), nibbles.get(8), nibbles.get(9)), (15, 3, 9, 15));
        nibbles.compact();
        assert!(nibbles.is_allocated());
        nibbles.set(7, 15);
        nibbles.set(8, 15);
        nibbles.compact();
        assert_eq!(nibbles, Nibbles::Uniform(15));
    }
}
