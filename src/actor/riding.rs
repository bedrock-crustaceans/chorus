use crate::actor::locomotion::MobMovement;
use crate::actor::physics::{MovingShapes, Physics};
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::level::level::Level;
use crate::movement::vehicle::{STEERING, Seat, VehicleInputIntent, dismount_by_look, eject_position, passenger_position, ridden_travel, seat_for};
use crate::movement::{Aabb, Bounds, Driver};
use crate::player::{PLAYER_EYE_HEIGHT, PLAYER_WIDTH, PendingTeleport, Player, PlayerTeleportMessage, teleport};
use crate::registry::block_registry::BlockRegistry;
use crate::server_auth::movement::AuthoritativeMovement;
use crate::server_auth::movement::world::LevelCollision;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, Query, Res, With, Without};
use glam::{Vec2, Vec3};

const PLAYER_HEIGHT: f32 = 1.8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DismountStyle {
    LookDirection,
    Eject,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Steering {
    Passive,
    Ridden,
}

#[derive(Component, Clone, Debug)]
pub struct Rideable {
    pub seats: Vec<Seat>,
    pub controlling_seat: usize,
    pub scale: f32,
    pub dismount: DismountStyle,
    pub steering: Steering,
}

impl Rideable {
    pub fn capacity(&self) -> usize {
        self.seats.iter().map(|seat| usize::from(seat.max_riders)).max().unwrap_or(0)
    }
}

#[derive(Component, Clone, Debug, Default)]
pub struct Passengers(pub Vec<Entity>);

#[derive(Component, Clone, Copy, Debug)]
pub struct Riding {
    pub vehicle: Entity,
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct VehicleIntent(pub VehicleInputIntent);

#[derive(Message, Clone, Copy, Debug)]
pub struct MountRequest {
    pub rider: Entity,
    pub vehicle: Entity,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct DismountRequest {
    pub rider: Entity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkKind {
    Driver,
    Passenger,
    Removed,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct RideLinkMessage {
    pub vehicle: Entity,
    pub passenger: Entity,
    pub kind: LinkKind,
}

fn link_kind(rideable: &Rideable, index: usize) -> LinkKind {
    if index == rideable.controlling_seat { LinkKind::Driver } else { LinkKind::Passenger }
}

pub fn mount(
    mut requests: MessageReader<MountRequest>,
    vehicles: Query<(&Rideable, Option<&Passengers>)>,
    riders: Query<Has<Riding>>,
    mut movements: Query<&mut AuthoritativeMovement>,
    mut links: MessageWriter<RideLinkMessage>,
    mut commands: Commands,
) {
    let mut seated: Vec<(Entity, Vec<Entity>)> = Vec::new();
    for request in requests.read() {
        if request.rider == request.vehicle || riders.get(request.rider).is_ok_and(|riding| riding) {
            continue;
        }
        let Ok((rideable, passengers)) = vehicles.get(request.vehicle) else {
            continue;
        };
        let index = seated.iter().position(|(vehicle, _)| *vehicle == request.vehicle).unwrap_or_else(|| {
            seated.push((request.vehicle, passengers.map(|passengers| passengers.0.clone()).unwrap_or_default()));
            seated.len() - 1
        });
        let list = &mut seated[index].1;
        if list.contains(&request.rider) || seat_for(&rideable.seats, list.len() + 1, list.len()).is_none() {
            continue;
        }
        list.push(request.rider);
        commands.entity(request.rider).insert(Riding { vehicle: request.vehicle });
        if let Ok(mut movement) = movements.get_mut(request.rider) {
            movement.riding = true;
            movement.rider_input = None;
        }
        links.write(RideLinkMessage {
            vehicle: request.vehicle,
            passenger: request.rider,
            kind: link_kind(rideable, list.len() - 1),
        });
    }
    for (vehicle, list) in seated {
        commands.entity(vehicle).insert((Passengers(list), VehicleIntent::default()));
    }
}

type Dismounting = (
    Entity,
    &'static Riding,
    &'static mut Transform,
    &'static DimensionId,
    Option<&'static Physics>,
    Option<&'static MobMovement>,
    Has<Player>,
);
type VehicleBody = (&'static Transform, Option<&'static Physics>, Option<&'static MobMovement>, Option<&'static Rideable>);

#[allow(clippy::too_many_arguments)]
pub fn dismount(
    mut requests: MessageReader<DismountRequest>,
    level: Option<Res<Level>>,
    blocks: Res<BlockRegistry>,
    moving: Option<Res<MovingShapes>>,
    mut riders: Query<Dismounting, Without<Passengers>>,
    vehicles: Query<VehicleBody, Without<Riding>>,
    mut passenger_lists: Query<&mut Passengers>,
    mut players: Query<(&mut PendingTeleport, Option<&mut AuthoritativeMovement>)>,
    mut links: MessageWriter<RideLinkMessage>,
    mut teleports: MessageWriter<PlayerTeleportMessage>,
    mut commands: Commands,
) {
    for request in requests.read() {
        let Ok((rider, riding, mut transform, dimension, physics, mob, is_player)) = riders.get_mut(request.rider) else {
            continue;
        };
        let vehicle = riding.vehicle;
        commands.entity(rider).remove::<Riding>();
        if let Ok(mut list) = passenger_lists.get_mut(vehicle) {
            list.0.retain(|passenger| *passenger != rider);
        }
        links.write(RideLinkMessage {
            vehicle,
            passenger: rider,
            kind: LinkKind::Removed,
        });
        let bounds = body_bounds(physics, mob, is_player);
        let feet = if is_player { transform.position - Vec3::Y * PLAYER_EYE_HEIGHT } else { transform.position };
        let destination = match (level.as_deref(), vehicles.get(vehicle)) {
            (Some(level), Ok((vehicle_transform, vehicle_physics, vehicle_mob, rideable))) => {
                let world = LevelCollision {
                    level,
                    blocks: &blocks,
                    dimension: dimension.0,
                    air: Some(blocks.air()),
                    moving: moving.as_deref(),
                    collidables: &[],
                };
                let vehicle_bounds = body_bounds(vehicle_physics, vehicle_mob, false);
                let vehicle_area = Aabb::at_feet(vehicle_transform.position, vehicle_bounds);
                match rideable.map_or(DismountStyle::Eject, |rideable| rideable.dismount) {
                    DismountStyle::LookDirection => dismount_by_look(&world, &vehicle_area, vehicle_transform.position, bounds, transform.rotation.y),
                    DismountStyle::Eject => eject_position(&world, vehicle_transform.position, feet, bounds),
                }
            }
            _ => None,
        }
        .unwrap_or(feet);
        if !is_player {
            transform.position = destination;
            continue;
        }
        if let Ok((mut pending, movement)) = players.get_mut(rider) {
            if let Some(mut movement) = movement {
                movement.riding = false;
                movement.rider_input = None;
            }
            let (eye, rotation) = teleport(&mut transform, &mut pending, destination, None);
            teleports.write(PlayerTeleportMessage { entity: rider, eye, rotation });
        }
    }
}

fn body_bounds(physics: Option<&Physics>, mob: Option<&MobMovement>, is_player: bool) -> Bounds {
    let (width, height) = match (mob, physics) {
        _ if is_player => (PLAYER_WIDTH, PLAYER_HEIGHT),
        (Some(mob), _) => (mob.width, mob.height),
        (None, Some(physics)) => (physics.width, physics.height),
        (None, None) => (PLAYER_WIDTH, PLAYER_HEIGHT),
    };
    Bounds { half_width: width * 0.5, height }
}

pub fn position_passengers(vehicles: Query<(&Passengers, &Rideable, &Transform), Without<Riding>>, mut passengers: Query<&mut Transform, With<Riding>>) {
    for (list, rideable, vehicle) in &vehicles {
        for (index, passenger) in list.0.iter().enumerate() {
            let Some(seat) = seat_for(&rideable.seats, list.0.len(), index) else {
                continue;
            };
            let Ok(mut transform) = passengers.get_mut(*passenger) else {
                continue;
            };
            let position = passenger_position(vehicle.position, vehicle.rotation.y, seat.offset(rideable.scale, 0.0));
            if transform.position != position {
                transform.position = position;
            }
            if transform.velocity != Vec3::ZERO {
                transform.velocity = Vec3::ZERO;
            }
        }
    }
}

pub fn gather_vehicle_intent(mut vehicles: Query<(&Passengers, &Rideable, &mut VehicleIntent)>, riders: Query<(&Transform, Option<&AuthoritativeMovement>), With<Player>>) {
    for (list, rideable, mut intent) in &mut vehicles {
        let Some((transform, movement)) = list.0.get(rideable.controlling_seat).and_then(|rider| riders.get(*rider).ok()) else {
            intent.0 = VehicleInputIntent::default();
            continue;
        };
        let input = movement.and_then(|movement| movement.rider_input);
        let rotation = input.map_or(transform.rotation, |input| input.rotation);
        let movement_vector = input.map_or(Vec2::ZERO, |input| input.move_vector);
        intent.0 = VehicleInputIntent {
            controlled_by_player: true,
            rotation,
            local: Vec3::new(movement_vector.x, 0.0, movement_vector.y),
            ..VehicleInputIntent::default()
        };
    }
}

pub fn steer_ridden_mobs(mut mobs: Query<(&mut MobMovement, &mut Transform, &Rideable, &VehicleIntent)>) {
    for (mut mob, mut transform, rideable, intent) in &mut mobs {
        if rideable.steering != Steering::Ridden || !intent.0.controlled_by_player {
            continue;
        }
        let travel = ridden_travel(&STEERING, transform.rotation.y, &intent.0);
        transform.rotation = Vec2::new(travel.pitch, travel.yaw);
        let speed = mob.movement;
        mob.control.local = travel.local;
        if let Driver::Mob { speed: driver, .. } = &mut mob.state.driver {
            *driver = speed;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_app::App;
    use bevy_ecs::prelude::IntoScheduleConfigs;

    fn rideable() -> Rideable {
        Rideable {
            seats: vec![Seat {
                position: Vec3::new(0.0, 0.63, 0.0),
                min_riders: 0,
                max_riders: 1,
                lock_rotation: None,
            }],
            controlling_seat: 0,
            scale: 1.0,
            dismount: DismountStyle::Eject,
            steering: Steering::Ridden,
        }
    }

    fn app() -> App {
        let mut app = App::new();
        app.add_message::<MountRequest>()
            .add_message::<RideLinkMessage>()
            .add_systems(bevy_app::Update, (mount, position_passengers).chain());
        app
    }

    #[test]
    fn a_mounted_rider_sits_on_the_seat_and_is_linked_as_driver() {
        let mut app = app();
        let vehicle = app
            .world_mut()
            .spawn((
                rideable(),
                Transform {
                    position: Vec3::new(4.0, 64.0, 2.0),
                    ..Transform::default()
                },
            ))
            .id();
        let rider = app.world_mut().spawn(Transform::default()).id();
        app.world_mut().write_message(MountRequest { rider, vehicle });
        app.update();
        app.update();
        assert_eq!(app.world().get::<Transform>(rider).unwrap().position, Vec3::new(4.0, 64.63, 2.0));
        assert_eq!(app.world().get::<Passengers>(vehicle).unwrap().0, vec![rider]);
        let links: Vec<RideLinkMessage> = app.world_mut().resource_mut::<bevy_ecs::message::Messages<RideLinkMessage>>().drain().collect();
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].kind, LinkKind::Driver);
    }

    #[test]
    fn a_full_vehicle_takes_no_more_riders() {
        let mut app = app();
        let vehicle = app.world_mut().spawn((rideable(), Transform::default())).id();
        let first = app.world_mut().spawn(Transform::default()).id();
        let second = app.world_mut().spawn(Transform::default()).id();
        app.world_mut().write_message(MountRequest { rider: first, vehicle });
        app.world_mut().write_message(MountRequest { rider: second, vehicle });
        app.update();
        assert_eq!(app.world().get::<Passengers>(vehicle).unwrap().0, vec![first]);
        assert!(app.world().get::<Riding>(second).is_none());
    }

    #[test]
    fn a_player_steers_a_ridden_mob_toward_their_yaw() {
        let mut app = App::new();
        app.add_systems(bevy_app::Update, steer_ridden_mobs);
        let mob = app
            .world_mut()
            .spawn((
                MobMovement::new(0.9, 0.9, 0.25, 0.0),
                Transform::default(),
                rideable(),
                VehicleIntent(VehicleInputIntent {
                    controlled_by_player: true,
                    rotation: Vec2::new(10.0, 90.0),
                    local: Vec3::new(1.0, 0.0, 1.0),
                    ..VehicleInputIntent::default()
                }),
            ))
            .id();
        app.update();
        let transform = app.world().get::<Transform>(mob).unwrap();
        assert!((transform.rotation.y - 90.0 * 0.18 * 0.7).abs() < 1e-3, "{}", transform.rotation.y);
        assert_eq!(transform.rotation.x, 5.0);
        assert_eq!(app.world().get::<MobMovement>(mob).unwrap().control.local, Vec3::new(0.5, 0.0, 1.0));
    }
}
