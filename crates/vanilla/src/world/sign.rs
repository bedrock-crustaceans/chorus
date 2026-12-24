use crate::block::BlockId;
use crate::block::component::sign_component::SignComponent;
use crate::block::state::block_state::BlockState;
use crate::block_edit::block_use::BlockUsed;
use crate::block_edit::{BlockEditStage, BlockPlaced, consume_held_item};
use crate::entity::components::transform::Transform;
use crate::inventory::PlayerInventory;
use crate::inventory::block_window::block_position;
use crate::inventory::window::sync::block_actor_data_packet;
use crate::item::item_registry::ItemRegistry;
use crate::level::block_entity::{BlockEntityAt, BlockEntityPlugin, BlockEntitySyncPlugin, ClientNbt, Stored};
use crate::level::{DimensionAccess, DimensionId, Dimensions, LevelEventRequest, LevelSoundRequest};
use crate::network::session::Session;
use crate::player::PlayerFlags;
use crate::player::gamemode::Gamemode;
use crate::player::identity::PlayerIdentity;
use crate::protocol::{BedrockProtocol, PacketReceived, PacketRoutingAppExt};
use crate::registry::block_registry::BlockRegistry;
use crate::schedule::{PlayerStage, Players};
use bedrock::protocol::v662::packets::{BlockActorDataPacket, OpenSignPacket};
use bevy_app::{App, Plugin};
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Query, Res};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::{IVec3, Vec2, Vec3};
use std::collections::HashMap;

const FRONT_TEXT: &str = "FrontText";
const BACK_TEXT: &str = "BackText";
const IS_WAXED: &str = "IsWaxed";
const IGNORE_LIGHTING: &str = "IgnoreLighting";
const HIDE_GLOW_OUTLINE: &str = "HideGlowOutline";
const SIGN_TEXT_COLOR: &str = "SignTextColor";
const PERSIST_FORMATTING: &str = "PersistFormatting";
const TEXT_OWNER: &str = "TextOwner";
const TEXT: &str = "Text";
const FILTERED_TEXT: &str = "FilteredText";
const LEGACY_TEXT: &str = "Text1";
const BLACK: i32 = -16777216;
const MAX_TEXT_LENGTH: usize = 512;

const GROUND_SIGN_DIRECTION: &str = "ground_sign_direction";
const FACING_DIRECTION: &str = "facing_direction";
const WALL_SHAPE_NEAR: f32 = 0.0625;
const WALL_SHAPE_FAR: f32 = 0.9375;
const ATTACHED_BIT: &str = "attached_bit";

const HONEYCOMB: &str = "minecraft:honeycomb";
const GLOW_INK_SAC: &str = "minecraft:glow_ink_sac";
const INK_SAC: &str = "minecraft:ink_sac";
const SOUND_WAXED_INTERACT_FAIL: &str = "block.sign.waxed_interact_fail";
const EVENT_DYE_USED: i32 = 1065;
const EVENT_INK_SAC_USED: i32 = 1066;
const DYE_SUFFIX: &str = "_dye";
const DYE_COLORS: [(&str, u32); 16] = [
    ("black", 0x1D1D21),
    ("red", 0xB02E26),
    ("green", 0x5E7C16),
    ("brown", 0x835432),
    ("blue", 0x3C44AA),
    ("purple", 0x8932B8),
    ("cyan", 0x169C9C),
    ("light_gray", 0x9D9D97),
    ("gray", 0x474F52),
    ("pink", 0xF38BAA),
    ("lime", 0x80C71F),
    ("yellow", 0xFED83D),
    ("light_blue", 0x3AB3DA),
    ("magenta", 0xC74EBD),
    ("orange", 0xF9801D),
    ("white", 0xF0F0F0),
];
const EVENT_WAX_ON: i32 = 2030;

#[derive(Clone, Debug, PartialEq)]
pub struct SignSide {
    pub text: String,
    pub filtered: String,
    pub color: i32,
    pub glowing: bool,
    pub hide_glow_outline: bool,
    pub persist_formatting: bool,
    pub owner: String,
    original: Option<nbtx::Compound>,
}

impl Default for SignSide {
    fn default() -> Self {
        Self {
            text: String::new(),
            filtered: String::new(),
            color: BLACK,
            glowing: false,
            hide_glow_outline: false,
            persist_formatting: true,
            owner: String::new(),
            original: None,
        }
    }
}

fn flag(tag: &nbtx::Compound, key: &str) -> Option<bool> {
    match tag.get(key.as_bytes())? {
        nbtx::Value::Byte(value) => Some(*value != 0),
        _ => None,
    }
}

