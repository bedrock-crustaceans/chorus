use crate::form::PendingForms;
use crate::movement::Landing;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::PlayerFlags;
use crate::player::movement::MovementAbilities;
use crate::protocol::{BedrockProtocol, PacketReceived};
use bedrock::protocol::v2193::packets::PlayerAuthInputPacket;
use bevy_ecs::prelude::{Component, MessageReader, Query, With};
use glam::Vec3;

#[derive(Component, Default, Clone, Copy, Debug, PartialEq)]
pub struct Locomotion {
    pub grounded: bool,
    pub simulated: bool,
    travelled: f32,
    landing: Option<Landing>,
}

impl Locomotion {
    pub fn land(&mut self, landing: Landing) {
        self.landing = Some(landing);
    }

    pub fn take_landing(&mut self) -> Option<Landing> {
        self.landing.take()
    }

    pub fn travel(&mut self, from: Vec3, to: Vec3) {
        self.travelled += (to - from).with_y(0.0).length();
    }

    pub fn take_travelled(&mut self) -> f32 {
        std::mem::take(&mut self.travelled)
    }
}

pub const CHEST_ARMOR_SLOT: usize = 1;
pub const FEET_ARMOR_SLOT: usize = 3;

pub fn stop_gliding_without_ability(
    mut inputs: MessageReader<PacketReceived<PlayerAuthInputPacket<BedrockProtocol>>>,
    mut players: Query<(&Session, &mut PlayerFlags, &MovementAbilities), With<PendingForms>>,
) {
    for ev in inputs.read() {
        let Ok((session, mut flags, abilities)) = players.get_mut(ev.entity) else { continue };
        if session.get_state() == SessionState::Play && flags.gliding && !abilities.can_glide {
            flags.gliding = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn travel_sums_horizontal_distance_and_is_taken_once() {
        let mut locomotion = Locomotion::default();
        locomotion.travel(Vec3::new(0.0, 64.0, 0.0), Vec3::new(3.0, 70.0, 4.0));
        locomotion.travel(Vec3::new(3.0, 70.0, 4.0), Vec3::new(3.0, 60.0, 4.0));
        assert_eq!(locomotion.take_travelled(), 5.0);
        assert_eq!(locomotion.take_travelled(), 0.0);
    }
}
