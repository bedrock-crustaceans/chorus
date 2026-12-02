use bevy_ecs::message::Message;
use bevy_ecs::prelude::Entity;
use glam::Vec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Audience {
    Player(Entity),
    Dimension(i32),
    Nearby { dimension: i32, radius: f32 },
}

impl Audience {
    pub fn reaches(&self, player: Entity, dimension: i32, eye: Vec3, origin: Vec3) -> bool {
        match *self {
            Self::Player(target) => target == player,
            Self::Dimension(target) => target == dimension,
            Self::Nearby { dimension: target, radius } => target == dimension && eye.distance_squared(origin) <= radius * radius,
        }
    }
}

#[derive(Message, Clone, Debug)]
pub struct PlaySoundMessage {
    pub audience: Audience,
    pub name: String,
    pub position: Vec3,
    pub volume: f32,
    pub pitch: f32,
}

impl PlaySoundMessage {
    pub fn new(audience: Audience, name: impl Into<String>, position: Vec3) -> Self {
        Self {
            audience,
            name: name.into(),
            position,
            volume: 1.0,
            pitch: 1.0,
        }
    }

    pub fn volume(mut self, volume: f32) -> Self {
        self.volume = volume;
        self
    }

    pub fn pitch(mut self, pitch: f32) -> Self {
        self.pitch = pitch;
        self
    }
}

#[derive(Message, Clone, Debug)]
pub struct ParticleMessage {
    pub audience: Audience,
    pub effect: String,
    pub position: Vec3,
}

impl ParticleMessage {
    pub fn new(audience: Audience, effect: impl Into<String>, position: Vec3) -> Self {
        Self {
            audience,
            effect: effect.into(),
            position,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::world::World;

    #[test]
    fn an_audience_picks_who_hears_it() {
        let mut world = World::new();
        let (near, far) = (world.spawn_empty().id(), world.spawn_empty().id());
        let origin = Vec3::ZERO;
        let nearby = Audience::Nearby { dimension: 0, radius: 16.0 };
        assert!(nearby.reaches(near, 0, Vec3::new(10.0, 0.0, 0.0), origin));
        assert!(!nearby.reaches(far, 0, Vec3::new(20.0, 0.0, 0.0), origin));
        assert!(!nearby.reaches(near, 1, Vec3::ZERO, origin));
        assert!(Audience::Player(near).reaches(near, 1, Vec3::splat(100.0), origin));
        assert!(!Audience::Player(near).reaches(far, 0, Vec3::ZERO, origin));
        assert!(Audience::Dimension(1).reaches(far, 1, Vec3::splat(100.0), origin));
    }
}
