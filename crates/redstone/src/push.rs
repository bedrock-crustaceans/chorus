use super::effects::PistonMotion;
use super::engine::Shove;
use super::table::RedstoneBlocks;
use crate::actor::locomotion::{MobMovement, MobSimulator};
use crate::actor::physics::{MovingShapes, Physics, collision_box_of};
use crate::block::component::movement_component::MovementComponent;
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::level::{DimensionAccess, Dimensions};
use crate::math::Aabb;
use crate::movement::push::{Ignoring, PISTON_STEP, PushRequest, axis_inside, carry_layer, is_carried, launch_velocity, push_move};
use crate::movement::{Bounds, CollisionParameters, CollisionWorld};
use crate::player::Player;
use crate::player::movement::world::LevelCollision;
use crate::player::movement::{AuthoritativeMovement, ForcedMoveRequest};
use crate::player::server_auth::{MovementMode, ServerAuthConfig};
use crate::registry::block_registry::BlockRegistry;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Query, Res, ResMut, Resource, With, Without};
use glam::{IVec3, Vec3};

#[derive(Resource, Default)]
pub struct ActivePistons(Vec<ActivePiston>);

struct ActivePiston {
    dimension: DimensionId,
    motion: PistonMotion,
    last_progress: f32,
    progress: f32,
}

impl ActivePiston {
    fn direction(&self) -> IVec3 {
        let face = if self.motion.expanding { self.motion.facing } else { self.motion.facing.get_opposite() };
        face.offset()
    }

    fn step(&mut self) {
        self.last_progress = self.progress;
        self.progress = if self.motion.expanding {
            (self.progress + PISTON_STEP).min(1.0)
        } else {
            (self.progress - PISTON_STEP).max(0.0)
        };
    }

    fn finished(&self) -> bool {
        if self.motion.expanding { self.progress >= 1.0 } else { self.progress <= 0.0 }
    }

    fn pushes(&self) -> bool {
        self.motion.expanding || self.motion.sticky
    }

    fn ignored(&self) -> Vec<IVec3> {
        let mut cells: Vec<IVec3> = self.motion.blocks.iter().map(|(cell, _)| *cell).collect();
        cells.push(self.motion.facing.step(self.motion.piston));
        cells
    }

    fn lag(&self, progress: f32) -> Vec3 {
        let travelled = if self.motion.expanding { progress } else { 1.0 - progress };
        -self.direction().as_vec3() * (1.0 - travelled)
    }

    fn shapes(&self, blocks: &BlockRegistry, mut visit: impl FnMut(IVec3, Option<(Vec3, Vec3)>)) {
        let air = Some(blocks.air());
        let from = self.lag(self.last_progress).floor().as_ivec3();
        let to = self.lag(self.progress).floor().as_ivec3();
        for (cell, id) in &self.motion.blocks {
            let shape = match (collision_box_of(blocks, *id, air, *cell + from), collision_box_of(blocks, *id, air, *cell + to)) {
                (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))),
                (a, b) => a.or(b),
            };
            visit(*cell, shape);
        }
    }

    fn pushers(&self, blocks: &BlockRegistry) -> Vec<Pusher> {
        let direction = self.direction();
        let lag = self.lag(self.progress);
        let air = Some(blocks.air());
        let mut pushers: Vec<Pusher> = self
            .motion
            .blocks
            .iter()
            .filter_map(|(cell, id)| {
                let (min, max) = collision_box_of(blocks, *id, air, *cell)?;
                let area = Aabb::new(min + lag, max + lag);
                let launch = blocks
                    .get_components(*id)
                    .and_then(|components| components.get::<MovementComponent>())
                    .is_some_and(|movement| movement.piston_launch);
                Some(Pusher {
                    area,
                    direction,
                    carry: (direction.y == 0).then(|| carry_layer(&area)),
                    launch,
                })
            })
            .collect();
        if self.motion.expanding {
            let origin = self.motion.piston.as_vec3() + direction.as_vec3() * self.progress;
            pushers.push(Pusher {
                area: Aabb::new(origin, origin + Vec3::ONE),
                direction,
                carry: None,
                launch: false,
            });
        }
        pushers
    }
}

