use crate::actor::viewers::Hidden;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::protocol::BedrockProtocol;
use crate::protocol::PacketReceived;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use bedrock::auth::ClientData;
use bedrock::auth::client_data::{PersonaPiece, PersonaPieceTintColour, SkinAnimation};
use bedrock::protocol::v2168::enums::AnimatedTextureType;
use bedrock::protocol::v2168::enums::AnimationExpression;
use bedrock::protocol::v2168::enums::ArmSizeType;
use bedrock::protocol::v2168::packets::PlayerSkinPacket;
use bedrock::protocol::v2225::enums::PersonaPieceType;
use bedrock::protocol::v2225::types::PersonaPiecesEntry;
use bedrock::protocol::v2225::types::PieceTintColorsEntry;
use bedrock::protocol::v2225::types::SerializedSkin;
use bedrock::protocol::v2225::types::SerializedSkinAnimationFrame;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Component, Entity, Has, Query};
use uuid::Uuid;

#[derive(Component, Clone, Debug)]
pub struct PlayerAppearance {
    pub uuid: Uuid,
    pub skin: SerializedSkin<BedrockProtocol>,
    pub play_fab_id: String,
    pub device_id: String,
}

const MAX_SKIN_SIDE: u32 = 4096;
const SKIN_IMAGE_SIZES: [usize; 3] = [8192, 16384, 65536];
const MAX_ANIMATION_BYTES: usize = 64000;
const MAX_PERSONA_PIECES: usize = 29;
const DEFAULT_SKIN_GAME_VERSION: &str = "1.21.0";
const DEFAULT_SKIN_ADDRESS: &str = "127.0.0.1";
const EMPTY_GEOMETRY: &str = "null";
const DEFAULT_RESOURCE_PATCH: &str = r#"{"geometry":{"default":"geometry.humanoid.custom"}}"#;

#[derive(Message, Clone, Copy, Debug)]
pub struct PlayerSkinChanged {
    pub entity: Entity,
}

pub fn skin_is_valid(skin: &SerializedSkin<BedrockProtocol>) -> bool {
    let sides = 1..=MAX_SKIN_SIDE;
    let animation_bytes: usize = skin.animations.iter().map(|frame| frame.image_bytes.len()).sum();
    (skin.is_persona_skin || SKIN_IMAGE_SIZES.contains(&skin.skin_image_bytes.len()))
        && sides.contains(&skin.skin_image_width)
        && sides.contains(&skin.skin_image_height)
        && animation_bytes <= MAX_ANIMATION_BYTES
        && skin.persona_pieces.len() <= MAX_PERSONA_PIECES
        && skin.piece_tint_colors.len() <= skin.persona_pieces.len()
}

pub fn default_skin() -> SerializedSkin<BedrockProtocol> {
    let mut skin = PlayerAppearance::parse_skin(&ClientData::offline(DEFAULT_SKIN_GAME_VERSION, DEFAULT_SKIN_ADDRESS, ""));
    skin.trusted_skin_flag = true.to_string();
    skin
}

pub fn is_trusted(skin: &SerializedSkin<BedrockProtocol>) -> bool {
    skin.is_premium_skin || skin.is_persona_skin
}

pub fn handle_skin_changes(
    mut reader: MessageReader<PacketReceived<PlayerSkinPacket<BedrockProtocol>>>,
    mut appearances: Query<(&mut PlayerAppearance, Has<Hidden>)>,
    mut sessions: Query<(Entity, &mut Session)>,
    mut changed: MessageWriter<PlayerSkinChanged>,
) {
    for ev in reader.read() {
        let packet = &ev.packet;
        let Ok((mut appearance, hidden)) = appearances.get_mut(ev.entity) else { continue };
        if !skin_is_valid(&packet.serialized_skin) {
            appearance.skin = default_skin();
            continue;
        }
        let old_skin_name = std::mem::replace(&mut appearance.skin, packet.serialized_skin.clone()).skin_id;
        let update = BedrockProtocol::PlayerSkinPacket(
            PlayerSkinPacket {
                uuid: appearance.uuid,
                serialized_skin: appearance.skin.clone(),
                old_skin_name,
                new_skin_name: appearance.skin.skin_id.clone(),
            }
            .into(),
        );
        for (entity, mut session) in &mut sessions {
            if session.get_state() == SessionState::Play && (!hidden || entity == ev.entity) {
                session.send(update.clone());
            }
        }
        changed.write(PlayerSkinChanged { entity: ev.entity });
    }
}