fn string(tag: &nbtx::Compound, key: &str) -> Option<String> {
    match tag.get(key.as_bytes())? {
        nbtx::Value::String(value) => Some(String::from_utf8_lossy(value).into_owned()),
        _ => None,
    }
}

impl SignSide {
    fn load(tag: &nbtx::Compound) -> Self {
        let fresh = Self::default();
        Self {
            text: string(tag, TEXT).unwrap_or_default(),
            filtered: string(tag, FILTERED_TEXT).unwrap_or_default(),
            color: match tag.get(SIGN_TEXT_COLOR.as_bytes()) {
                Some(nbtx::Value::Int(color)) => *color,
                _ => fresh.color,
            },
            glowing: flag(tag, IGNORE_LIGHTING).unwrap_or(true),
            hide_glow_outline: flag(tag, HIDE_GLOW_OUTLINE).unwrap_or(fresh.hide_glow_outline),
            persist_formatting: flag(tag, PERSIST_FORMATTING).unwrap_or(false),
            owner: string(tag, TEXT_OWNER).unwrap_or_default(),
            original: Some(tag.clone()),
        }
    }

    fn save(&self) -> nbtx::Compound {
        let fresh = self.original.is_none();
        let mut tag = self.original.clone().unwrap_or_default();
        let mut put = |key: &str, value: nbtx::Value, absent: bool| {
            if fresh || !absent || tag.contains_key(key.as_bytes()) {
                tag.insert(key.into(), value);
            }
        };
        put(IGNORE_LIGHTING, nbtx::Value::Byte(self.glowing.into()), self.glowing);
        put(HIDE_GLOW_OUTLINE, nbtx::Value::Byte(self.hide_glow_outline.into()), !self.hide_glow_outline);
        put(SIGN_TEXT_COLOR, nbtx::Value::Int(self.color), self.color == BLACK);
        put(PERSIST_FORMATTING, nbtx::Value::Byte(self.persist_formatting.into()), !self.persist_formatting);
        put(TEXT_OWNER, nbtx::Value::String(self.owner.as_str().into()), self.owner.is_empty());
        put(TEXT, nbtx::Value::String(self.text.as_str().into()), self.text.is_empty());
        put(FILTERED_TEXT, nbtx::Value::String(self.filtered.as_str().into()), self.filtered.is_empty());
        tag
    }

    fn edit(&mut self, tag: &nbtx::Compound, owner: &str) -> bool {
        let Some(text) = string(tag, TEXT).filter(|text| *text != self.text) else {
            return false;
        };
        self.filtered = string(tag, FILTERED_TEXT).unwrap_or_else(|| text.clone());
        self.text = text;
        self.owner = owner.to_owned();
        true
    }
}

#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct Sign {
    pub front: SignSide,
    pub back: SignSide,
    pub waxed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Front,
    Back,
}

impl Sign {
    pub fn load(_: &SignComponent, stored: &Stored, _: ()) -> Option<Self> {
        let Some(nbt) = stored.nbt else { return Some(Self::default()) };
        if nbt.contains_key(TEXT.as_bytes()) || nbt.contains_key(LEGACY_TEXT.as_bytes()) {
            return None;
        }
        let side = |key: &str| match nbt.get(key.as_bytes()) {
            Some(nbtx::Value::Compound(tag)) => SignSide::load(tag),
            _ => SignSide::default(),
        };
        Some(Self {
            front: side(FRONT_TEXT),
            back: side(BACK_TEXT),
            waxed: flag(nbt, IS_WAXED).unwrap_or(false),
        })
    }

    pub fn save(&self, tag: &mut nbtx::Compound, _: ()) {
        tag.insert(FRONT_TEXT.into(), nbtx::Value::Compound(self.front.save()));
        tag.insert(BACK_TEXT.into(), nbtx::Value::Compound(self.back.save()));
        tag.insert(IS_WAXED.into(), nbtx::Value::Byte(self.waxed.into()));
    }

    pub fn side(&self, side: Side) -> &SignSide {
        match side {
            Side::Front => &self.front,
            Side::Back => &self.back,
        }
    }

    pub fn side_mut(&mut self, side: Side) -> &mut SignSide {
        match side {
            Side::Front => &mut self.front,
            Side::Back => &mut self.back,
        }
    }

