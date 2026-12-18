use crate::level::world_state::{Difficulty, RuleValue, WorldState};
use crate::level::{DimensionAccess, DimensionId, LevelOf, LevelStates, levels};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::gamemode::Gamemode;
use crate::protocol::BedrockProtocol;
use bedrock::protocol::v662::enums::Difficulty as NetworkDifficulty;
use bedrock::protocol::v662::enums::SpawnPositionType;
use bedrock::protocol::v662::packets::GameRulesChangedPacket;
use bedrock::protocol::v662::packets::SetDefaultGameTypePacket;
use bedrock::protocol::v662::packets::SetDifficultyPacket;
use bedrock::protocol::v662::packets::SetSpawnPositionPacket;
use bedrock::protocol::v844::types::GameRuleChanged;
use bedrock::protocol::v844::types::GameRulesChangedPacketData;
use bedrock::protocol::v844::types::Type;
use bedrock::protocol::v944::types::NetworkBlockPosition;
use bevy_ecs::change_detection::DetectChanges;
use bevy_ecs::prelude::{Changed, Component, Entity, Local, Query, Ref};
use bevy_ecs::world::World;
use glam::IVec3;
use std::collections::HashMap;

pub fn broadcast(world: &mut World, packet: BedrockProtocol) {
    for mut session in world.query::<&mut Session>().iter_mut(world) {
        if session.get_state() == SessionState::Play {
            session.send(packet.clone());
        }
    }
}

pub fn network_difficulty(difficulty: Difficulty) -> NetworkDifficulty {
    match difficulty {
        Difficulty::Peaceful => NetworkDifficulty::Peaceful,
        Difficulty::Easy => NetworkDifficulty::Easy,
        Difficulty::Normal => NetworkDifficulty::Normal,
        Difficulty::Hard => NetworkDifficulty::Hard,
    }
}

pub fn game_rules_changed(rules: &[(&str, RuleValue)]) -> BedrockProtocol {
    let rules_list = rules
        .iter()
        .map(|(name, value)| GameRuleChanged {
            rule_name: (*name).to_owned(),
            can_be_modified_by_player: true,
            rule_type: match value {
                RuleValue::Bool(value) => Type::Bool(*value),
                RuleValue::Int(value) => Type::Int(*value),
            },
        })
        .collect();
    BedrockProtocol::GameRulesChangedPacket(
        GameRulesChangedPacket {
            rules_data: GameRulesChangedPacketData { rules_list },
        }
        .into(),
    )
}

pub fn changed_rules(before: &[(&'static str, RuleValue)], after: &[(&'static str, RuleValue)]) -> Vec<(&'static str, RuleValue)> {
    after.iter().filter(|rule| !before.contains(rule)).copied().collect()
}

pub fn broadcast_in_level(world: &mut World, level: Entity, packet: BedrockProtocol) {
    let members: Vec<Entity> = world
        .query::<(Entity, &DimensionId)>()
        .iter(world)
        .filter(|(_, dimension)| levels::level_of(world, **dimension) == Some(level))
        .map(|(entity, _)| entity)
        .collect();
    for entity in members {
        if let Some(mut session) = world.get_mut::<Session>(entity)
            && session.get_state() == SessionState::Play
        {
            session.send(packet.clone());
        }
    }
}