pub struct Pusher {
    pub area: Aabb,
    pub direction: IVec3,
    pub carry: Option<Aabb>,
    pub launch: bool,
}

pub struct Body {
    pub position: Vec3,
    pub velocity: Vec3,
    pub bounds: Bounds,
    pub on_ground: bool,
    pub step_height: f32,
}

pub fn push_body(world: &dyn CollisionWorld, parameters: &CollisionParameters, pushers: &[Pusher], body: &mut Body) -> bool {
    let mut moved = false;
    for pusher in pushers {
        let mut handled = false;
        if let Some(layer) = pusher.carry
            && layer.intersects(&body.bounds.at_feet(body.position))
            && is_carried(&layer, body.position)
        {
            shift(world, parameters, body, pusher.direction.as_vec3() * PISTON_STEP);
            handled = true;
            moved = true;
        }
        let entity = body.bounds.at_feet(body.position);
        if !pusher.area.intersects(&entity) {
            continue;
        }
        let push = axis_inside(&pusher.area, &entity, pusher.direction);
        if pusher.launch {
            body.velocity = launch_velocity(push);
        }
        if !handled {
            shift(world, parameters, body, push);
            moved = true;
        }
    }
    moved
}

fn shift(world: &dyn CollisionWorld, parameters: &CollisionParameters, body: &mut Body, push: Vec3) {
    let collision = push_move(
        world,
        parameters,
        PushRequest {
            position: body.position,
            bounds: body.bounds,
            push,
            on_ground: body.on_ground,
            step_height: body.step_height,
        },
    );
    body.position = collision.position;
    body.on_ground = collision.on_ground;
}

