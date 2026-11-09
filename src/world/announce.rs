use crate::level::world_state::{Difficulty, RuleValue};
use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::gamemode::Gamemode;
use bedrock::protocol::v662::enums::{Difficulty as NetworkDifficulty, SpawnPositionType};
use bedrock::protocol::v662::packets::{GameRulesChangedPacket, SetDefaultGameTypePacket, SetDifficultyPacket, SetSpawnPositionPacket};
use bedrock::protocol::v844::types::{GameRuleChanged, GameRulesChangedPacketData, Type};
use bedrock::protocol::v944::types::NetworkBlockPosition;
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

fn spawn_position(spawn_position_type: SpawnPositionType, position: IVec3, dimension: i32) -> BedrockProtocol {
    let block = || NetworkBlockPosition {
        x: position.x,
        y: position.y,
        z: position.z,
    };
    BedrockProtocol::SetSpawnPositionPacket(
        SetSpawnPositionPacket {
            spawn_position_type,
            block_position: block(),
            dimension_type: dimension,
            spawn_block_pos: block(),
        }
        .into(),
    )
}

pub fn world_spawn_changed(position: IVec3, dimension: i32) -> BedrockProtocol {
    spawn_position(SpawnPositionType::WorldSpawn, position, dimension)
}

pub fn player_spawn_changed(position: IVec3, dimension: i32) -> BedrockProtocol {
    spawn_position(SpawnPositionType::PlayerRespawn, position, dimension)
}