type KnownRules = HashMap<Entity, Vec<(&'static str, RuleValue)>>;

pub fn broadcast_rule_changes(levels: Query<(Entity, Ref<WorldState>)>, level_of: LevelOf, mut known: Local<KnownRules>, mut sessions: Query<(&mut Session, &DimensionId)>) {
    known.retain(|level, _| levels.contains(*level));
    for (level, state) in &levels {
        if !state.is_changed() && known.contains_key(&level) {
            continue;
        }
        let rules = state.rule_list();
        let changed = known.get(&level).map_or_else(Vec::new, |before| changed_rules(before, &rules));
        known.insert(level, rules);
        if changed.is_empty() {
            continue;
        }
        let packet = game_rules_changed(&changed);
        for (mut session, dimension) in &mut sessions {
            if session.get_state() == SessionState::Play && level_of.get(*dimension) == Some(level) {
                session.send(packet.clone());
            }
        }
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SentLevel(pub Entity);

pub fn resend_level_state(mut players: Query<(&mut Session, &DimensionId, &mut SentLevel), Changed<DimensionId>>, states: LevelStates) {
    for (mut session, dimension, mut sent) in &mut players {
        let Some(level) = states.level_of(*dimension) else { continue };
        let Some(state) = states.of_level(level) else { continue };
        if sent.0 == level {
            continue;
        }
        sent.0 = level;
        crate::world::time::send_time(state, &mut session);
        crate::world::weather::replace_weather(state, &mut session);
        session.send(game_rules_changed(&state.rule_list()));
    }
}

pub fn difficulty_changed(difficulty: Difficulty) -> BedrockProtocol {
    BedrockProtocol::SetDifficultyPacket(SetDifficultyPacket { difficulty: difficulty.id() as u32 }.into())
}

pub fn default_gamemode_changed(gamemode: Gamemode) -> BedrockProtocol {
    BedrockProtocol::SetDefaultGameTypePacket(
        SetDefaultGameTypePacket {
            default_game_type: gamemode.game_type(),
        }
        .into(),
    )
}

const UNDEFINED_DIMENSION: i32 = 3;

fn spawn_position(level: &dyn DimensionAccess, spawn_position_type: SpawnPositionType, position: IVec3, dimension: DimensionId) -> BedrockProtocol {
    let block = || NetworkBlockPosition {
        x: position.x,
        y: position.y,
        z: position.z,
    };
    BedrockProtocol::SetSpawnPositionPacket(
        SetSpawnPositionPacket {
            spawn_position_type,
            block_position: block(),
            dimension_type: level.network_id(dimension).unwrap_or(dimension.0),
            spawn_block_pos: block(),
        }
        .into(),
    )
}

pub fn world_spawn_changed(level: &dyn DimensionAccess, position: IVec3, dimension: DimensionId) -> BedrockProtocol {
    spawn_position(level, SpawnPositionType::WorldSpawn, position, dimension)
}

pub fn player_spawn_cleared() -> BedrockProtocol {
    let block = || NetworkBlockPosition {
        x: i32::MIN,
        y: i32::MIN,
        z: i32::MIN,
    };
    BedrockProtocol::SetSpawnPositionPacket(
        SetSpawnPositionPacket {
            spawn_position_type: SpawnPositionType::PlayerRespawn,
            block_position: block(),
            dimension_type: UNDEFINED_DIMENSION,
            spawn_block_pos: block(),
        }
        .into(),
    )
}

pub fn player_spawn_changed(level: &dyn DimensionAccess, position: IVec3, dimension: DimensionId) -> BedrockProtocol {
    spawn_position(level, SpawnPositionType::PlayerRespawn, position, dimension)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_rules_that_changed_are_announced() {
        let mut state = WorldState::default();
        let before = state.rule_list();
        state.rules.show_tags = false;
        assert_eq!(changed_rules(&before, &state.rule_list()), vec![("showtags", RuleValue::Bool(false))]);
        assert!(changed_rules(&before, &before).is_empty());
    }

    #[test]
    fn a_player_entering_another_level_is_sent_that_levels_time_and_rules() {
        use crate::world::test_levels::{FIRST, SECOND, play_session, spawn_dimension, two_levels};
        use bevy_ecs::system::RunSystemOnce;

        let (mut world, first, second) = two_levels();
        let sibling = DimensionId(1001);
        spawn_dimension(&mut world, sibling, second);
        {
            let mut state = world.get_mut::<WorldState>(second).unwrap();
            state.time = 4321;
            state.rules.keep_inventory = true;
        }
        let player = play_session(&mut world, FIRST);
        world.entity_mut(player).insert(SentLevel(first));
        world.run_system_once(resend_level_state).unwrap();
        assert!(world.get::<Session>(player).unwrap().queued().is_empty());

        world.entity_mut(player).insert(SECOND);
        world.run_system_once(resend_level_state).unwrap();
        let queued = world.get::<Session>(player).unwrap().queued();
        assert!(queued.iter().any(|packet| matches!(packet, BedrockProtocol::SetTimePacket(time) if time.time == 4321)));
        assert!(queued.iter().any(|packet| matches!(packet, BedrockProtocol::GameRulesChangedPacket(_))));
        assert_eq!(world.get::<SentLevel>(player), Some(&SentLevel(second)));

        world.get_mut::<Session>(player).unwrap().take_outgoing();
        world.entity_mut(player).insert(sibling);
        world.run_system_once(resend_level_state).unwrap();
        assert!(world.get::<Session>(player).unwrap().queued().is_empty());
    }
}
