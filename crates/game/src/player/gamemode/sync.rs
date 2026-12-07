use crate::command::permission::CommandPermission;
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::network::session::Session;
use crate::player::gamemode::{Flight, FlySpeed, Gamemode, MayFly};
use crate::protocol::BedrockProtocol;
use bedrock::protocol::v662::enums::GameType;
use bedrock::protocol::v662::packets::SetActorDataPacket;
use bedrock::protocol::v662::packets::SetPlayerGameTypePacket;
use bedrock::protocol::v662::packets::UpdateAbilitiesPacket;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v662::types::DataItem;
use bedrock::protocol::v662::types::PropertySyncData;
use bedrock::protocol::v776::enums::AbilitiesIndex;
use bedrock::protocol::v776::types::SerializedAbilitiesData;
use bedrock::protocol::v776::types::SerializedAbilitiesLayer;
use bedrock::protocol::v776::types::SerializedLayer;
use bedrock::protocol::v924::enums::ActorDataIDs;
use bedrock::protocol::v2168::enums::ActorFlags;
use bedrock::protocol::v2168::enums::DataItemType;
use bedrock::protocol::v2168::enums::PlayerPositionMode;
use bedrock::protocol::v2168::packets::MovePlayerPacket;
use bedrock::protocol::v2168::types::MovePlayerTeleportData;
use bevy_ecs::prelude::*;
use chorus_core::permission::PermissionLevel;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SentGamemode(pub Gamemode);

impl FlySpeed {
    const BASE_HORIZONTAL: f32 = 0.05;
    const BASE_VERTICAL: f32 = 1.0;

    fn horizontal_ability(&self) -> f32 {
        Self::BASE_HORIZONTAL * self.horizontal
    }
    fn vertical_ability(&self) -> f32 {
        Self::BASE_VERTICAL * self.vertical
    }
}

impl Gamemode {
    pub fn game_type(&self) -> GameType {
        match self {
            Self::Survival => GameType::Survival,
            Self::Creative => GameType::Creative,
            Self::Adventure => GameType::Adventure,
            Self::Spectator => GameType::Spectator,
        }
    }
    fn ability_values(&self, flight: Flight, flying: bool) -> u32 {
        let bit = |ability: AbilitiesIndex| 1u32 << ability as u32;
        let mut values = 0;
        if flight.allowed {
            values |= bit(AbilitiesIndex::MayFly);
            if flying {
                values |= bit(AbilitiesIndex::Flying);
            }
        }
        if !self.has_collision() {
            values |= bit(AbilitiesIndex::NoClip);
        }
        if self.invulnerable() {
            values |= bit(AbilitiesIndex::Invulnerable);
        }
        if *self == Self::Creative {
            values |= bit(AbilitiesIndex::Instabuild);
        }
        if self.allows_editing() {
            values |= bit(AbilitiesIndex::Build) | bit(AbilitiesIndex::Mine);
        }
        if self.allows_interaction() {
            values |= bit(AbilitiesIndex::DoorsAndSwitches) | bit(AbilitiesIndex::OpenContainers) | bit(AbilitiesIndex::AttackPlayers) | bit(AbilitiesIndex::AttackMobs);
        }
        values
    }
    pub fn actor_flags(&self) -> i64 {
        let mut flags = (1i64 << ActorFlags::HasGravity as i64) | (1i64 << ActorFlags::Breathing as i64) | (1i64 << ActorFlags::CanWalk as i64) | (1i64 << ActorFlags::CanClimb as i64);
        if self.has_collision() {
            flags |= 1i64 << ActorFlags::HasCollision as i64;
        } else {
            flags |= 1i64 << ActorFlags::Silent as i64;
        }
        flags
    }
    pub fn actor_flag_bits(&self) -> u128 {
        self.actor_flags() as u128
    }
    /// The abilities the client should run with in this mode. Pass `flying` when the player should
    /// already be in the air, a spectator always is.
    pub fn abilities_packet(&self, actor: &ActorId, permission: PermissionLevel, flight: Flight, flying: Option<bool>, fly_speed: FlySpeed) -> BedrockProtocol {
        let bit = |ability: AbilitiesIndex| 1u32 << ability as u32;
        let abilities_set = if flying.is_some() { 0xFFFFF } else { 0xFFFFF & !bit(AbilitiesIndex::Flying) };
        let mut layers = vec![
            SerializedLayer {
                serialized_layer: SerializedAbilitiesLayer::Base,
                abilities_set,
                ability_values: self.ability_values(flight, flying.unwrap_or(false)),
                fly_speed: FlySpeed::BASE_HORIZONTAL,
                vertical_fly_speed: FlySpeed::BASE_VERTICAL,
                walk_speed: 0.1,
            },
            SerializedLayer {
                serialized_layer: SerializedAbilitiesLayer::Commands,
                abilities_set: bit(AbilitiesIndex::FlySpeed) | bit(AbilitiesIndex::VerticalFlySpeed),
                ability_values: 0,
                fly_speed: fly_speed.horizontal_ability(),
                vertical_fly_speed: fly_speed.vertical_ability(),
                walk_speed: 0.1,
            },
        ];
        if flight.held {
            layers.push(SerializedLayer {
                serialized_layer: SerializedAbilitiesLayer::Spectator,
                abilities_set: bit(AbilitiesIndex::Flying),
                ability_values: bit(AbilitiesIndex::Flying),
                fly_speed: FlySpeed::BASE_HORIZONTAL,
                vertical_fly_speed: FlySpeed::BASE_VERTICAL,
                walk_speed: 0.1,
            });
        }
        BedrockProtocol::UpdateAbilitiesPacket(
            UpdateAbilitiesPacket {
                data: SerializedAbilitiesData {
                    target_player_raw_id: actor.unique_id,
                    player_permissions: 1,
                    command_permissions: crate::protocol::permission::command_permission_level(permission),
                    layers,
                },
            }
            .into(),
        )
    }
    pub fn actor_data_packet(&self, actor: &ActorId) -> BedrockProtocol {
        BedrockProtocol::SetActorDataPacket(
            SetActorDataPacket {
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                actor_data: vec![DataItem {
                    data_item_id: ActorDataIDs::Reserved0,
                    data_item_type: DataItemType::Int64(self.actor_flags()),
                }],
                synced_properties: PropertySyncData {
                    int_entries_list: vec![],
                    float_entries_list: vec![],
                },
                tick: 0,
            }
            .into(),
        )
    }
}

