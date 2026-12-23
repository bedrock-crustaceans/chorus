use crate::collision::Shapes;
use chorus_math::Aabb;
use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AcceptanceConfig {
    pub refill: f32,
    pub max_budget: f32,
    pub vertical_cap: f32,
    pub horizontal_cap: f32,
    pub dead_zone: f32,
    pub collide_horizontally: bool,
    pub collide_vertically: bool,
    pub refill_when_accepting: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AcceptanceParameters {
    pub strict: AcceptanceConfig,
    pub permissive: AcceptanceConfig,
    pub server_motion_cooldown: u8,
    pub snap_epsilon: f32,
}

impl AcceptanceParameters {
    pub fn scaled(mut self, scale: f32) -> Self {
        let scale = if scale.is_finite() { scale.clamp(0.0, 1.0) } else { 0.0 };
        for config in [&mut self.strict, &mut self.permissive] {
            config.max_budget *= scale;
            config.refill *= scale;
        }
        self
    }

    pub fn config(&self, permissive: bool) -> &AcceptanceConfig {
        if permissive { &self.permissive } else { &self.strict }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClientAcceptance {
    pub budget: f32,
    pub cooldown: u8,
    pub pause_requested: bool,
    pub scale: Option<f32>,
}

impl ClientAcceptance {
    pub fn pause(&mut self) {
        self.pause_requested = true;
    }

    pub fn request(&mut self, parameters: AcceptanceParameters, report: Option<ClientMove>) -> Option<AcceptanceRequest> {
        if std::mem::take(&mut self.pause_requested) {
            self.cooldown = parameters.server_motion_cooldown;
        }
        if self.cooldown > 0 {
            self.cooldown -= 1;
            return None;
        }
        let (parameters, budget) = match self.scale {
            Some(scale) => {
                let parameters = parameters.scaled(scale);
                (parameters, self.budget.min(parameters.permissive.max_budget))
            }
            None => (parameters, self.budget),
        };
        report.map(|report| AcceptanceRequest { parameters, report, budget })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ClientMove {
    pub position: Vec3,
    pub horizontal_collision: bool,
    pub vertical_collision: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AcceptanceRequest {
    pub parameters: AcceptanceParameters,
    pub report: ClientMove,
    pub budget: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Accepted {
    pub aabb: Aabb,
    pub requested: Vec3,
    pub moved: Vec3,
    pub budget: f32,
}

pub fn desired(config: &AcceptanceConfig, difference: Vec3, budget: f32) -> Vec3 {
    let mut accepted = Vec3::ZERO;
    if budget < config.dead_zone {
        return accepted;
    }
    let mut remaining = budget;
    if difference.y > config.dead_zone && difference.y < config.vertical_cap.min(remaining) {
        accepted.y = difference.y;
        remaining -= difference.y;
    }
    for axis in [0, 2] {
        let magnitude = difference[axis].abs();
        if magnitude > config.dead_zone && magnitude < config.horizontal_cap.min(remaining) {
            accepted[axis] = difference[axis];
            remaining -= magnitude;
        }
    }
    accepted
}

fn refilled(config: &AcceptanceConfig, budget: f32) -> f32 {
    (budget + config.refill).min(config.max_budget)
}

pub fn accept(request: &AcceptanceRequest, shapes: &Shapes, aabb: Aabb, requested: Vec3, moved: Vec3, epsilon: f32) -> Accepted {
    let parameters = &request.parameters;
    let config = parameters.config(shapes.has_non_block());
    let server = aabb.feet();
    let accepted = desired(config, request.report.position - server, request.budget);
    let spent = accepted.x.abs() + accepted.y.abs() + accepted.z.abs();
    if spent <= config.dead_zone {
        return Accepted {
            aabb,
            requested,
            moved,
            budget: refilled(config, request.budget),
        };
    }
    let mut budget = request.budget - spent;
    if config.refill_when_accepting {
        budget = refilled(config, budget);
    }

    let none = Shapes::default();
    let vertical = if config.collide_vertically { shapes } else { &none };
    let blocks = (!config.collide_horizontally).then(|| shapes.blocks_only());
    let horizontal = blocks.as_ref().unwrap_or(shapes);
    let mut aabb = aabb;
    let mut moved = moved;
    for (axis, shapes) in [(1, vertical), (0, horizontal), (2, horizontal)] {
        let mut step = Vec3::ZERO;
        step[axis] = accepted[axis];
        let (step, _) = shapes.move_with_depenetration(&aabb, step, Vec3::ZERO, epsilon);
        aabb = aabb.offset(step);
        moved += step;
    }

    let mut requested = requested;
    let unsupported_landing = request.report.vertical_collision && requested.y < 0.0 && accepted.y > 0.0 && !shapes.supports(&aabb, epsilon);
    let grows = [
        !request.report.horizontal_collision,
        !request.report.vertical_collision || unsupported_landing,
        !request.report.horizontal_collision,
    ];
    for axis in 0..3 {
        if grows[axis] {
            requested[axis] += accepted[axis];
        }
        if (requested[axis] - moved[axis]).abs() <= parameters.snap_epsilon {
            moved[axis] = requested[axis];
        }
    }
    Accepted { aabb, requested, moved, budget }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::vanilla;

    fn strict() -> AcceptanceConfig {
        vanilla::parameters().acceptance.strict
    }

    #[test]
    fn upward_differences_are_accepted_before_horizontal_ones_within_the_budget() {
        let config = strict();
        assert_eq!(desired(&config, Vec3::new(0.08, 0.2, 0.06), 0.5), Vec3::new(0.08, 0.2, 0.06));
        assert_eq!(desired(&config, Vec3::new(0.08, 0.2, 0.06), 0.25), Vec3::new(0.0, 0.2, 0.0));
        assert_eq!(desired(&config, Vec3::new(0.0, -0.2, 0.0), 0.5), Vec3::ZERO);
    }

    #[test]
    fn differences_over_the_cap_or_inside_the_dead_zone_are_left_alone() {
        let config = strict();
        assert_eq!(desired(&config, Vec3::new(0.2, 0.5, 0.04), 0.5), Vec3::ZERO);
        assert_eq!(desired(&config, Vec3::new(0.08, 0.0, 0.0), 0.04), Vec3::ZERO);
    }

    #[test]
    fn a_server_motion_pauses_acceptance_without_refilling_the_budget() {
        let parameters = vanilla::parameters().acceptance;
        let mut acceptance = ClientAcceptance {
            budget: 0.2,
            ..ClientAcceptance::default()
        };
        acceptance.pause();
        for _ in 0..parameters.server_motion_cooldown {
            assert!(acceptance.request(parameters, Some(ClientMove::default())).is_none());
        }
        assert_eq!(acceptance.request(parameters, Some(ClientMove::default())).map(|request| request.budget), Some(0.2));
    }

    #[test]
    fn a_scale_shrinks_the_budget_and_zero_refuses_the_client_position() {
        let parameters = vanilla::parameters().acceptance;
        let request = |scale| {
            let mut acceptance = ClientAcceptance {
                budget: 0.5,
                scale,
                ..ClientAcceptance::default()
            };
            acceptance.request(parameters, Some(ClientMove::default())).expect("a request")
        };
        assert_eq!(request(None).budget, 0.5);
        assert_eq!(request(Some(1.0)).parameters, parameters);
        assert_eq!(request(Some(0.25)).budget, 0.25);
        let refused = request(Some(0.0));
        assert_eq!((refused.budget, refused.parameters.strict.refill), (0.0, 0.0));
        assert_eq!(request(Some(f32::NAN)).budget, 0.0);
    }

    #[test]
    fn a_pause_is_consumed_by_a_step_without_a_client_report() {
        let parameters = vanilla::parameters().acceptance;
        let mut acceptance = ClientAcceptance::default();
        acceptance.pause();
        assert!(acceptance.request(parameters, None).is_none());
        assert_eq!(acceptance.cooldown, parameters.server_motion_cooldown - 1);
        assert!(!acceptance.pause_requested);
    }

    #[test]
    fn accepted_motion_moves_the_box_and_spends_the_budget() {
        let parameters = vanilla::parameters().acceptance;
        let aabb = (crate::collision::Bounds { half_width: 0.3, height: 1.8 }).at_feet(Vec3::ZERO);
        let request = AcceptanceRequest {
            parameters,
            report: ClientMove {
                position: Vec3::new(0.08, 0.0, 0.0),
                ..ClientMove::default()
            },
            budget: 0.5,
        };
        let accepted = accept(&request, &Shapes::default(), aabb, Vec3::ZERO, Vec3::ZERO, 1e-7);
        assert!((accepted.aabb.feet().x - 0.08).abs() < 1e-6);
        assert_eq!((accepted.requested.x, accepted.moved.x), (0.08, 0.08));
        assert!((accepted.budget - (0.5 - 0.08 + 0.035)).abs() < 1e-6);

        let idle = accept(
            &AcceptanceRequest { budget: 0.49, ..request },
            &Shapes::default(),
            aabb.offset(Vec3::new(0.08, 0.0, 0.0)),
            Vec3::ZERO,
            Vec3::ZERO,
            1e-7,
        );
        assert_eq!(idle.budget, 0.5);
    }

    fn landing(shapes: &Shapes, client_y: f32, moved_y: f32) -> Accepted {
        let parameters = vanilla::parameters().acceptance;
        let aabb = (crate::collision::Bounds { half_width: 0.3, height: 1.8 }).at_feet(Vec3::new(0.5, 1.0, 0.5));
        let request = AcceptanceRequest {
            parameters,
            report: ClientMove {
                position: Vec3::new(0.5, client_y, 0.5),
                vertical_collision: true,
                ..ClientMove::default()
            },
            budget: 0.5,
        };
        accept(&request, shapes, aabb, Vec3::new(0.0, -0.2, 0.0), Vec3::new(0.0, moved_y, 0.0), 1e-7)
    }

    #[test]
    fn a_reported_landing_without_server_support_keeps_falling() {
        let accepted = landing(&Shapes::default(), 1.2, -0.2);
        assert!((accepted.aabb.feet().y - 1.2).abs() < 1e-6);
        assert_eq!(accepted.requested.y, accepted.moved.y);
    }

    #[test]
    fn a_nearby_entity_does_not_let_acceptance_move_the_body_into_a_block() {
        let parameters = vanilla::parameters().acceptance;
        let aabb = (crate::collision::Bounds { half_width: 0.3, height: 1.8 }).at_feet(Vec3::ZERO);
        let wall = crate::collision::Shape {
            aabb: Aabb::new(Vec3::new(0.3, 0.0, -1.0), Vec3::new(1.3, 2.0, 1.0)),
            block: Some(glam::IVec3::ZERO),
        };
        let boat = crate::collision::Shape {
            aabb: Aabb::new(Vec3::new(-1.0, 0.0, 0.3), Vec3::new(1.0, 0.5, 1.3)),
            block: None,
        };
        let shapes = Shapes {
            shapes: vec![wall, boat],
            unloaded: false,
        };
        let request = AcceptanceRequest {
            parameters,
            report: ClientMove {
                position: Vec3::new(0.4, 0.0, 0.4),
                ..ClientMove::default()
            },
            budget: 1.0,
        };
        let accepted = accept(&request, &shapes, aabb, Vec3::ZERO, Vec3::ZERO, 1e-7);
        assert!(accepted.aabb.feet().x.abs() < 1e-6, "{}", accepted.aabb.feet());
        assert!((accepted.aabb.feet().z - 0.4).abs() < 1e-6, "{}", accepted.aabb.feet());
    }

    #[test]
    fn a_reported_landing_on_a_server_block_stays_a_collision() {
        let block = crate::collision::Shape {
            aabb: Aabb::new(Vec3::ZERO, Vec3::ONE),
            block: Some(glam::IVec3::ZERO),
        };
        let shapes = Shapes { shapes: vec![block], unloaded: false };
        let accepted = landing(&shapes, 1.06, 0.0);
        assert!(accepted.requested.y < accepted.moved.y);
    }
}