    pub fn edit(&mut self, data: &HashMap<String, nbtx::Value>, owner: &str) -> bool {
        let fits = [FRONT_TEXT, BACK_TEXT].iter().all(|key| match data.get(*key) {
            Some(nbtx::Value::Compound(tag)) => string(tag, TEXT).is_none_or(|text| text.chars().count() <= MAX_TEXT_LENGTH),
            _ => true,
        });
        if self.waxed || !fits {
            return false;
        }
        for (key, side) in [(FRONT_TEXT, Side::Front), (BACK_TEXT, Side::Back)] {
            if let Some(nbtx::Value::Compound(tag)) = data.get(key) {
                self.side_mut(side).edit(tag, owner);
            }
        }
        true
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SignEditor(pub Entity);

pub fn dye_text_color(item: &str) -> Option<i32> {
    let color = item.strip_prefix("minecraft:")?.strip_suffix(DYE_SUFFIX)?;
    DYE_COLORS.iter().find(|(name, _)| *name == color).map(|(_, rgb)| (0xFF00_0000 | rgb) as i32)
}

pub fn facing_degrees(blocks: &BlockRegistry, block: BlockId) -> f32 {
    let Some(permutation) = blocks.get_permutation(block) else { return 0.0 };
    let int = |key: &str| match permutation.get_state_value(key) {
        Some(BlockState::Int(value)) => Some(*value),
        _ => None,
    };
    let standing = match permutation.get_state_value(ATTACHED_BIT) {
        Some(BlockState::Bool(attached)) => *attached,
        _ => int(GROUND_SIGN_DIRECTION).is_some(),
    };
    if standing {
        return int(GROUND_SIGN_DIRECTION).unwrap_or(0) as f32 * 22.5;
    }
    match int(FACING_DIRECTION) {
        Some(2) => 180.0,
        Some(4) => 90.0,
        Some(5) => -90.0,
        _ => 0.0,
    }
}

pub fn shape_center(blocks: &BlockRegistry, block: BlockId, position: IVec3) -> Vec2 {
    let cell = Vec2::new(position.x as f32, position.z as f32);
    let Some(permutation) = blocks.get_permutation(block) else { return cell + Vec2::splat(0.5) };
    let wall = permutation.get_state_value(GROUND_SIGN_DIRECTION).is_none();
    let local = match (wall, permutation.get_state_value(FACING_DIRECTION)) {
        (true, Some(BlockState::Int(2))) => Vec2::new(0.5, WALL_SHAPE_FAR),
        (true, Some(BlockState::Int(3))) => Vec2::new(0.5, WALL_SHAPE_NEAR),
        (true, Some(BlockState::Int(4))) => Vec2::new(WALL_SHAPE_FAR, 0.5),
        (true, Some(BlockState::Int(5))) => Vec2::new(WALL_SHAPE_NEAR, 0.5),
        _ => Vec2::splat(0.5),
    };
    cell + local
}

pub fn side_facing(degrees: f32, center: Vec2, viewer: Vec3) -> Side {
    let normal = Vec2::from_angle(degrees.to_radians()).rotate(Vec2::Y);
    let offset = Vec2::new(viewer.x, viewer.z) - center;
    if normal.dot(offset) < 0.0 { Side::Back } else { Side::Front }
}

pub struct SignPlugin;

impl Plugin for SignPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((BlockEntityPlugin::<SignComponent, Sign>::new(Sign::load, Sign::save), BlockEntitySyncPlugin::<Sign>::default()))
            .route_play_packet::<BlockActorDataPacket<BedrockProtocol>>()
            .add_systems(Players, (open_placed_signs.in_set(BlockEditStage::Done), (use_signs, edit_signs).in_set(PlayerStage::Act)));
    }
}

fn open_editor(session: &mut Session, commands: &mut Commands, sign: Entity, player: Entity, position: IVec3, side: Side) {
    commands.entity(sign).insert(SignEditor(player));
    session.send(BedrockProtocol::OpenSignPacket(
        OpenSignPacket {
            pos: block_position(position),
            is_front: side == Side::Front,
        }
        .into(),
    ));
}

fn locked(editor: Option<&SignEditor>, player: Entity, live: &Query<&PlayerIdentity>) -> bool {
    editor.is_some_and(|editor| editor.0 != player && live.contains(editor.0))
}