fn bytes(base64: &String) -> Vec<u8> {
    BASE64_STANDARD.decode(base64).unwrap_or_default()
}

fn decoded_text(base64: &String) -> String {
    String::from_utf8(bytes(base64)).unwrap_or_default()
}

fn json_or(text: String, fallback: &str) -> String {
    if serde_json::from_str::<serde::de::IgnoredAny>(&text).is_ok() {
        text
    } else {
        fallback.to_owned()
    }
}

fn animation(frame: &SkinAnimation) -> SerializedSkinAnimationFrame<BedrockProtocol> {
    SerializedSkinAnimationFrame {
        image_width: frame.image_width as u32,
        image_height: frame.image_height as u32,
        image_bytes: bytes(&frame.image),
        animation_type: match frame.animation_type {
            1 => AnimatedTextureType::Face,
            2 => AnimatedTextureType::Body32x32,
            3 => AnimatedTextureType::Body128x128,
            _ => AnimatedTextureType::None,
        },
        frame_count: frame.frames as f32,
        animation_expression: if frame.animation_expression == 1 {
            AnimationExpression::Blinking
        } else {
            AnimationExpression::Linear
        },
    }
}

fn persona_piece_type(piece_type: &str) -> PersonaPieceType {
    match piece_type.strip_prefix("persona_").unwrap_or(piece_type) {
        "skeleton" => PersonaPieceType::Skeleton,
        "body" => PersonaPieceType::Body,
        "skin" => PersonaPieceType::Skin,
        "bottom" => PersonaPieceType::Bottom,
        "feet" => PersonaPieceType::Feet,
        "dress" => PersonaPieceType::Dress,
        "top" => PersonaPieceType::Top,
        "high_pants" | "highpants" => PersonaPieceType::HighPants,
        "hand" | "hands" => PersonaPieceType::Hands,
        "outerwear" => PersonaPieceType::Outerwear,
        "facial_hair" | "facialhair" => PersonaPieceType::FacialHair,
        "mouth" => PersonaPieceType::Mouth,
        "eyes" => PersonaPieceType::Eyes,
        "hair" => PersonaPieceType::Hair,
        "hood" => PersonaPieceType::Hood,
        "back" => PersonaPieceType::Back,
        "face_accessory" | "faceaccessory" => PersonaPieceType::FaceAccessory,
        "head" => PersonaPieceType::Head,
        "legs" => PersonaPieceType::Legs,
        "left_leg" | "leftleg" => PersonaPieceType::LeftLeg,
        "right_leg" | "rightleg" => PersonaPieceType::RightLeg,
        "arms" => PersonaPieceType::Arms,
        "left_arm" | "leftarm" => PersonaPieceType::LeftArm,
        "right_arm" | "rightarm" => PersonaPieceType::RightArm,
        "cape" | "capes" => PersonaPieceType::Capes,
        "classic_skin" | "classicskin" => PersonaPieceType::ClassicSkin,
        "emote" => PersonaPieceType::Emote,
        "coco" => PersonaPieceType::Coco,
        "unsupported" => PersonaPieceType::Unsupported,
        _ => PersonaPieceType::Unknown,
    }
}

