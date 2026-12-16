use crate::level::world_state::WorldState;
use crate::level::{DimensionId, LevelOf};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::protocol::BedrockProtocol;
use bedrock::protocol::v662::packets::LevelEventPacket;
use bedrock::protocol::v766::enums::LevelEvent;
use bevy_ecs::prelude::{Entity, Local, Query, Resource};
use bevy_ecs::system::ResMut;
use rand::SeedableRng;
use rand::rngs::StdRng;
use std::collections::HashMap;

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

pub fn replace_weather(state: &WorldState, session: &mut Session) {
    let weather = &state.weather;
    for packet in [
        changes(u8::MAX, step_of(weather.rain_level), LevelEvent::StartRaining, LevelEvent::StopRaining),
        changes(u8::MAX, step_of(weather.lightning_level), LevelEvent::StartThunderstorm, LevelEvent::StopThunderstorm),
    ]
    .into_iter()
    .flatten()
    {
        session.send(packet);
    }
}

pub fn advance_weather(
    mut levels: Query<(Entity, &mut WorldState)>,
    mut rng: ResMut<WeatherRng>,
    mut sent: Local<HashMap<Entity, BroadcastSteps>>,
    level_of: LevelOf,
    mut sessions: Query<(&mut Session, &DimensionId)>,
) {
    sent.retain(|level, _| levels.contains(*level));
    let mut packets: Vec<(Entity, BedrockProtocol)> = Vec::new();
    for (level, mut state) in &mut levels {
        state.tick_weather(&mut rng.0);
        let rain = step_of(state.weather.rain_level);
        let thunder = step_of(state.weather.lightning_level);
        let steps = sent.entry(level).or_default();
        let changed = [
            changes(steps.rain, rain, LevelEvent::StartRaining, LevelEvent::StopRaining),
            changes(steps.thunder, thunder, LevelEvent::StartThunderstorm, LevelEvent::StopThunderstorm),
        ];
        packets.extend(changed.into_iter().flatten().map(|packet| (level, packet)));
        steps.rain = rain;
        steps.thunder = thunder;
    }

    for (level, packet) in packets {
        for (mut session, dimension) in &mut sessions {
            if session.get_state() == SessionState::Play && level_of.get(*dimension) == Some(level) {
                session.send(packet.clone());
            }
        }
    }
}
