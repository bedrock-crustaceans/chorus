use crate::actor::viewers::{Hidden, SeesHidden};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::identity::PlayerIdentity;
use crate::protocol::BedrockProtocol;
use crate::protocol::PacketReceived;
use crate::server::ServerState;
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
use bevy_ecs::prelude::{Component, Entity, Has, Query, Res};
use uuid::Uuid;

#[derive(Component, Clone, Debug)]
#[require(RequestedSkin)]
pub struct PlayerAppearance {
    pub skin: SerializedSkin<BedrockProtocol>,
    pub play_fab_id: String,
    pub device_id: String,
}

/// The latest skin the player asked for. It waits here while an earlier change is too recent, because every change goes to all players.
#[derive(Component, Default)]
pub struct RequestedSkin {
    skin: Option<SerializedSkin<BedrockProtocol>>,
    locked_until: i64,
}

const SKIN_COOLDOWN_TICKS: i64 = 200;
const MAX_ANIMATIONS: usize = 32;
const MAX_GEOMETRY_BYTES: usize = 256 * 1024;
const MAX_PATCH_BYTES: usize = 16 * 1024;
const MAX_FIELD_BYTES: usize = 256;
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

fn pixels(width: u32, height: u32, len: usize) -> bool {
    width.checked_mul(height).and_then(|n| n.checked_mul(4)).is_some_and(|n| n as usize == len)
}

fn skin_json(text: &str, limit: usize) -> bool {
    (text.trim() == "null" || text.trim_start().starts_with('{')) && crate::json::valid(text, limit)
}

fn skin_problem(skin: &SerializedSkin<BedrockProtocol>) -> Option<&'static str> {
    let size = (skin.skin_image_width, skin.skin_image_height);
    let cape = (skin.cape_image_width, skin.cape_image_height);
    let checks = [
        (
            matches!(size, (64, 32 | 64) | (128, 128)) || (skin.is_persona_skin && matches!(size, (128, 64) | (256, 256) | (512, 512))),
            "skin size",
        ),
        (pixels(size.0, size.1, skin.skin_image_bytes.len()), "skin pixels"),
        (matches!(cape, (0, 0) | (64, 32 | 64) | (128, 64 | 128)), "cape size"),
        (pixels(cape.0, cape.1, skin.cape_image_bytes.len()), "cape pixels"),
        (skin.animations.len() <= MAX_ANIMATIONS, "animation count"),
        (
            skin.animations
                .iter()
                .try_fold(MAX_ANIMATION_BYTES, |remaining, frame| remaining.checked_sub(frame.image_bytes.len()))
                .is_some(),
            "animation bytes",
        ),
        (
            skin.animations.iter().all(|frame| {
                (1..=1024).contains(&frame.image_width)
                    && (1..=1024).contains(&frame.image_height)
                    && pixels(frame.image_width, frame.image_height, frame.image_bytes.len())
                    && (1.0..=1024.0).contains(&frame.frame_count)
            }),
            "animation frame",
        ),
        (skin.persona_pieces.len() <= MAX_PERSONA_PIECES, "persona piece count"),
        (skin.piece_tint_colors.len() <= skin.persona_pieces.len(), "piece tint count"),
        (
            skin.persona_pieces.iter().all(|p| p.piece_id.len() <= MAX_FIELD_BYTES && p.product_id.len() <= MAX_FIELD_BYTES)
                && skin.piece_tint_colors.iter().all(|tint| tint.piece_type.len() <= MAX_FIELD_BYTES)
                && [&skin.skin_id, &skin.cape_id, &skin.geometry_data_engine_version, &skin.trusted_skin_flag, &skin.profile_hash]
                    .iter()
                    .all(|s| s.len() <= MAX_FIELD_BYTES)
                && skin.full_id.len() <= 2 * MAX_FIELD_BYTES,
            "text field length",
        ),
    ];
    if let Some((_, problem)) = checks.into_iter().find(|(passed, _)| !passed) {
        return Some(problem);
    }
    if !skin_json(&skin.geometry_data, MAX_GEOMETRY_BYTES) {
        Some("geometry")
    } else if !skin_json(&skin.skin_resource_patch, MAX_PATCH_BYTES) {
        Some("resource patch")
    } else if !skin.animation_data.is_empty() && !crate::json::valid(&skin.animation_data, MAX_ANIMATION_BYTES) {
        Some("animation data")
    } else {
        None
    }
}

