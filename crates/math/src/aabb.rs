use glam::{IVec3, Vec3};

const SEGMENT_SEARCH_STEPS: usize = 32;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

impl Aabb {
    pub fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }

    pub fn from_feet(feet: Vec3, half_width: f32, height: f32) -> Self {
        Self {
            min: feet - Vec3::new(half_width, 0.0, half_width),
            max: feet + Vec3::new(half_width, height, half_width),
        }
    }

    pub fn feet(&self) -> Vec3 {
        Vec3::new((self.min.x + self.max.x) * 0.5, self.min.y, (self.min.z + self.max.z) * 0.5)
    }

    pub fn centre(&self) -> Vec3 {
        (self.min + self.max) * 0.5
    }

    pub fn offset(&self, delta: Vec3) -> Self {
        Self::new(self.min + delta, self.max + delta)
    }

    pub fn expand_towards(&self, delta: Vec3) -> Self {
        Self::new(self.min + delta.min(Vec3::ZERO), self.max + delta.max(Vec3::ZERO))
    }

    pub fn grow(self, amount: f32) -> Self {
        Self {
            min: self.min - Vec3::splat(amount),
            max: self.max + Vec3::splat(amount),
        }
    }

    pub fn shrink(&self, inset: Vec3) -> Self {
        let mut min = self.min + inset;
        let mut max = self.max - inset;
        for axis in 0..3 {
            if min[axis] > max[axis] {
                let centre = (self.min[axis] + self.max[axis]) * 0.5;
                min[axis] = centre;
                max[axis] = centre;
            }
        }
        Self::new(min, max)
    }

    pub fn union(self, other: Self) -> Self {
        Self {
            min: self.min.min(other.min),
            max: self.max.max(other.max),
        }
    }

    /// Overlap with positive volume; boxes that only share a face do not intersect.
    pub fn intersects(&self, other: &Self) -> bool {
        (0..3).all(|axis| self.min[axis] < other.max[axis] && other.min[axis] < self.max[axis])
    }

    pub fn overlaps_xz(&self, other: &Self) -> bool {
        [0, 2].into_iter().all(|axis| self.min[axis] < other.max[axis] && other.min[axis] < self.max[axis])
    }

    pub fn rests_on(&self, other: &Self) -> bool {
        self.min.y >= other.max.y - 1e-6 && self.overlaps_xz(other)
    }

    /// Overlap including touching faces.
    pub fn intersects_inclusive(&self, other: &Self) -> bool {
        self.min.cmple(other.max).all() && self.max.cmpge(other.min).all()
    }

    pub fn distance_to(&self, point: Vec3) -> f32 {
        let nearest = point.clamp(self.min, self.max);
        nearest.distance(point)
    }

    pub fn distance_to_segment(&self, from: Vec3, to: Vec3) -> f32 {
        if self.intersects_segment(from, to) {
            return 0.0;
        }
        let distance_at = |t: f32| self.distance_to(from.lerp(to, t));
        let (mut low, mut high) = (0.0_f32, 1.0_f32);
        for _ in 0..SEGMENT_SEARCH_STEPS {
            let third = (high - low) / 3.0;
            if distance_at(low + third) <= distance_at(high - third) {
                high -= third;
            } else {
                low += third;
            }
        }
        distance_at((low + high) * 0.5)
    }

    pub fn intersects_segment(&self, from: Vec3, to: Vec3) -> bool {
        let direction = to - from;
        let mut entry = 0.0_f32;
        let mut exit = 1.0_f32;
        for axis in 0..3 {
            if direction[axis].abs() < 1e-8 {
                if from[axis] < self.min[axis] || from[axis] > self.max[axis] {
                    return false;
                }
                continue;
            }
            let inverse = 1.0 / direction[axis];
            let (near, far) = {
                let a = (self.min[axis] - from[axis]) * inverse;
                let b = (self.max[axis] - from[axis]) * inverse;
                (a.min(b), a.max(b))
            };
            entry = entry.max(near);
            exit = exit.min(far);
            if entry > exit {
                return false;
            }
        }
        true
    }

    pub fn block_range(&self) -> (IVec3, IVec3) {
        (self.min.floor().as_ivec3(), self.max.floor().as_ivec3())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit() -> Aabb {
        Aabb::new(Vec3::ZERO, Vec3::ONE)
    }

    #[test]
    fn distance_is_zero_inside_and_euclidean_outside() {
        assert_eq!(unit().distance_to(Vec3::splat(0.5)), 0.0);
        assert!((unit().distance_to(Vec3::new(4.0, 0.5, 0.5)) - 3.0).abs() < 1e-6);
        assert!((unit().distance_to(Vec3::new(4.0, 5.0, 0.5)) - 5.0).abs() < 1e-6);
    }

    #[test]
    fn the_centre_is_halfway_up_the_body_and_overlapping_boxes_intersect() {
        let body = Aabb::from_feet(Vec3::new(1.0, 64.0, 1.0), 0.3, 1.8);
        assert!((body.centre() - Vec3::new(1.0, 64.9, 1.0)).length() < 1e-5);
        assert!(body.intersects_inclusive(&body.grow(1.0)));
        assert!(!body.intersects_inclusive(&Aabb::from_feet(Vec3::new(5.0, 64.0, 1.0), 0.3, 1.8)));
    }

    #[test]
    fn a_segment_through_the_box_intersects() {
        assert!(unit().intersects_segment(Vec3::new(-2.0, 0.5, 0.5), Vec3::new(3.0, 0.5, 0.5)));
    }

    #[test]
    fn a_segment_that_stops_short_misses() {
        assert!(!unit().intersects_segment(Vec3::new(-2.0, 0.5, 0.5), Vec3::new(-0.5, 0.5, 0.5)));
    }

    #[test]
    fn a_parallel_segment_outside_misses() {
        assert!(!unit().intersects_segment(Vec3::new(-2.0, 2.0, 0.5), Vec3::new(3.0, 2.0, 0.5)));
    }

    #[test]
    fn the_distance_to_a_segment_is_the_closest_approach() {
        let from = Vec3::new(-2.0, 0.5, 0.5);
        assert_eq!(unit().distance_to_segment(from, Vec3::new(3.0, 0.5, 0.5)), 0.0);
        assert!((unit().distance_to_segment(from, Vec3::new(-0.5, 0.5, 0.5)) - 0.5).abs() < 1e-3);
        assert!((unit().distance_to_segment(from, Vec3::new(-6.0, 0.5, 0.5)) - 2.0).abs() < 1e-3);
        assert!((unit().distance_to_segment(Vec3::new(-2.0, 1.3, 0.5), Vec3::new(3.0, 1.3, 0.5)) - 0.3).abs() < 1e-3);
    }

    #[test]
    fn growing_makes_a_near_miss_hit() {
        let from = Vec3::new(-2.0, 1.3, 0.5);
        let to = Vec3::new(3.0, 1.3, 0.5);
        assert!(!unit().intersects_segment(from, to));
        assert!(unit().grow(0.5).intersects_segment(from, to));
    }
}
