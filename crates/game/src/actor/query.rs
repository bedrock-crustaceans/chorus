use crate::actor::history::BodyHistory;
use crate::actor::locomotion::{ArmorKnockbackResistance, MobMovement};
use crate::actor::physics::Physics;
use crate::entity::components::transform::Transform;
use crate::math::Aabb;
use crate::movement::ActorSize;
use crate::player::movement::AuthoritativeMovement;
use crate::player::{PLAYER_EYE_HEIGHT, PendingTeleport, Player, TeleportOptions};
use bevy_ecs::prelude::*;
use bevy_ecs::query::QueryData;
use glam::Vec3;

#[derive(QueryData)]
#[query_data(mutable)]
pub struct Actor {
    pub entity: Entity,
    pub transform: &'static mut Transform,
    pub movement: Option<&'static mut AuthoritativeMovement>,
    pub mob: Option<&'static MobMovement>,
    pub armor: Option<&'static ArmorKnockbackResistance>,
    pub physics: Option<&'static Physics>,
    pub pending: Option<&'static mut PendingTeleport>,
    pub history: Option<&'static mut BodyHistory>,
    pub player: Has<Player>,
}

#[derive(QueryData)]
pub struct ActorView {
    pub entity: Entity,
    pub transform: &'static Transform,
    pub movement: Option<&'static AuthoritativeMovement>,
    pub mob: Option<&'static MobMovement>,
    pub armor: Option<&'static ArmorKnockbackResistance>,
    pub physics: Option<&'static Physics>,
    pub player: Has<Player>,
}

impl ActorViewItem<'_, '_> {
    pub fn position(&self) -> Vec3 {
        self.transform.position
    }

    pub fn velocity(&self) -> Vec3 {
        match self.movement {
            Some(movement) => movement.state.velocity,
            None => self.transform.velocity,
        }
    }

    pub fn is_player(&self) -> bool {
        self.player
    }

    pub fn dimensions(&self) -> Option<ActorSize> {
        if let Some(movement) = self.movement {
            return Some(movement.state.dimensions);
        }
        if let Some(mob) = self.mob {
            return Some(mob.state.dimensions);
        }
        if let Some(physics) = self.physics {
            return Some(ActorSize {
                half_width: physics.width * 0.5,
                height: physics.height,
                eye_height: 0.0,
                breathing_height: physics.height,
            });
        }
        self.player.then(ActorSize::default)
    }

    pub fn eye(&self) -> Vec3 {
        if self.player {
            return self.transform.position;
        }
        self.transform.position + Vec3::Y * self.dimensions().map_or(0.0, |dimensions| dimensions.eye_height)
    }

    pub fn feet(&self) -> Vec3 {
        if self.player {
            return self.transform.position - Vec3::Y * self.dimensions().map_or(0.0, |dimensions| dimensions.eye_height);
        }
        self.transform.position
    }

    pub fn centre(&self) -> Vec3 {
        self.feet() + Vec3::Y * self.dimensions().map_or(0.0, |dimensions| dimensions.height * 0.5)
    }

    pub fn aabb(&self) -> Option<Aabb> {
        self.dimensions().map(|dimensions| Aabb::from_feet(self.feet(), dimensions.half_width, dimensions.height))
    }

    pub fn resistance(&self) -> f32 {
        self.mob.map(|mob| mob.knockback_resistance).or(self.armor.map(|armor| armor.0)).unwrap_or(0.0)
    }
}

impl ActorReadOnlyItem<'_, '_> {
    pub fn view(&self) -> ActorViewItem<'_, '_> {
        ActorViewItem {
            entity: self.entity,
            transform: self.transform,
            movement: self.movement,
            mob: self.mob,
            armor: self.armor,
            physics: self.physics,
            player: self.player,
        }
    }
}

impl ActorItem<'_, '_> {
    pub fn view(&self) -> ActorViewItem<'_, '_> {
        ActorViewItem {
            entity: self.entity,
            transform: &self.transform,
            movement: self.movement.as_deref(),
            mob: self.mob,
            armor: self.armor,
            physics: self.physics,
            player: self.player,
        }
    }