fn persona_piece(piece: &PersonaPiece) -> PersonaPiecesEntry<BedrockProtocol> {
    PersonaPiecesEntry {
        piece_id: piece.piece_id.clone(),
        piece_type: persona_piece_type(&piece.piece_type),
        pack_id: Uuid::try_parse(&piece.pack_id).unwrap_or_default(),
        is_default_piece: piece.default,
        product_id: piece.product_id.clone(),
    }
}

fn colour(value: &str) -> i32 {
    u32::from_str_radix(value.trim_start_matches('#'), 16).unwrap_or_default() as i32
}

fn tint_piece_type(piece_type: &str) -> String {
    match piece_type.strip_prefix("persona_").unwrap_or(piece_type) {
        "hand" => "hands".into(),
        other => other.into(),
    }
}

fn tint_colours(tint: &PersonaPieceTintColour) -> PieceTintColorsEntry {
    PieceTintColorsEntry {
        piece_type: tint_piece_type(&tint.piece_type),
        colors: std::array::from_fn(|index| colour(&tint.colours[index])),
    }
}

impl PlayerAppearance {
    pub fn from_client_data(claims: &ClientData) -> Self {
        let mut parsed = Self::parse_skin(claims);
        parsed.trusted_skin_flag = is_trusted(&parsed).to_string();
        let skin = if skin_is_valid(&parsed) {
            parsed
        } else {
            tracing::debug!(skin = %parsed.skin_id, premium = parsed.is_premium_skin, persona = parsed.is_persona_skin, bytes = parsed.skin_image_bytes.len(), "invalid skin replaced with the default");
            default_skin()
        };
        Self {
            uuid: Uuid::new_v4(),
            skin,
            play_fab_id: claims.play_fab_id.clone(),
            device_id: claims.device_id.clone(),
        }
    }