pub fn skin_is_valid(skin: &SerializedSkin<BedrockProtocol>) -> bool {
    skin_problem(skin).is_none()
}

fn accept_skin(mut skin: SerializedSkin<BedrockProtocol>) -> Result<SerializedSkin<BedrockProtocol>, &'static str> {
    if let Some(problem) = skin_problem(&skin) {
        return Err(problem);
    }
    skin.trusted_skin_flag = is_trusted(&skin).to_string();
    Ok(skin)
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
    mut appearances: Query<(Entity, &PlayerIdentity, &mut PlayerAppearance, &mut RequestedSkin, Has<Hidden>)>,
    mut sessions: Query<(Entity, &mut Session, Has<SeesHidden>)>,
    mut changed: MessageWriter<PlayerSkinChanged>,
    server: Res<ServerState>,
) {
    for ev in reader.read() {
        if let Ok((_, _, _, mut requested, _)) = appearances.get_mut(ev.entity) {
            requested.skin = Some(ev.packet.serialized_skin.clone());
        }
    }
    let tick = server.tick();
    for (player, identity, mut appearance, mut requested, hidden) in &mut appearances {
        if requested.skin.is_none() || tick < requested.locked_until {
            continue;
        }
        let Some(skin) = requested.skin.take() else { continue };
        requested.locked_until = tick + SKIN_COOLDOWN_TICKS;
        let skin = accept_skin(skin).unwrap_or_else(|problem| {
            tracing::warn!("{} changed to an invalid skin ({problem}), using the default", identity.name());
            default_skin()
        });
        let old_skin_name = std::mem::replace(&mut appearance.skin, skin).skin_id;
        let update = BedrockProtocol::PlayerSkinPacket(
            PlayerSkinPacket {
                uuid: identity.uuid(),
                serialized_skin: appearance.skin.clone(),
                old_skin_name,
                new_skin_name: appearance.skin.skin_id.clone(),
            }
            .into(),
        );
        for (entity, mut session, sees_hidden) in &mut sessions {
            if session.get_state() == SessionState::Play && (!hidden || sees_hidden || entity == player) {
                session.send(update.clone());
            }
        }
        changed.write(PlayerSkinChanged { entity: player });
    }
}

fn bytes(base64: &String) -> Vec<u8> {
    BASE64_STANDARD.decode(base64).unwrap_or_default()
}

fn decoded_text(base64: &String) -> String {
    String::from_utf8(bytes(base64)).unwrap_or_default()
}