    pub fn knockback(&mut self, velocity: Vec3) {
        match self.movement.as_deref_mut() {
            Some(movement) => movement.knockback(velocity),
            None => {
                if self.transform.velocity != velocity {
                    self.transform.velocity = velocity;
                }
            }
        }
    }

    pub fn push(&mut self, delta: Vec3) {
        let velocity = self.view().velocity() + delta;
        self.knockback(velocity);
    }

    pub fn teleport(&mut self, feet: Vec3, options: TeleportOptions) {
        if let Some(rotation) = options.rotation {
            self.transform.rotation = rotation;
        }
        if let Some(history) = self.history.as_deref_mut() {
            history.clear();
        }
        if !self.player {
            self.transform.position = feet;
            return;
        }
        let eye = feet + Vec3::Y * self.view().dimensions().map_or(PLAYER_EYE_HEIGHT, |dimensions| dimensions.eye_height);
        self.transform.position = eye;
        if let Some(pending) = self.pending.as_deref_mut() {
            pending.announce(eye, self.transform.rotation);
            if let Some(movement) = self.movement.as_deref_mut() {
                movement.halt_at(eye);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::OutgoingTeleport;
    use crate::player::movement::input_queue::InputQueue;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;
    use glam::Vec2;

    fn player() -> AuthoritativeMovement {
        AuthoritativeMovement::new(Vec3::ZERO, InputQueue::new(4, 4))
    }

    fn knock(world: &mut World, entity: Entity, velocity: Vec3) {
        world
            .run_system_once(move |mut bodies: Query<Actor>| {
                bodies.get_mut(entity).unwrap().knockback(velocity);
            })
            .unwrap();
    }

    fn push(world: &mut World, entity: Entity, delta: Vec3) {
        world
            .run_system_once(move |mut bodies: Query<Actor>| {
                bodies.get_mut(entity).unwrap().push(delta);
            })
            .unwrap();
    }

    #[test]
    fn a_mob_and_a_player_take_the_same_call() {
        let mut world = World::new();
        let mob = world.spawn(Transform::default()).id();
        let target = world.spawn((Transform::default(), player())).id();
        for entity in [mob, target] {
            knock(&mut world, entity, Vec3::new(1.0, 2.0, 3.0));
            push(&mut world, entity, Vec3::new(0.5, 0.0, 0.0));
        }
        assert_eq!(world.get::<Transform>(mob).unwrap().velocity, Vec3::new(1.5, 2.0, 3.0));
        assert_eq!(world.get::<AuthoritativeMovement>(target).unwrap().state.velocity, Vec3::new(1.5, 2.0, 3.0));
    }

    #[test]
    fn two_knockbacks_in_one_tick_compose_into_one_motion_entry() {
        let mut world = World::new();
        let mut movement = player();
        movement.input_tick = 7;
        let entity = world.spawn((Transform::default(), movement)).id();
        push(&mut world, entity, Vec3::new(1.0, 0.0, 0.0));
        push(&mut world, entity, Vec3::new(0.0, 1.0, 0.0));
        let mut movement = world.get_mut::<AuthoritativeMovement>(entity).unwrap();
        let sent: Vec<_> = movement.motion.drain().collect();
        assert_eq!(sent, vec![(7, Vec3::new(1.0, 1.0, 0.0))]);
    }

    #[test]
    fn knockbacks_on_either_side_of_a_step_keep_their_own_input_ticks() {
        let mut world = World::new();
        let mut movement = player();
        movement.input_tick = 7;
        let entity = world.spawn((Transform::default(), movement)).id();
        push(&mut world, entity, Vec3::X);
        world.get_mut::<AuthoritativeMovement>(entity).unwrap().input_tick = 8;
        push(&mut world, entity, Vec3::Y);
        let mut movement = world.get_mut::<AuthoritativeMovement>(entity).unwrap();
        let sent: Vec<_> = movement.motion.drain().collect();
        assert_eq!(sent, vec![(7, Vec3::X), (8, Vec3::new(1.0, 1.0, 0.0))]);
    }

    #[test]
    fn resistance_comes_from_the_mob_or_the_worn_armor() {
        let mut world = World::new();
        let mob = world.spawn((Transform::default(), MobMovement::new(0.6, 1.8, 0.2, 0.4))).id();
        let armored = world.spawn((Transform::default(), player(), ArmorKnockbackResistance(0.3))).id();
        let bare = world.spawn((Transform::default(), player())).id();
        let read = |world: &mut World, entity| world.run_system_once(move |bodies: Query<Actor>| bodies.get(entity).unwrap().view().resistance()).unwrap();
        assert_eq!(read(&mut world, mob), 0.4);
        assert_eq!(read(&mut world, bare), 0.0);
        assert_eq!(read(&mut world, armored), 0.3);
    }

    fn read<T: Send + 'static>(world: &mut World, entity: Entity, read: impl Fn(&ActorViewItem) -> T + Send + Sync + 'static) -> T {
        world.run_system_once(move |actors: Query<ActorView>| read(&actors.get(entity).unwrap())).unwrap()
    }

    #[test]
    fn a_standing_player_is_measured_from_its_eye() {
        let mut world = World::new();
        let entity = world.spawn((Player, Transform::at(Vec3::new(1.0, 65.62, 2.0)), player())).id();
        assert_eq!(read(&mut world, entity, |actor| actor.eye()), Vec3::new(1.0, 65.62, 2.0));
        let feet = read(&mut world, entity, |actor| actor.feet());
        assert!((feet - Vec3::new(1.0, 64.0, 2.0)).length() < 1e-4);
        let area = read(&mut world, entity, |actor| actor.aabb()).unwrap();
        assert!((area.min - Vec3::new(0.7, 64.0, 1.7)).length() < 1e-4);
        assert!((area.max - Vec3::new(1.3, 65.8, 2.3)).length() < 1e-4);
        assert!((read(&mut world, entity, |actor| actor.centre()) - Vec3::new(1.0, 64.9, 2.0)).length() < 1e-4);
    }

    #[test]
    fn a_sneaking_player_uses_its_lowered_eye_and_shorter_body() {
        let mut world = World::new();
        let mut movement = player();
        let sneaking = crate::movement::profile::vanilla::parameters().body.dimensions(crate::movement::Pose::Sneaking);
        movement.state.dimensions = sneaking;
        let entity = world.spawn((Player, Transform::at(Vec3::new(0.0, 64.0 + sneaking.eye_height, 0.0)), movement)).id();
        assert!((read(&mut world, entity, |actor| actor.feet()) - Vec3::new(0.0, 64.0, 0.0)).length() < 1e-4);
        let area = read(&mut world, entity, |actor| actor.aabb()).unwrap();
        assert!((area.max.y - (64.0 + sneaking.height)).abs() < 1e-4);
        assert!(area.max.y < 65.8);
    }

    #[test]
    fn a_mob_is_measured_from_its_feet() {
        let mut world = World::new();
        let entity = world.spawn((Transform::at(Vec3::new(5.0, 70.0, 5.0)), MobMovement::new(0.6, 1.8, 0.2, 0.0))).id();
        assert_eq!(read(&mut world, entity, |actor| actor.feet()), Vec3::new(5.0, 70.0, 5.0));
        assert_eq!(read(&mut world, entity, |actor| actor.eye()), Vec3::new(5.0, 71.8, 5.0));
        assert_eq!(read(&mut world, entity, |actor| actor.centre()), Vec3::new(5.0, 70.9, 5.0));
        let area = read(&mut world, entity, |actor| actor.aabb()).unwrap();
        assert_eq!(area.min, Vec3::new(4.7, 70.0, 4.7));
        assert_eq!(area.max, Vec3::new(5.3, 71.8, 5.3));
    }

    #[test]
    fn an_entity_without_a_body_has_no_box() {
        let mut world = World::new();
        let entity = world.spawn(Transform::at(Vec3::new(1.0, 2.0, 3.0))).id();
        assert_eq!(read(&mut world, entity, |actor| actor.feet()), Vec3::new(1.0, 2.0, 3.0));
        assert!(read(&mut world, entity, |actor| actor.aabb()).is_none());
    }

    fn teleport(world: &mut World, entity: Entity, feet: Vec3, options: TeleportOptions) {
        world.run_system_once(move |mut actors: Query<Actor>| actors.get_mut(entity).unwrap().teleport(feet, options)).unwrap();
    }

    #[test]
    fn a_teleported_player_moves_to_the_eye_and_queues_one_packet() {
        let mut world = World::new();
        let entity = world.spawn((Player, Transform::default(), player(), PendingTeleport::default())).id();
        let options = TeleportOptions::face_yaw(90.0);
        teleport(&mut world, entity, Vec3::new(1.0, 70.0, 2.0), options);
        let eye = Vec3::new(1.0, 70.0 + ActorSize::default().eye_height, 2.0);
        let transform = world.get::<Transform>(entity).unwrap();
        assert_eq!((transform.position, transform.rotation), (eye, Vec2::new(0.0, 90.0)));
        let mut pending = world.get_mut::<PendingTeleport>(entity).unwrap();
        assert_eq!(pending.destination(), Some(eye));
        let sent: Vec<_> = pending.drain_outgoing().collect();
        assert_eq!(sent, vec![OutgoingTeleport { eye, rotation: Vec2::new(0.0, 90.0) }]);
        assert_eq!(pending.drain_outgoing().count(), 0);
    }

    #[test]
    fn a_sneaking_player_is_teleported_by_its_current_eye_height() {
        let mut world = World::new();
        let mut movement = player();
        let sneaking = crate::movement::profile::vanilla::parameters().body.dimensions(crate::movement::Pose::Sneaking);
        movement.state.dimensions = sneaking;
        let entity = world.spawn((Player, Transform::default(), movement, PendingTeleport::default())).id();
        teleport(&mut world, entity, Vec3::new(0.0, 70.0, 0.0), TeleportOptions::default());
        assert_eq!(world.get::<Transform>(entity).unwrap().position.y, 70.0 + sneaking.eye_height);
        assert!((read(&mut world, entity, |actor| actor.feet().y) - 70.0).abs() < 1e-4);
    }

    #[test]
    fn a_teleport_without_a_rotation_keeps_the_current_view() {
        let mut world = World::new();
        let transform = Transform {
            rotation: Vec2::new(15.0, 120.0),
            ..Transform::default()
        };
        let entity = world.spawn((Player, transform, player(), PendingTeleport::default())).id();
        teleport(&mut world, entity, Vec3::new(0.0, 70.0, 0.0), TeleportOptions::default());
        let mut pending = world.get_mut::<PendingTeleport>(entity).unwrap();
        let sent: Vec<_> = pending.drain_outgoing().collect();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].rotation, Vec2::new(15.0, 120.0));
    }

    #[test]
    fn a_teleported_mob_only_has_its_transform_set() {
        let mut world = World::new();
        let entity = world.spawn((Transform::at(Vec3::ZERO), MobMovement::new(0.6, 1.8, 0.2, 0.0))).id();
        teleport(
            &mut world,
            entity,
            Vec3::new(4.0, 80.0, 4.0),
            TeleportOptions {
                rotation: Some(Vec2::new(10.0, 20.0)),
            },
        );
        let transform = world.get::<Transform>(entity).unwrap();
        assert_eq!((transform.position, transform.rotation), (Vec3::new(4.0, 80.0, 4.0), Vec2::new(10.0, 20.0)));
        assert!(world.get::<PendingTeleport>(entity).is_none());
    }
}