    fn parse_skin(claims: &ClientData) -> SerializedSkin<BedrockProtocol> {
        let skin_id = claims.skin_id.clone();
        let cape_id = claims.cape_id.clone();
        SerializedSkin {
            full_id: format!("{skin_id}{cape_id}"),
            skin_id,
            skin_resource_patch: json_or(decoded_text(&claims.skin_resource_patch), DEFAULT_RESOURCE_PATCH),
            skin_image_width: claims.skin_image_width as u32,
            skin_image_height: claims.skin_image_height as u32,
            skin_image_bytes: bytes(&claims.skin_data),
            animations: claims.animated_image_data.iter().map(animation).collect(),
            cape_image_width: claims.cape_image_width as u32,
            cape_image_height: claims.cape_image_height as u32,
            cape_image_bytes: bytes(&claims.cape_data),
            geometry_data: json_or(decoded_text(&claims.skin_geometry), EMPTY_GEOMETRY),
            geometry_data_engine_version: decoded_text(&claims.skin_geometry_version),
            animation_data: decoded_text(&claims.skin_animation_data),
            cape_id,
            arm_size: if claims.arm_size == "slim" { ArmSizeType::Slim } else { ArmSizeType::Wide },
            skin_color: colour(&claims.skin_colour),
            persona_pieces: claims.persona_pieces.iter().map(persona_piece).collect(),
            piece_tint_colors: claims.piece_tint_colours.iter().map(tint_colours).collect(),
            is_premium_skin: claims.premium_skin,
            is_persona_skin: claims.persona_skin,
            is_persona_cape_on_classic_skin: claims.cape_on_classic_skin,
            is_primary_user: true,
            overrides_player_appearance: claims.override_skin,
            trusted_skin_flag: claims.trusted_skin.to_string(),
            profile_hash: claims.profile_hash.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steve() -> SerializedSkin<BedrockProtocol> {
        default_skin()
    }

    #[test]
    fn only_the_fixed_pixel_byte_sizes_are_valid_for_a_classic_skin() {
        let mut skin = steve();
        assert!(skin_is_valid(&skin));
        for size in [8192, 16384, 65536] {
            skin.skin_image_bytes = vec![0; size];
            assert!(skin_is_valid(&skin));
        }
        skin.skin_image_bytes = vec![0; 8191];
        assert!(!skin_is_valid(&skin));
        skin.is_persona_skin = true;
        assert!(skin_is_valid(&skin));
    }

    #[test]
    fn sides_up_to_4096_pass_and_zero_or_larger_fail() {
        let mut skin = steve();
        skin.skin_image_width = 4096;
        skin.skin_image_height = 4096;
        assert!(skin_is_valid(&skin));
        skin.skin_image_width = 4097;
        assert!(!skin_is_valid(&skin));
        skin.skin_image_width = 0;
        assert!(!skin_is_valid(&skin));
    }

    #[test]
    fn untrusted_skins_are_valid_and_oversized_persona_skins_are_not() {
        let mut skin = steve();
        skin.trusted_skin_flag = "false".into();
        assert!(skin_is_valid(&skin));
        skin.persona_pieces = (0..30).map(|_| persona_piece(&PersonaPiece::default())).collect();
        assert!(!skin_is_valid(&skin));
        skin.persona_pieces.truncate(1);
        skin.piece_tint_colors = (0..2).map(|_| tint_colours(&PersonaPieceTintColour::default())).collect();
        assert!(!skin_is_valid(&skin));
    }

    #[test]
    fn an_invalid_login_skin_becomes_the_default_instead_of_a_kick() {
        let mut claims = ClientData::offline("1.21.0", "127.0.0.1", "Steve");
        claims.trusted_skin = true;
        claims.skin_image_width = 5000;
        let appearance = PlayerAppearance::from_client_data(&claims);
        assert!(skin_is_valid(&appearance.skin));
        assert_eq!(appearance.skin.skin_image_width, 64);
    }

    #[test]
    fn the_resource_patch_goes_out_as_json_not_base64() {
        let claims = ClientData::offline("1.21.0", "127.0.0.1", "Steve");
        let appearance = PlayerAppearance::from_client_data(&claims);
        assert_eq!(appearance.skin.skin_resource_patch, r#"{"geometry":{"default":"geometry.humanoid.custom"}}"#);
    }

    #[test]
    fn the_server_decides_trust_from_the_skin_kind_not_the_client_claim() {
        let mut claims = ClientData::offline("1.21.0", "127.0.0.1", "Steve");
        claims.trusted_skin = false;
        claims.persona_skin = true;
        assert!(is_trusted(&PlayerAppearance::parse_skin(&claims)));
        claims.persona_skin = false;
        claims.premium_skin = true;
        assert!(is_trusted(&PlayerAppearance::parse_skin(&claims)));
        claims.premium_skin = false;
        claims.trusted_skin = true;
        assert!(!is_trusted(&PlayerAppearance::parse_skin(&claims)));
    }

    #[test]
    fn json_fields_that_are_empty_or_malformed_go_out_as_valid_json() {
        let mut claims = ClientData::offline("1.21.0", "127.0.0.1", "Steve");
        claims.skin_geometry = String::new();
        claims.skin_resource_patch = BASE64_STANDARD.encode("{not json");
        let skin = PlayerAppearance::parse_skin(&claims);
        assert_eq!(skin.geometry_data, EMPTY_GEOMETRY);
        assert_eq!(skin.skin_resource_patch, DEFAULT_RESOURCE_PATCH);
        assert!(serde_json::from_str::<serde_json::Value>(&default_skin().geometry_data).is_ok());
    }

    #[test]
    fn the_skin_pixels_and_version_are_decoded() {
        let claims = ClientData::offline("1.21.0", "127.0.0.1", "Steve");
        let appearance = PlayerAppearance::from_client_data(&claims);
        assert_eq!(appearance.skin.geometry_data_engine_version, "1.14.60");
        assert_eq!(appearance.skin.skin_image_bytes.len() as u32, appearance.skin.skin_image_width * appearance.skin.skin_image_height * 4);
    }
}