type PushedPlayer = (Entity, &'static mut AuthoritativeMovement, &'static mut Transform, &'static DimensionId);
type PushedMob = (&'static mut MobMovement, &'static mut Transform, &'static DimensionId);
type PushedActor = (&'static mut Physics, &'static mut Transform, &'static DimensionId);

#[allow(clippy::too_many_arguments)]
pub fn push_entities(
    mut shoves: MessageReader<Shove>,
    mut forced_moves: MessageWriter<ForcedMoveRequest>,
    mut active: ResMut<ActivePistons>,
    level: Dimensions,
    blocks: Res<BlockRegistry>,
    redstone_blocks: Res<RedstoneBlocks>,
    mut moving: ResMut<MovingShapes>,
    config: Option<Res<ServerAuthConfig>>,
    mob_simulator: Option<Res<MobSimulator>>,
    mut players: Query<PushedPlayer, With<Player>>,
    mut mobs: Query<PushedMob, Without<Player>>,
    mut actors: Query<PushedActor, (Without<Player>, Without<MobMovement>)>,
) {
    for shove in shoves.read() {
        active.0.retain(|piston| piston.dimension != shove.dimension || piston.motion.piston != shove.motion.piston);
        active.0.push(ActivePiston {
            dimension: shove.dimension,
            last_progress: if shove.motion.expanding { 0.0 } else { 1.0 },
            progress: if shove.motion.expanding { 0.0 } else { 1.0 },
            motion: shove.motion.clone(),
        });
    }
    let moving_id = redstone_blocks.signals().moving();
    moving.retain(|dimension, cell| moving_id.is_some() && level.get_block(dimension, cell.into(), 0) == moving_id);
    if active.0.is_empty() {
        return;
    }
    let player_parameters = crate::movement::profile::vanilla::parameters();
    let mob_step = mob_simulator.map_or(player_parameters.body.step_height, |simulator| simulator.0.parameters.body.step_height);
    let players_simulated = config.is_some_and(|config| config.movement.mode != MovementMode::Off);
    let collision = &player_parameters.collision;
    for piston in &mut active.0 {
        piston.step();
        let dimension = piston.dimension;
        piston.shapes(&blocks, |cell, shape| moving.set(dimension, cell, shape));
        if !piston.pushes() {
            continue;
        }
        let pushers = piston.pushers(&blocks);
        if pushers.is_empty() {
            continue;
        }
        let ignored = piston.ignored();
        let level_world = LevelCollision {
            level: &level,
            blocks: &blocks,
            dimension: piston.dimension,
            air: Some(blocks.air()),
            moving: Some(&*moving),
            collidables: &[],
        };
        let world = Ignoring { world: &level_world, cells: &ignored };
        if players_simulated {
            for (entity, mut movement, mut transform, dimension) in &mut players {
                if *dimension != piston.dimension || !movement.initialized {
                    continue;
                }
                let mut body = Body {
                    position: movement.state.position,
                    velocity: movement.state.velocity,
                    bounds: movement.state.dimensions.bounds(),
                    on_ground: movement.state.on_ground,
                    step_height: player_parameters.body.step_height,
                };
                if push_body(&world, collision, &pushers, &mut body) || body.velocity != movement.state.velocity {
                    let moved = body.position != movement.state.position;
                    movement.state.position = body.position;
                    movement.state.velocity = body.velocity;
                    movement.state.on_ground = body.on_ground;
                    transform.position = movement.state.eye_position();
                    if moved {
                        forced_moves.write(ForcedMoveRequest {
                            entity,
                            eye_position: transform.position,
                            rotation: transform.rotation,
                            on_ground: body.on_ground,
                        });
                    }
                }
            }
        }
        for (mut mob, mut transform, dimension) in &mut mobs {
            if *dimension != piston.dimension {
                continue;
            }
            let mut body = Body {
                position: transform.position,
                velocity: transform.velocity,
                bounds: Bounds {
                    half_width: mob.width * 0.5,
                    height: mob.height,
                },
                on_ground: mob.state.on_ground,
                step_height: mob_step,
            };
            if push_body(&world, collision, &pushers, &mut body) || body.velocity != transform.velocity {
                mob.state.on_ground = body.on_ground;
                transform.position = body.position;
                transform.velocity = body.velocity;
            }
        }
        for (mut physics, mut transform, dimension) in &mut actors {
            if *dimension != piston.dimension {
                continue;
            }
            let mut body = Body {
                position: transform.position,
                velocity: transform.velocity,
                bounds: Bounds {
                    half_width: physics.width * 0.5,
                    height: physics.height,
                },
                on_ground: physics.on_ground,
                step_height: 0.0,
            };
            if push_body(&world, collision, &pushers, &mut body) || body.velocity != transform.velocity {
                physics.on_ground = body.on_ground;
                transform.position = body.position;
                transform.velocity = body.velocity;
            }
        }
    }
    active.0.retain(|piston| !piston.finished());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movement::BlockProperties;

    struct Floor;

    impl CollisionWorld for Floor {
        fn collision_box(&self, block: IVec3) -> Option<(Vec3, Vec3)> {
            (block.y < 0).then(|| (block.as_vec3(), block.as_vec3() + Vec3::ONE))
        }

        fn properties(&self, block: IVec3) -> BlockProperties {
            if block.y < 0 { BlockProperties::with_friction(0.6) } else { BlockProperties::AIR }
        }
    }

    fn player(position: Vec3) -> Body {
        Body {
            position,
            velocity: Vec3::ZERO,
            bounds: Bounds { half_width: 0.3, height: 1.8 },
            on_ground: true,
            step_height: 0.5625,
        }
    }

    fn arm(progress: f32) -> Pusher {
        let origin = Vec3::new(progress, 0.0, 0.0);
        Pusher {
            area: Aabb::new(origin, origin + Vec3::ONE),
            direction: IVec3::X,
            carry: None,
            launch: false,
        }
    }

    #[test]
    fn an_extending_arm_pushes_the_player_out_in_two_steps() {
        let parameters = crate::movement::profile::vanilla::parameters();
        let mut body = player(Vec3::new(1.4, 0.0, 0.5));
        assert!(push_body(&Floor, &parameters.collision, &[arm(0.5)], &mut body));
        assert!((body.position.x - 1.8).abs() < 1e-5, "{}", body.position);
        assert!(push_body(&Floor, &parameters.collision, &[arm(1.0)], &mut body));
        assert!((body.position.x - 2.3).abs() < 1e-5, "{}", body.position);
        assert!(body.on_ground && body.velocity == Vec3::ZERO);
    }

    #[test]
    fn an_entity_on_a_moving_block_is_carried_half_a_block() {
        let parameters = crate::movement::profile::vanilla::parameters();
        let area = Aabb::new(Vec3::new(-0.5, 0.0, 0.0), Vec3::new(0.5, 1.0, 1.0));
        let pusher = Pusher {
            area,
            direction: IVec3::X,
            carry: Some(carry_layer(&area)),
            launch: false,
        };
        let mut body = player(Vec3::new(0.2, 1.0, 0.5));
        assert!(push_body(&Floor, &parameters.collision, &[pusher], &mut body));
        assert!((body.position.x - 0.7).abs() < 1e-5 && (body.position.y - 1.0).abs() < 1e-5, "{}", body.position);
    }

    fn shapes_while_moving(facing: crate::core::math::enums::block_face::BlockFace) -> Vec<Option<(Vec3, Vec3)>> {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let stone = blocks.get_block_id(chorus_vanilla_data::block_id::STONE).unwrap();
        let piston = IVec3::new(3, 0, 0);
        let mut active = ActivePiston {
            dimension: DimensionId(0),
            motion: PistonMotion {
                piston,
                facing,
                expanding: true,
                sticky: false,
                blocks: vec![(piston + facing.offset() * 2, stone)],
            },
            last_progress: 0.0,
            progress: 0.0,
        };
        let mut seen = Vec::new();
        while !active.finished() {
            active.step();
            active.shapes(&blocks, |_, shape| seen.push(shape));
        }
        seen
    }

    #[test]
    fn a_moving_block_collides_as_the_union_of_its_floored_draw_cells() {
        use crate::core::math::enums::block_face::BlockFace;
        let east = shapes_while_moving(BlockFace::East);
        assert_eq!(
            east,
            vec![Some((Vec3::new(4.0, 0.0, 0.0), Vec3::new(5.0, 1.0, 1.0))), Some((Vec3::new(4.0, 0.0, 0.0), Vec3::new(6.0, 1.0, 1.0)))]
        );
        let west = shapes_while_moving(BlockFace::West);
        assert_eq!(
            west,
            vec![Some((Vec3::new(1.0, 0.0, 0.0), Vec3::new(3.0, 1.0, 1.0))), Some((Vec3::new(1.0, 0.0, 0.0), Vec3::new(2.0, 1.0, 1.0)))]
        );
    }

    #[test]
    fn a_slime_block_launches_what_it_pushes() {
        let parameters = crate::movement::profile::vanilla::parameters();
        let pusher = Pusher {
            area: Aabb::new(Vec3::new(0.0, 0.5, 0.0), Vec3::new(1.0, 1.5, 1.0)),
            direction: IVec3::Y,
            carry: None,
            launch: true,
        };
        let mut body = player(Vec3::new(0.5, 1.0, 0.5));
        push_body(&Floor, &parameters.collision, &[pusher], &mut body);
        assert_eq!(body.velocity, Vec3::Y);
        assert!((body.position.y - 1.5).abs() < 1e-5 && !body.on_ground);
    }
}