fn json_or(text: String, fallback: &str) -> String {
    if !text.is_empty() && text.len() <= MAX_GEOMETRY_BYTES && serde_json::from_str::<serde::de::IgnoredAny>(&text).is_ok() {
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

fn claims_fit(claims: &ClientData) -> bool {
    let encoded = |bytes: usize| bytes.div_ceil(3) * 4;
    claims.animated_image_data.len() <= MAX_ANIMATIONS
        && claims.persona_pieces.len() <= MAX_PERSONA_PIECES
        && claims.piece_tint_colours.len() <= claims.persona_pieces.len()
        && claims.skin_data.len() <= encoded(512 * 512 * 4)
        && claims.cape_data.len() <= encoded(128 * 128 * 4)
        && claims.skin_geometry.len() <= encoded(MAX_GEOMETRY_BYTES)
        && claims.skin_resource_patch.len() <= encoded(MAX_PATCH_BYTES)
        && claims.skin_animation_data.len() <= encoded(MAX_ANIMATION_BYTES)
        && claims.skin_geometry_version.len() <= encoded(MAX_FIELD_BYTES)
        && [&claims.skin_id, &claims.cape_id, &claims.profile_hash].iter().all(|s| s.len() <= MAX_FIELD_BYTES)
        && claims
            .persona_pieces
            .iter()
            .all(|piece| piece.piece_id.len() <= MAX_FIELD_BYTES && piece.product_id.len() <= MAX_FIELD_BYTES && piece.piece_type.len() <= MAX_FIELD_BYTES && piece.pack_id.len() <= MAX_FIELD_BYTES)
        && claims
            .piece_tint_colours
            .iter()
            .all(|tint| tint.piece_type.len() <= MAX_FIELD_BYTES && tint.colours.iter().all(|color| color.len() <= MAX_FIELD_BYTES))
        && claims
            .animated_image_data
            .iter()
            .try_fold(encoded(MAX_ANIMATION_BYTES) + MAX_ANIMATIONS * 4, |left, frame| left.checked_sub(frame.image.len()))
            .is_some()
}

fn log_skin_claims(name: &str, claims: &ClientData) {
    tracing::debug!(
        address = ?claims.server_address.chars().take(MAX_FIELD_BYTES).collect::<String>(),
        skin = %format_args!("{}x{}", claims.skin_image_width, claims.skin_image_height),
        skin_base64 = claims.skin_data.len(),
        geometry_base64 = claims.skin_geometry.len(),
        persona = claims.persona_skin,
        premium = claims.premium_skin,
        trusted = claims.trusted_skin,
        overrides_appearance = claims.override_skin,
        cape = %format_args!("{}x{}", claims.cape_image_width, claims.cape_image_height),
        cape_base64 = claims.cape_data.len(),
        has_cape_id = !claims.cape_id.is_empty(),
        cape_on_classic = claims.cape_on_classic_skin,
        persona_cape = claims.persona_pieces.iter().any(|piece| matches!(persona_piece_type(&piece.piece_type), PersonaPieceType::Capes)),
        has_play_fab_id = !claims.play_fab_id.is_empty(),
        "login skin of {name}"
    );
}

impl PlayerAppearance {
    pub fn from_client_data(name: &str, claims: &ClientData) -> Self {
        log_skin_claims(name, claims);
        let skin = if claims_fit(claims) { accept_skin(Self::parse_skin(claims)) } else { Err("claim size") };
        let skin = skin.unwrap_or_else(|problem| {
            tracing::warn!("{name} logged in with an invalid skin ({problem}), using the default");
            default_skin()
        });
        Self {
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
        for (width, height) in [(64, 32), (64, 64), (128, 128)] {
            skin.skin_image_width = width;
            skin.skin_image_height = height;
            skin.skin_image_bytes = vec![0; (width * height * 4) as usize];
            assert!(skin_is_valid(&skin));
        }
        skin.skin_image_bytes = vec![0; 8191];
        assert!(!skin_is_valid(&skin));
        skin.is_persona_skin = true;
        assert!(!skin_is_valid(&skin));
    }

    #[test]
    fn persona_pixels_must_match_the_dimensions() {
        let mut skin = steve();
        skin.is_persona_skin = true;
        for side in [256, 512] {
            skin.skin_image_width = side;
            skin.skin_image_height = side;
            skin.skin_image_bytes = vec![0; (side * side * 4) as usize - 1];
            assert!(!skin_is_valid(&skin));
            skin.skin_image_bytes.push(0);
            assert!(skin_is_valid(&skin));
            skin.skin_image_bytes.push(0);
            assert!(!skin_is_valid(&skin));
        }
        skin.skin_image_width = u32::MAX;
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
    fn cape_and_animation_pixels_are_checked() {
        let mut skin = steve();
        skin.cape_image_width = 64;
        skin.cape_image_height = 32;
        for len in [8191, 8192, 8193] {
            skin.cape_image_bytes = vec![0; len];
            assert_eq!(skin_is_valid(&skin), len == 8192);
        }
        skin.cape_image_bytes.pop();
        let frame = SerializedSkinAnimationFrame {
            image_width: 8,
            image_height: 8,
            image_bytes: vec![0; 256],
            animation_type: AnimatedTextureType::Face,
            frame_count: 1.0,
            animation_expression: AnimationExpression::Blinking,
        };
        for count in [31, 32, 33] {
            skin.animations = vec![frame.clone(); count];
            assert_eq!(skin_is_valid(&skin), count <= MAX_ANIMATIONS);
        }
        skin.animations.truncate(1);
        skin.animations[0].image_bytes.pop();
        assert!(!skin_is_valid(&skin));
        for width in [159, 160, 161] {
            skin.animations[0].image_width = width;
            skin.animations[0].image_height = 100;
            skin.animations[0].image_bytes = vec![0; width as usize * 400];
            assert_eq!(skin_is_valid(&skin), width <= 160);
        }
    }

    #[test]
    fn skin_metadata_is_bounded() {
        let mut skin = steve();
        for count in [28, 29, 30] {
            skin.persona_pieces = (0..count).map(|_| persona_piece(&PersonaPiece::default())).collect();
            skin.piece_tint_colors = (0..count).map(|_| tint_colours(&PersonaPieceTintColour::default())).collect();
            assert_eq!(skin_is_valid(&skin), count <= MAX_PERSONA_PIECES);
        }
        let mut skin = steve();
        for len in [255, 256, 257] {
            skin.skin_id = "a".repeat(len);
            assert_eq!(skin_is_valid(&skin), len <= MAX_FIELD_BYTES);
        }
        for limit in [MAX_PATCH_BYTES, MAX_GEOMETRY_BYTES] {
            for len in [limit - 1, limit, limit + 1] {
                assert_eq!(skin_json(&format!("{{{}}}", " ".repeat(len - 2)), limit), len <= limit);
            }
        }
    }

    #[test]
    fn an_invalid_login_skin_becomes_the_default_instead_of_a_kick() {
        let mut claims = ClientData::offline("1.21.0", "127.0.0.1", "Steve");
        claims.trusted_skin = true;
        claims.skin_image_width = 5000;
        let appearance = PlayerAppearance::from_client_data("Steve", &claims);
        assert!(skin_is_valid(&appearance.skin));
        assert_eq!(appearance.skin.skin_image_width, 64);
    }

    #[test]
    fn the_resource_patch_goes_out_as_json_not_base64() {
        let claims = ClientData::offline("1.21.0", "127.0.0.1", "Steve");
        let appearance = PlayerAppearance::from_client_data("Steve", &claims);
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
        let appearance = PlayerAppearance::from_client_data("Steve", &claims);
        assert_eq!(appearance.skin.geometry_data_engine_version, "1.14.60");
        assert_eq!(appearance.skin.skin_image_bytes.len() as u32, appearance.skin.skin_image_width * appearance.skin.skin_image_height * 4);
    }

    #[test]
    fn a_rejected_skin_names_the_failed_check() {
        let mut skin = steve();
        assert_eq!(skin_problem(&skin), None);
        skin.cape_image_width = 22;
        skin.cape_image_height = 17;
        assert_eq!(skin_problem(&skin), Some("cape size"));
        skin.cape_image_width = 64;
        skin.cape_image_height = 32;
        assert_eq!(skin_problem(&skin), Some("cape pixels"));
        skin.cape_image_bytes = vec![0; 8192];
        skin.geometry_data = String::new();
        assert_eq!(skin_problem(&skin), Some("geometry"));
    }

    fn skin_app() -> (bevy_app::App, Entity) {
        let mut app = bevy_app::App::new();
        app.insert_resource(ServerState::new())
            .add_message::<PacketReceived<PlayerSkinPacket<BedrockProtocol>>>()
            .add_message::<PlayerSkinChanged>()
            .add_systems(bevy_app::Update, handle_skin_changes);
        let mut claims = ClientData::offline("1.21.0", "127.0.0.1", "Steve");
        claims.skin_id = "old".into();
        let entity = app
            .world_mut()
            .spawn((PlayerIdentity::new("Steve".into(), String::new(), None), PlayerAppearance::from_client_data("Steve", &claims)))
            .id();
        (app, entity)
    }

    fn request_skin(app: &mut bevy_app::App, entity: Entity, skin: SerializedSkin<BedrockProtocol>) -> usize {
        app.world_mut().write_message(PacketReceived {
            entity,
            sequence: 0,
            packet: PlayerSkinPacket::<BedrockProtocol> {
                uuid: Uuid::nil(),
                serialized_skin: skin,
                new_skin_name: String::new(),
                old_skin_name: String::new(),
            },
        });
        app.update();
        announced(app)
    }

    fn announced(app: &mut bevy_app::App) -> usize {
        app.world_mut().resource_mut::<bevy_ecs::message::Messages<PlayerSkinChanged>>().drain().count()
    }

    fn connect(app: &mut bevy_app::App, entity: Entity, key: &str) {
        use crate::network::session::state::SessionStateChanged;
        use bevy_ecs::system::RunSystemOnce;
        app.add_message::<SessionStateChanged>();
        app.world_mut().entity_mut(entity).insert(Session::new(
            entity,
            crate::network::transport::SessionId {
                transport: "test",
                key: key.into(),
                encryption: false,
            },
            crate::network::session::login::LoginConfig {
                options: bedrock::network::login::LoginOptions::default(),
                settings: bedrock::network::login::NetworkSettings::default(),
                encryption: false,
            },
            &crate::core::config::NetworkLimitsConfig::default(),
        ));
        app.world_mut()
            .run_system_once(move |mut sessions: Query<&mut Session>, mut writer: MessageWriter<SessionStateChanged>| {
                sessions.get_mut(entity).unwrap().set_state(SessionState::Play, &mut writer);
            })
            .unwrap();
    }

    #[test]
    fn a_skin_change_reaches_its_player_under_the_login_uuid() {
        const LOGIN_UUID: &str = "2535f2a0-0000-3000-8000-000000000001";
        let (mut app, entity) = skin_app();
        app.world_mut().entity_mut(entity).insert(PlayerIdentity::new("Steve".into(), "1".into(), Some(LOGIN_UUID)));
        connect(&mut app, entity, "steve");
        request_skin(&mut app, entity, SerializedSkin { skin_id: "new".into(), ..steve() });
        let queued = app.world().get::<Session>(entity).unwrap().queued();
        assert!(matches!(queued, [BedrockProtocol::PlayerSkinPacket(packet)] if packet.uuid.to_string() == LOGIN_UUID && packet.new_skin_name == "new"));
    }

    #[test]
    fn a_hidden_skin_change_reaches_only_those_who_see_hidden_players() {
        let (mut app, entity) = skin_app();
        app.world_mut().entity_mut(entity).insert(Hidden);
        let seer = app.world_mut().spawn(SeesHidden).id();
        let other = app.world_mut().spawn_empty().id();
        connect(&mut app, seer, "seer");
        connect(&mut app, other, "other");
        request_skin(&mut app, entity, SerializedSkin { skin_id: "new".into(), ..steve() });
        assert!(matches!(app.world().get::<Session>(seer).unwrap().queued(), [BedrockProtocol::PlayerSkinPacket(_)]));
        assert!(app.world().get::<Session>(other).unwrap().queued().is_empty());
    }

    fn worn(app: &bevy_app::App, entity: Entity) -> SerializedSkin<BedrockProtocol> {
        app.world().get::<PlayerAppearance>(entity).unwrap().skin.clone()
    }

    fn change_skin(skin: SerializedSkin<BedrockProtocol>) -> (SerializedSkin<BedrockProtocol>, usize) {
        let (mut app, entity) = skin_app();
        let changes = request_skin(&mut app, entity, skin);
        (worn(&app, entity), changes)
    }

    #[test]
    fn quick_skin_changes_wait_and_only_the_latest_is_announced() {
        let (mut app, entity) = skin_app();
        let named = |name: &str| SerializedSkin { skin_id: name.into(), ..steve() };
        assert_eq!(request_skin(&mut app, entity, named("first")), 1);
        assert_eq!(request_skin(&mut app, entity, named("second")), 0);
        assert_eq!(request_skin(&mut app, entity, named("third")), 0);
        assert_eq!(worn(&app, entity).skin_id, "first");
        app.world_mut().get_mut::<RequestedSkin>(entity).unwrap().locked_until = 0;
        app.update();
        assert_eq!((announced(&mut app), worn(&app, entity).skin_id), (1, "third".to_owned()));
        app.world_mut().get_mut::<RequestedSkin>(entity).unwrap().locked_until = 0;
        app.update();
        assert_eq!(announced(&mut app), 0);
    }

    #[test]
    fn a_rejected_skin_change_is_announced_as_the_default() {
        let mut skin = steve();
        skin.skin_id = "broken".into();
        skin.skin_image_width = 5000;
        let (stored, changes) = change_skin(skin);
        assert_eq!(stored.skin_image_bytes, default_skin().skin_image_bytes);
        assert_eq!(changes, 1);
    }

    #[test]
    fn a_skin_change_cannot_claim_trust() {
        let mut skin = steve();
        skin.trusted_skin_flag = "true".into();
        assert_eq!(change_skin(skin.clone()).0.trusted_skin_flag, "false");
        skin.is_premium_skin = true;
        skin.trusted_skin_flag = "false".into();
        assert_eq!(change_skin(skin).0.trusted_skin_flag, "true");
    }
}
