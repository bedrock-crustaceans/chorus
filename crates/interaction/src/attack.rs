use crate::aabb::Aabb;
use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AttackRules {
    pub survival_range: f32,
    pub creative_range: f32,
    pub click_range: f32,
    pub survival_pick_range: f32,
    pub creative_pick_range: f32,
    pub ray_margin: f32,
    pub ray_extension: f32,
    pub min_view_alignment: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct AttackContext<'a> {
    pub player_position: Vec3,
    pub camera: Vec3,
    pub view_direction: Vec3,
    pub click_position: Vec3,
    pub creative: bool,
    pub target_position: Vec3,
    pub target_bounds: Aabb,
    pub target_hitboxes: &'a [Aabb],
    pub target_pick_radius: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttackReject {
    ClickTooFar,
    OutOfRange,
    OutOfView,
}

pub fn validate_attack(rules: &AttackRules, context: &AttackContext) -> Result<(), AttackReject> {
    let click_distance = context.player_position.distance(context.click_position);
    if !click_distance.is_finite() || click_distance > rules.click_range {
        return Err(AttackReject::ClickTooFar);
    }

    let range = if context.creative { rules.creative_range } else { rules.survival_range };
    let target_distance = context.target_bounds.distance_to(context.camera);
    if !target_distance.is_finite() || target_distance > range {
        return Err(AttackReject::OutOfRange);
    }

    let pick_range = if context.creative { rules.creative_pick_range } else { rules.survival_pick_range };
    let direction = context.view_direction.normalize_or_zero();
    let ray_end = context.camera + direction * (pick_range + rules.ray_extension);
    let margin = context.target_pick_radius + rules.ray_margin;

    let hitbox_union = context.target_hitboxes.iter().copied().reduce(Aabb::union);
    let hits_hitbox = hitbox_union.is_some_and(|bounds| bounds.grow(margin).intersects_segment(context.camera, ray_end));
    if hits_hitbox || context.target_bounds.grow(margin).intersects_segment(context.camera, ray_end) {
        return Ok(());
    }

    let to_target = (context.target_position - context.player_position).normalize_or_zero();
    if to_target.dot(direction) > rules.min_view_alignment {
        return Ok(());
    }
    Err(AttackReject::OutOfView)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target_at(distance: f32) -> (Vec3, Aabb) {
        let feet = Vec3::new(0.0, 0.0, distance);
        (feet, Aabb::from_feet(feet, 0.3, 1.8))
    }

    fn context<'a>(distance: f32, hitboxes: &'a [Aabb]) -> AttackContext<'a> {
        let (position, bounds) = target_at(distance);
        AttackContext {
            player_position: Vec3::ZERO,
            camera: Vec3::new(0.0, 1.62, 0.0),
            view_direction: Vec3::new(0.0, 0.0, 1.0),
            click_position: Vec3::new(0.0, 1.0, distance),
            creative: false,
            target_position: position,
            target_bounds: bounds,
            target_hitboxes: hitboxes,
            target_pick_radius: 0.0,
        }
    }

    #[test]
    fn a_target_in_front_within_reach_is_valid() {
        assert_eq!(validate_attack(&crate::profile::vanilla::attack_rules(), &context(2.0, &[])), Ok(()));
    }

    #[test]
    fn a_survival_target_beyond_three_blocks_is_rejected() {
        assert_eq!(validate_attack(&crate::profile::vanilla::attack_rules(), &context(4.5, &[])), Err(AttackReject::OutOfRange));
    }

    #[test]
    fn creative_reaches_further() {
        let mut far = context(5.5, &[]);
        far.creative = true;
        assert_eq!(validate_attack(&crate::profile::vanilla::attack_rules(), &far), Ok(()));
    }

    #[test]
    fn a_click_far_from_the_player_is_rejected() {
        let mut far = context(2.0, &[]);
        far.click_position = Vec3::new(0.0, 1.0, 9.0);
        assert_eq!(validate_attack(&crate::profile::vanilla::attack_rules(), &far), Err(AttackReject::ClickTooFar));
    }

    #[test]
    fn attacking_behind_the_view_is_rejected() {
        let mut behind = context(2.0, &[]);
        behind.view_direction = Vec3::new(0.0, 0.0, -1.0);
        assert_eq!(validate_attack(&crate::profile::vanilla::attack_rules(), &behind), Err(AttackReject::OutOfView));
    }

    #[test]
    fn a_slightly_off_aim_still_hits_through_the_margin() {
        let mut offset = context(2.0, &[]);
        offset.view_direction = Vec3::new(0.2, 0.0, 1.0);
        assert_eq!(validate_attack(&crate::profile::vanilla::attack_rules(), &offset), Ok(()));
    }

    #[test]
    fn hitboxes_extend_the_valid_area() {
        let wide = [Aabb::new(Vec3::new(-2.0, 0.0, 1.5), Vec3::new(2.0, 1.8, 2.5))];
        let mut offset = context(2.0, &wide);
        offset.view_direction = Vec3::new(0.7, 0.0, 1.0);
        assert_eq!(validate_attack(&crate::profile::vanilla::attack_rules(), &offset), Ok(()));
    }

    #[test]
    fn a_non_finite_click_is_rejected() {
        let mut nan = context(2.0, &[]);
        nan.click_position = Vec3::splat(f32::NAN);
        assert_eq!(validate_attack(&crate::profile::vanilla::attack_rules(), &nan), Err(AttackReject::ClickTooFar));
    }
}
