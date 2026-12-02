const TABLE_SIZE: u32 = 65536;
const RADIANS_TO_INDEX: f32 = 10430.378;
const QUARTER_TURN: f32 = 16384.0;

pub const DEGREES_TO_RADIANS: f32 = 0.017453292;

fn table_entry(index: f32) -> f32 {
    let index = index as i32 as u32 & (TABLE_SIZE - 1);
    (index as f32 / RADIANS_TO_INDEX).sin()
}

pub fn table_sin(radians: f32) -> f32 {
    table_entry(radians * RADIANS_TO_INDEX)
}

pub fn table_cos(radians: f32) -> f32 {
    table_entry(radians * RADIANS_TO_INDEX + QUARTER_TURN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_matches_libm_closely() {
        for degrees in [0.0f32, 30.0, 90.0, 180.0, -45.0, 271.5] {
            let radians = degrees * DEGREES_TO_RADIANS;
            assert!((table_sin(radians) - radians.sin()).abs() < 1e-3);
            assert!((table_cos(radians) - radians.cos()).abs() < 1e-3);
        }
    }

    #[test]
    fn quarter_turn_is_exact() {
        assert_eq!(table_sin(90.0 * DEGREES_TO_RADIANS), 1.0);
        assert_eq!(table_cos(0.0), 1.0);
    }
}
