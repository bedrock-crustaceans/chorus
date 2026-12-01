use std::f32::consts::PI;

pub const MAX_SKY_DARKEN: u8 = 11;
const DAY: i64 = 24000;

pub fn time_of_day(time: i64) -> f32 {
    let f = ((time.rem_euclid(DAY) as f32 / DAY as f32) - 0.25).rem_euclid(1.0);
    f + ((1.0 - ((f * PI).cos() + 1.0) / 2.0) - f) / 3.0
}

pub fn sky_darken(time_of_day: f32, rain: f32, lightning: f32) -> u8 {
    let darkness = (1.0 - ((time_of_day * 2.0 * PI).cos() * 2.0 + 0.5)).clamp(0.0, 1.0);
    let brightness = (1.0 - darkness) * (1.0 - rain * 5.0 / 16.0) * (1.0 - lightning * 5.0 / 16.0);
    ((1.0 - brightness) * f32::from(MAX_SKY_DARKEN)) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn darkening_follows_the_day_and_the_weather() {
        assert_eq!(sky_darken(time_of_day(6000), 0.0, 0.0), 0);
        assert_eq!(sky_darken(time_of_day(18000), 0.0, 0.0), MAX_SKY_DARKEN);
        assert_eq!(sky_darken(time_of_day(6000), 1.0, 0.0), 3);
        assert_eq!(sky_darken(time_of_day(6000), 1.0, 1.0), 5);
        assert_eq!(sky_darken(0.0, 0.0, 0.0), 0);
        assert!(sky_darken(time_of_day(12500), 0.0, 0.0) > 0);
    }
}