fn lift_packet(actor: &ActorId, transform: &Transform) -> BedrockProtocol {
    let position = transform.position;
    BedrockProtocol::MovePlayerPacket(
        MovePlayerPacket {
            player_runtime_id: ActorRuntimeID(actor.runtime_id),
            position: (position.x, position.y, position.z),
            rotation: (transform.rotation.x, transform.rotation.y),
            y_head_rotation: transform.rotation.y,
            position_mode: PlayerPositionMode::Teleport,
            on_ground: false,
            riding_runtime_id: ActorRuntimeID(0),
            teleport_data: Some(MovePlayerTeleportData {
                teleportation_cause: 0,
                source_actor_type: 0,
            }),
            tick: 0,
        }
        .into(),
    )
}

type GamemodeSubject = (
    &'static Gamemode,
    &'static mut SentGamemode,
    &'static mut Session,
    &'static ActorId,
    &'static Transform,
    &'static FlySpeed,
    &'static CommandPermission,
    Option<&'static MayFly>,
);

pub fn sync_gamemode(mut players: Query<GamemodeSubject, Changed<Gamemode>>) {
    for (gamemode, mut sent, mut session, actor, transform, fly_speed, permission, may_fly) in &mut players {
        if sent.0 == *gamemode {
            continue;
        }
        let previous = sent.0;
        sent.0 = *gamemode;

        session.send(BedrockProtocol::SetPlayerGameTypePacket(
            SetPlayerGameTypePacket {
                player_game_type: gamemode.game_type(),
            }
            .into(),
        ));

        let flight = Flight::of(gamemode, may_fly);
        let flying = flight.allowed && (flight.held || !previous.has_collision());
        session.send(gamemode.abilities_packet(actor, permission.0, flight, Some(flying), *fly_speed));
        session.send(gamemode.actor_data_packet(actor));

        if !gamemode.has_collision() {
            // a client standing on the ground when it turns spectator can't sprint while flying,
            // moving it in place lifts it off the ground first
            session.send(lift_packet(actor, transform));
        }
    }
}