pub fn open_placed_signs(
    mut placed: MessageReader<BlockPlaced>,
    blocks: Res<BlockRegistry>,
    at: BlockEntityAt,
    players: Query<&DimensionId>,
    signs: Query<Option<&SignEditor>>,
    identities: Query<&PlayerIdentity>,
    mut sessions: Query<&mut Session>,
    mut commands: Commands,
) {
    for message in placed.read() {
        if blocks.component::<SignComponent>(message.block_id).is_none() {
            continue;
        }
        let Ok(&dimension) = players.get(message.entity) else { continue };
        let Some(sign) = at.get(dimension, message.position) else { continue };
        let Ok(editor) = signs.get(sign) else { continue };
        if locked(editor, message.entity, &identities) {
            continue;
        }
        let Ok(mut session) = sessions.get_mut(message.entity) else { continue };
        open_editor(&mut session, &mut commands, sign, message.entity, message.position, Side::Front);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn use_signs(
    mut uses: MessageReader<BlockUsed>,
    blocks: Res<BlockRegistry>,
    items: Res<ItemRegistry>,
    level: Dimensions,
    at: BlockEntityAt,
    mut signs: Query<(&mut Sign, Option<&SignEditor>)>,
    identities: Query<&PlayerIdentity>,
    mut players: Query<(&Transform, &PlayerFlags, &mut PlayerInventory, &Gamemode, &mut Session)>,
    mut sounds: MessageWriter<LevelSoundRequest>,
    mut events: MessageWriter<LevelEventRequest>,
    mut commands: Commands,
) {
    for message in uses.read() {
        let (dimension, position) = (message.dimension, message.position);
        let Some(block) = level.get_block(dimension, position.into(), 0).filter(|&block| blocks.component::<SignComponent>(block).is_some()) else {
            continue;
        };
        let Some(entity) = at.get(dimension, position) else { continue };
        let Ok((mut sign, editor)) = signs.get_mut(entity) else { continue };
        let Ok((transform, flags, mut inventory, gamemode, mut session)) = players.get_mut(message.entity) else {
            continue;
        };
        if flags.sneaking || locked(editor, message.entity, &identities) {
            continue;
        }
        let center = position.as_vec3() + Vec3::splat(0.5);
        if sign.waxed {
            sounds.write(LevelSoundRequest {
                dimension,
                name: SOUND_WAXED_INTERACT_FAIL.into(),
                position: center,
                data: 0,
                source: None,
            });
            continue;
        }
        let side = side_facing(facing_degrees(&blocks, block), shape_center(&blocks, block, position), transform.position);
        let held = items.identifier(inventory.held_item().id).map(|name| name.to_string());
        let written = !sign.side(side).text.is_empty();
        let dye = held.as_deref().and_then(dye_text_color).filter(|&color| written && sign.side(side).color != color);
        let event = match (dye, held.as_deref()) {
            (Some(color), _) => {
                let face = sign.side_mut(side);
                face.color = color;
                face.hide_glow_outline = false;
                Some((EVENT_DYE_USED, position.as_vec3()))
            }
            (_, Some(GLOW_INK_SAC)) if written && !sign.side(side).glowing => {
                let face = sign.side_mut(side);
                face.glowing = true;
                face.hide_glow_outline = false;
                Some((EVENT_INK_SAC_USED, position.as_vec3()))
            }
            (_, Some(INK_SAC)) if written && sign.side(side).glowing => {
                let face = sign.side_mut(side);
                face.glowing = false;
                face.hide_glow_outline = false;
                Some((EVENT_INK_SAC_USED, position.as_vec3()))
            }
            (_, Some(HONEYCOMB)) => {
                sign.waxed = true;
                Some((EVENT_WAX_ON, center))
            }
            _ => None,
        };
        let Some((event_id, at)) = event else {
            open_editor(&mut session, &mut commands, entity, message.entity, position, side);
            continue;
        };
        if *gamemode != Gamemode::Creative {
            consume_held_item(&mut inventory);
        }
        events.write(LevelEventRequest {
            dimension,
            event_id,
            position: at,
            data: 0,
        });
    }
}

pub fn edit_signs(
    mut packets: MessageReader<PacketReceived<BlockActorDataPacket<BedrockProtocol>>>,
    at: BlockEntityAt,
    mut signs: Query<(&mut Sign, Option<&SignEditor>, Option<&ClientNbt>)>,
    mut players: Query<(&DimensionId, &PlayerIdentity, &mut Session)>,
    mut commands: Commands,
) {
    for received in packets.read() {
        let Ok((&dimension, identity, mut session)) = players.get_mut(received.entity) else { continue };
        let packet = &received.packet;
        let position = IVec3::new(packet.block_position.x, packet.block_position.y, packet.block_position.z);
        let Some(entity) = at.get(dimension, position) else { continue };
        let Ok((mut sign, editor, client)) = signs.get_mut(entity) else { continue };
        if editor.is_some_and(|editor| editor.0 == received.entity) && sign.edit(&packet.actor_data_tags, identity.xuid()) {
            commands.entity(entity).remove::<SignEditor>();
        } else if let Some(packet) = client.and_then(|client| block_actor_data_packet(position, client)) {
            session.send(packet);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tagged(text: &str) -> HashMap<String, nbtx::Value> {
        let mut front = nbtx::Compound::new();
        front.insert(TEXT.into(), nbtx::Value::String(text.into()));
        HashMap::from([(FRONT_TEXT.to_owned(), nbtx::Value::Compound(front))])
    }

    #[test]
    fn an_edit_changes_only_the_text_and_records_its_author() {
        let mut sign = Sign::default();
        sign.front.color = 7;
        assert!(sign.edit(&tagged("hello"), "author"));
        assert_eq!((sign.front.text.as_str(), sign.front.owner.as_str(), sign.front.color), ("hello", "author", 7));
        assert_eq!(sign.back, SignSide::default());
    }

    #[test]
    fn a_waxed_sign_or_overlong_text_refuses_the_edit() {
        let mut sign = Sign { waxed: true, ..Sign::default() };
        assert!(!sign.edit(&tagged("hello"), "author"));
        let mut sign = Sign::default();
        assert!(!sign.edit(&tagged(&"a".repeat(MAX_TEXT_LENGTH + 1)), "author"));
        assert!(sign.front.text.is_empty());
    }

    #[test]
    fn the_side_facing_the_viewer_follows_the_sign_rotation() {
        let center = Vec2::splat(0.5);
        assert_eq!(side_facing(0.0, center, Vec3::new(0.5, 1.0, 3.0)), Side::Front);
        assert_eq!(side_facing(0.0, center, Vec3::new(0.5, 1.0, -3.0)), Side::Back);
        assert_eq!(side_facing(90.0, center, Vec3::new(-3.0, 1.0, 0.5)), Side::Front);
        assert_eq!(side_facing(180.0, center, Vec3::new(0.5, 1.0, -3.0)), Side::Front);
    }

    #[test]
    fn a_wall_sign_faces_from_the_thin_slab_it_occupies_and_other_signs_from_their_cell_centre() {
        let mut blocks = BlockRegistry::new();
        blocks.register_all(chorus_vanilla_data::DEFINITIONS.iter().copied());
        let wall = |facing: i32| {
            blocks
                .get_block_id_with_states(chorus_vanilla_data::block_id::WALL_SIGN, &[(FACING_DIRECTION, BlockState::Int(facing))])
                .unwrap()
        };
        let at = IVec3::new(2, 0, 3);
        assert_eq!(shape_center(&blocks, wall(2), at), Vec2::new(2.5, 3.9375));
        assert_eq!(shape_center(&blocks, wall(3), at), Vec2::new(2.5, 3.0625));
        assert_eq!(shape_center(&blocks, wall(4), at), Vec2::new(2.9375, 3.5));
        assert_eq!(shape_center(&blocks, wall(5), at), Vec2::new(2.0625, 3.5));
        let standing = blocks.get_block_id(chorus_vanilla_data::block_id::STANDING_SIGN).unwrap();
        assert_eq!(shape_center(&blocks, standing, at), Vec2::new(2.5, 3.5));
        let hanging = blocks.get_block_id(chorus_vanilla_data::block_id::OAK_HANGING_SIGN).unwrap();
        assert_eq!(shape_center(&blocks, hanging, at), Vec2::new(2.5, 3.5));
    }

    #[test]
    fn dyes_map_to_the_vanilla_opaque_text_colours() {
        assert_eq!(dye_text_color("minecraft:red_dye"), Some(0xFFB02E26_u32 as i32));
        assert_eq!(dye_text_color("minecraft:light_gray_dye"), Some(0xFF9D9D97_u32 as i32));
        assert_eq!(dye_text_color("minecraft:white_dye"), Some(0xFFF0F0F0_u32 as i32));
        assert_eq!(dye_text_color("minecraft:bone_meal"), None);
        assert_eq!(dye_text_color("minecraft:ink_sac"), None);
    }

    #[test]
    fn a_fresh_side_writes_every_key_and_a_loaded_side_writes_back_only_what_it_had() {
        assert_eq!(SignSide::default().save().len(), 7);
        let mut stored = nbtx::Compound::new();
        stored.insert(TEXT.into(), nbtx::Value::String("kept".into()));
        assert_eq!(SignSide::load(&stored).save(), stored);
    }
}
