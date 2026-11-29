use crate::state::MovementAttributes;

const TOLERANCE: f32 = 1e-4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StatusFlags {
    pub sneaking: bool,
    pub sprinting: bool,
    pub gliding: bool,
    pub swimming: bool,
    pub crawling: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReportedState {
    pub attributes: MovementAttributes,
    pub flying: bool,
    pub status: StatusFlags,
    pub bounds: [f32; 3],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Discrepancy {
    pub attributes: bool,
    pub flying: bool,
    pub status: bool,
    pub bounds: bool,
}

impl Discrepancy {
    pub fn any(&self) -> bool {
        self.attributes || self.flying || self.status || self.bounds
    }
}

fn differs(a: f32, b: f32) -> bool {
    (a - b).abs() > TOLERANCE
}

pub fn compare(reported: &ReportedState, expected: &ReportedState) -> Discrepancy {
    let (r, e) = (reported.attributes, expected.attributes);
    Discrepancy {
        attributes: differs(r.speed, e.speed) || differs(r.underwater_speed, e.underwater_speed) || differs(r.lava_speed, e.lava_speed) || differs(r.jump_strength, e.jump_strength),
        flying: reported.flying != expected.flying,
        status: reported.status != expected.status,
        bounds: reported.bounds.iter().zip(expected.bounds).any(|(a, b)| differs(*a, b)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> ReportedState {
        ReportedState {
            attributes: MovementAttributes::default(),
            flying: false,
            status: StatusFlags {
                sneaking: true,
                ..StatusFlags::default()
            },
            bounds: [1.0, 0.6, 1.8],
        }
    }

    #[test]
    fn identical_reports_have_no_discrepancy() {
        assert!(!compare(&state(), &state()).any());
    }

    #[test]
    fn a_changed_attribute_is_reported() {
        let mut reported = state();
        reported.attributes.speed = 0.13;
        let result = compare(&reported, &state());
        assert!(result.attributes && !result.flying && !result.status && !result.bounds);
    }

    #[test]
    fn a_changed_status_is_reported() {
        let mut reported = state();
        reported.status.swimming = true;
        let result = compare(&reported, &state());
        assert!(result.status && !result.attributes);
    }

    #[test]
    fn flying_and_bounds_are_reported() {
        let mut reported = state();
        reported.flying = true;
        reported.bounds[2] = 1.49;
        let result = compare(&reported, &state());
        assert!(result.flying && result.bounds);
    }
}
