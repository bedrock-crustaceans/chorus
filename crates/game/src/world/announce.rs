use crate::level::DimensionId;
use crate::level::level::Level;
use crate::level::world_state::{Difficulty, RuleValue, WorldState};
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
use bevy_ecs::prelude::{Local, Query, Res};
use bevy_ecs::world::World;
use glam::IVec3;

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

pub fn broadcast_rule_changes(state: Res<WorldState>, mut known: Local<Option<Vec<(&'static str, RuleValue)>>>, mut sessions: Query<&mut Session>) {
    if !state.is_changed() && known.is_some() {
        return;
    }
    let rules = state.rule_list();
    let changed = known.as_deref().map_or_else(Vec::new, |before| changed_rules(before, &rules));
    *known = Some(rules);
    if changed.is_empty() {
        return;
    }
    let packet = game_rules_changed(&changed);
    for mut session in &mut sessions {
        if session.get_state() == SessionState::Play {
            session.send(packet.clone());
        }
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

fn spawn_position(level: &Level, spawn_position_type: SpawnPositionType, position: IVec3, dimension: DimensionId) -> BedrockProtocol {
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

pub fn world_spawn_changed(level: &Level, position: IVec3, dimension: DimensionId) -> BedrockProtocol {
    spawn_position(level, SpawnPositionType::WorldSpawn, position, dimension)
}

pub fn player_spawn_changed(level: &Level, position: IVec3, dimension: DimensionId) -> BedrockProtocol {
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
}