pub fn sync_fly_speed(mut players: Query<(&Gamemode, &mut Session, &ActorId, &FlySpeed, &CommandPermission, Option<&MayFly>), (Changed<FlySpeed>, With<SentGamemode>)>) {
    for (gamemode, mut session, actor, fly_speed, permission, may_fly) in &mut players {
        session.send(gamemode.abilities_packet(actor, permission.0, Flight::of(gamemode, may_fly), None, *fly_speed));
    }
}

type FlightSubject = (
    &'static Gamemode,
    &'static mut Session,
    &'static ActorId,
    &'static Transform,
    &'static FlySpeed,
    &'static CommandPermission,
);

pub fn sync_may_fly(
    mut granted: Query<(FlightSubject, &MayFly), (Changed<MayFly>, With<SentGamemode>)>,
    mut removed: RemovedComponents<MayFly>,
    mut revoked: Query<FlightSubject, (Without<MayFly>, With<SentGamemode>)>,
) {
    for ((gamemode, mut session, actor, transform, fly_speed, permission), may_fly) in &mut granted {
        let flight = Flight::of(gamemode, Some(may_fly));
        session.send(gamemode.abilities_packet(actor, permission.0, flight, may_fly.held.then_some(true), *fly_speed));
        if may_fly.held && gamemode.has_collision() {
            session.send(lift_packet(actor, transform));
        }
    }
    for entity in removed.read() {
        let Ok((gamemode, mut session, actor, _, fly_speed, permission)) = revoked.get_mut(entity) else {
            continue;
        };
        let flight = Flight::of(gamemode, None);
        session.send(gamemode.abilities_packet(actor, permission.0, flight, (!flight.allowed).then_some(false), *fly_speed));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layers(packet: BedrockProtocol) -> Vec<SerializedLayer> {
        let BedrockProtocol::UpdateAbilitiesPacket(packet) = packet else {
            panic!("expected an abilities packet")
        };
        packet.data.layers
    }

    fn layer(layers: &[SerializedLayer], wanted: SerializedAbilitiesLayer) -> &SerializedLayer {
        layers
            .iter()
            .find(|layer| std::mem::discriminant(&layer.serialized_layer) == std::mem::discriminant(&wanted))
            .expect("layer present")
    }

    fn packet(gamemode: Gamemode, flying: Option<bool>, fly_speed: FlySpeed) -> Vec<SerializedLayer> {
        packet_with(gamemode, None, flying, fly_speed)
    }

    fn packet_with(gamemode: Gamemode, may_fly: Option<MayFly>, flying: Option<bool>, fly_speed: FlySpeed) -> Vec<SerializedLayer> {
        let flight = Flight::of(&gamemode, may_fly.as_ref());
        layers(gamemode.abilities_packet(&ActorId { unique_id: 1, runtime_id: 1 }, PermissionLevel::Operator, flight, flying, fly_speed))
    }

    #[test]
    fn the_multiplier_sits_on_top_of_the_base_layer() {
        let layers = packet(Gamemode::Creative, Some(false), FlySpeed { horizontal: 2.0, vertical: 1.0 });
        assert_eq!(layer(&layers, SerializedAbilitiesLayer::Base).fly_speed, 0.05);
        let on_top = layer(&layers, SerializedAbilitiesLayer::Commands);
        assert_eq!(on_top.fly_speed, 0.1);
        assert_eq!(on_top.vertical_fly_speed, 1.0);
    }

    #[test]
    fn the_vertical_multiplier_scales_only_the_vertical_speed() {
        let layers = packet(Gamemode::Creative, Some(false), FlySpeed { horizontal: 1.0, vertical: 4.0 });
        let on_top = layer(&layers, SerializedAbilitiesLayer::Commands);
        assert_eq!(on_top.fly_speed, 0.05);
        assert_eq!(on_top.vertical_fly_speed, 4.0);
    }

    #[test]
    fn the_default_multiplier_matches_the_base_speed() {
        let layers = packet(Gamemode::Creative, Some(false), FlySpeed::default());
        let on_top = layer(&layers, SerializedAbilitiesLayer::Commands);
        assert_eq!(on_top.fly_speed, layer(&layers, SerializedAbilitiesLayer::Base).fly_speed);
        assert_eq!(on_top.vertical_fly_speed, layer(&layers, SerializedAbilitiesLayer::Base).vertical_fly_speed);
    }

    #[test]
    fn the_multiplier_layer_only_sets_the_speeds() {
        let bit = |ability: AbilitiesIndex| 1u32 << ability as u32;
        let layers = packet(Gamemode::Creative, Some(false), FlySpeed { horizontal: 3.0, vertical: 3.0 });
        let on_top = layer(&layers, SerializedAbilitiesLayer::Commands);
        assert_eq!(on_top.abilities_set, bit(AbilitiesIndex::FlySpeed) | bit(AbilitiesIndex::VerticalFlySpeed));
        assert_eq!(on_top.ability_values, 0);
    }

    #[test]
    fn the_base_abilities_follow_the_game_mode_whatever_the_multiplier() {
        let bit = |ability: AbilitiesIndex| 1u32 << ability as u32;
        let creative = packet(Gamemode::Creative, Some(false), FlySpeed { horizontal: 5.0, vertical: 5.0 });
        assert_ne!(layer(&creative, SerializedAbilitiesLayer::Base).ability_values & bit(AbilitiesIndex::MayFly), 0);
        let survival = packet(Gamemode::Survival, Some(false), FlySpeed { horizontal: 5.0, vertical: 5.0 });
        assert_eq!(layer(&survival, SerializedAbilitiesLayer::Base).ability_values & bit(AbilitiesIndex::MayFly), 0);
    }

    #[test]
    fn leaving_flight_unspecified_keeps_it_out_of_the_base_layer() {
        let flying = 1u32 << AbilitiesIndex::Flying as u32;
        let unspecified = packet(Gamemode::Creative, None, FlySpeed::default());
        assert_eq!(layer(&unspecified, SerializedAbilitiesLayer::Base).abilities_set & flying, 0);
        let specified = packet(Gamemode::Creative, Some(true), FlySpeed::default());
        let base = layer(&specified, SerializedAbilitiesLayer::Base);
        assert_ne!(base.abilities_set & flying, 0);
        assert_ne!(base.ability_values & flying, 0);
    }

    #[test]
    fn a_spectator_is_held_in_flight_by_the_spectator_layer() {
        let flying = 1u32 << AbilitiesIndex::Flying as u32;
        let spectator = packet(Gamemode::Spectator, None, FlySpeed::default());
        let held = layer(&spectator, SerializedAbilitiesLayer::Spectator);
        assert_eq!((held.abilities_set, held.ability_values), (flying, flying));
        let creative = packet(Gamemode::Creative, None, FlySpeed::default());
        assert!(!creative.iter().any(|layer| matches!(layer.serialized_layer, SerializedAbilitiesLayer::Spectator)));
    }

    #[test]
    fn may_fly_lets_any_game_mode_fly() {
        let may_fly = 1u32 << AbilitiesIndex::MayFly as u32;
        for mode in [Gamemode::Survival, Gamemode::Adventure] {
            let granted = packet_with(mode, Some(MayFly::default()), None, FlySpeed::default());
            assert_ne!(layer(&granted, SerializedAbilitiesLayer::Base).ability_values & may_fly, 0, "{mode:?}");
            assert!(!granted.iter().any(|layer| matches!(layer.serialized_layer, SerializedAbilitiesLayer::Spectator)), "{mode:?}");
        }
    }

    #[test]
    fn held_flight_keeps_an_adventure_player_in_the_air() {
        let flying = 1u32 << AbilitiesIndex::Flying as u32;
        let layers = packet_with(Gamemode::Adventure, Some(MayFly { held: true }), Some(true), FlySpeed::default());
        let base = layer(&layers, SerializedAbilitiesLayer::Base);
        assert_ne!(base.ability_values & flying, 0);
        let held = layer(&layers, SerializedAbilitiesLayer::Spectator);
        assert_eq!((held.abilities_set, held.ability_values), (flying, flying));
    }

    #[test]
    fn every_game_mode_lets_the_client_walk_and_climb() {
        for mode in [Gamemode::Survival, Gamemode::Creative, Gamemode::Adventure, Gamemode::Spectator] {
            let flags = mode.actor_flags();
            assert_ne!(flags & (1i64 << ActorFlags::CanClimb as i64), 0, "{mode:?}");
            assert_ne!(flags & (1i64 << ActorFlags::CanWalk as i64), 0, "{mode:?}");
        }
    }
}
