use crate::level::world_state::WorldState;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::protocol::BedrockProtocol;
use bedrock::protocol::v662::packets::LevelEventPacket;
use bedrock::protocol::v766::enums::LevelEvent;
use bevy_ecs::prelude::{Local, Query, Resource};
use bevy_ecs::system::ResMut;
use rand::SeedableRng;
use rand::rngs::StdRng;

const INTENSITY_STEPS: f32 = 20.0;
const MAX_INTENSITY: f32 = 65535.0;

#[derive(Resource)]
pub struct WeatherRng(pub StdRng);

impl Default for WeatherRng {
    fn default() -> Self {
        Self(StdRng::seed_from_u64(rand::random()))
    }
}

#[derive(Default)]
pub struct BroadcastSteps {
    rain: u8,
    thunder: u8,
}

fn step_of(level: f32) -> u8 {
    (level * INTENSITY_STEPS).round() as u8
}

fn intensity(step: u8) -> i32 {
    (step as f32 / INTENSITY_STEPS * MAX_INTENSITY) as i32
}

fn level_event(event: LevelEvent, data: i32) -> BedrockProtocol {
    BedrockProtocol::LevelEventPacket(
        LevelEventPacket {
            event_id: event as i32,
            position: (0.0, 0.0, 0.0),
            data,
        }
        .into(),
    )
}

fn changes(previous: u8, current: u8, start: LevelEvent, stop: LevelEvent) -> Option<BedrockProtocol> {
    match (previous, current) {
        (previous, current) if previous == current => None,
        (_, 0) => Some(level_event(stop, 0)),
        (_, current) => Some(level_event(start, intensity(current))),
    }
}

pub fn send_weather(state: &WorldState, session: &mut Session) {
    let weather = &state.weather;
    if let Some(packet) = changes(0, step_of(weather.rain_level), LevelEvent::StartRaining, LevelEvent::StopRaining) {
        session.send(packet);
    }
    if let Some(packet) = changes(0, step_of(weather.lightning_level), LevelEvent::StartThunderstorm, LevelEvent::StopThunderstorm) {
        session.send(packet);
    }
}

pub fn advance_weather(mut state: ResMut<WorldState>, mut rng: ResMut<WeatherRng>, mut sent: Local<BroadcastSteps>, mut sessions: Query<&mut Session>) {
    state.tick_weather(&mut rng.0);

    let rain = step_of(state.weather.rain_level);
    let thunder = step_of(state.weather.lightning_level);
    let packets: Vec<BedrockProtocol> = [
        changes(sent.rain, rain, LevelEvent::StartRaining, LevelEvent::StopRaining),
        changes(sent.thunder, thunder, LevelEvent::StartThunderstorm, LevelEvent::StopThunderstorm),
    ]
    .into_iter()
    .flatten()
    .collect();
    sent.rain = rain;
    sent.thunder = thunder;

    for packet in packets {
        for mut session in &mut sessions {
            if session.get_state() == SessionState::Play {
                session.send(packet.clone());
            }
        }
    }
}
