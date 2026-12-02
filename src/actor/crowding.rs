use crate::actor::locomotion::MobMovement;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::movement::{Aabb, Bounds};
use crate::player::health::Dead;
use crate::player::{PLAYER_EYE_HEIGHT, PLAYER_WIDTH, Player};
use bevy_ecs::prelude::{Entity, Query, With, Without};
use glam::{Vec2, Vec3};

const PUSH_FORCE: f32 = 0.05;
const MIN_SEPARATION: f32 = 0.1;
const REACH: f32 = 0.2;
const PLAYER_HEIGHT: f32 = 1.8;

pub fn push_apart(offset: Vec2, push_through: f32) -> Option<Vec2> {
    let separation = offset.x.abs().max(offset.y.abs());
    if separation < MIN_SEPARATION {
        return None;
    }
    let inverse = 1.0 / separation.sqrt();
    let force = PUSH_FORCE * inverse.min(1.0);
    Some(offset * inverse * force * (1.0 - push_through))
}

struct Body {
    entity: Entity,
    dimension: i32,
    feet: Vec3,
    bounds: Bounds,
    pushable: bool,
}

impl Body {
    fn area(&self) -> Aabb {
        Aabb::at_feet(self.feet, self.bounds)
    }
}

pub fn push_crowds(
    players: Query<(Entity, &Transform, &DimensionId), (With<Player>, Without<Dead>)>,
    mut mobs: Query<(Entity, &MobMovement, &mut Transform, &DimensionId), (Without<Player>, Without<Dead>)>,
) {
    let mut bodies: Vec<Body> = players
        .iter()
        .map(|(entity, transform, dimension)| Body {
            entity,
            dimension: dimension.0,
            feet: transform.position - Vec3::Y * PLAYER_EYE_HEIGHT,
            bounds: Bounds {
                half_width: PLAYER_WIDTH * 0.5,
                height: PLAYER_HEIGHT,
            },
            pushable: false,
        })
        .collect();
    bodies.extend(mobs.iter().map(|(entity, mob, transform, dimension)| Body {
        entity,
        dimension: dimension.0,
        feet: transform.position,
        bounds: Bounds {
            half_width: mob.width * 0.5,
            height: mob.height,
        },
        pushable: true,
    }));
    if bodies.len() < 2 {
        return;
    }
    let mut pushes: Vec<(Entity, Vec2)> = Vec::new();
    for pusher in &bodies {
        let area = pusher.area();
        let reach = Aabb::new(area.min - Vec3::new(REACH, 0.0, REACH), area.max + Vec3::new(REACH, 0.0, REACH));
        for other in &bodies {
            if other.entity == pusher.entity || !other.pushable || other.dimension != pusher.dimension {
                continue;
            }
            let other_area = other.area();
            if !reach.intersects(&other_area) || !area.intersects(&other_area) {
                continue;
            }
            let offset = Vec2::new(other.feet.x - pusher.feet.x, other.feet.z - pusher.feet.z);
            let Some(push) = push_apart(offset, 0.0) else {
                continue;
            };
            if pusher.pushable {
                pushes.push((pusher.entity, -push));
            }
            pushes.push((other.entity, push));
        }
    }
    for (entity, push) in pushes {
        if let Ok((_, _, mut transform, _)) = mobs.get_mut(entity) {
            transform.velocity += Vec3::new(push.x, 0.0, push.y);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_bodies_are_pushed_apart_along_the_offset() {
        let push = push_apart(Vec2::new(0.25, 0.0), 0.0).unwrap();
        assert!((push.x - 0.025).abs() < 1e-6 && push.y == 0.0, "{push}");
        let far = push_apart(Vec2::new(4.0, 0.0), 0.0).unwrap();
        assert!((far.x - 0.05).abs() < 1e-6, "{far}");
    }

    #[test]
    fn stacked_bodies_are_not_pushed() {
        assert!(push_apart(Vec2::new(0.05, -0.05), 0.0).is_none());
    }
}
