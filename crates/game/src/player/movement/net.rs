use crate::actor::net::flags_packet;
use crate::command::permission::CommandPermission;
use crate::entity::components::actor_id::ActorId;
use crate::inventory::PlayerInventory;
use crate::item::item_data::enchantment;
use crate::item::item_stack::ItemStack;
use crate::movement::{InputFlags, MovementAttributes, MovementEffects, MovementInput, ReportedState, StatusFlags};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::PlayerFlags;
use crate::player::effect::{SLOWNESS_PER_LEVEL, SPEED_PER_LEVEL};
use crate::player::gamemode::{Flight, FlySpeed, Gamemode, MayFly};
use crate::player::movement::MovementAbilities;
use crate::player::movement::locomotion::FEET_ARMOR_SLOT;
use crate::player::movement::{AuthoritativeMovement, ClientReported, ClientResyncRequest, ForcedMoveRequest, MovementCorrection, MovementInputReceived, MovementKickRequest};
use crate::protocol::{BedrockProtocol, PacketReceived};
use crate::registry::item_registry::ItemRegistry;
use bedrock::protocol::v662::enums::AttributeModifierOperation;
use bedrock::protocol::v662::enums::AttributeOperands;
use bedrock::protocol::v662::packets::MoveActorAbsolutePacket;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v662::types::MoveActorAbsoluteData;
use bedrock::protocol::v729::packets::AttributeData;
use bedrock::protocol::v729::packets::AttributeModifier;
use bedrock::protocol::v729::packets::UpdateAttributesPacket;
use bedrock::protocol::v827::enums::PredictionType;
use bedrock::protocol::v827::packets::CorrectPlayerMovePredictionPacket;
use bedrock::protocol::v975::packets::MovementPredictionSyncPacket;
use bedrock::protocol::v2168::enums::ActorFlags;
use bedrock::protocol::v2193::packets::PlayerAuthInputPacket;
use bedrock::protocol::v2259::enums::InputMode;
use bedrock::protocol::v2259::enums::PlayerAuthInputData;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::*;
use glam::{Vec2, Vec3};

const SPRINT_MODIFIER_ID: &str = "D208FC00-42AA-4AAD-9276-D5446530DE43";
const SPRINT_MODIFIER_NAME: &str = "Sprinting speed boost";
const SPRINT_MODIFIER_AMOUNT: f32 = 0.3;
const SPEED_MODIFIER_ID: &str = "91AEAA56-376B-4498-935B-2F7F68070635";
const SPEED_MODIFIER_NAME: &str = "MovementSpeed";
const SLOWNESS_MODIFIER_ID: &str = "7107DE5E-7CE8-4030-940E-514C1F160890";
const SLOWNESS_MODIFIER_NAME: &str = "MovementSlowdown";
const SOUL_SPEED_MODIFIER_ID: &str = "87F46A96-686F-4796-B035-22E16EE9E038";
const SOUL_SPEED_MODIFIER_NAME: &str = "Sprinting speed boost";
const MOVE_ON_GROUND: i8 = 1;
const MOVE_FORCE_LOCAL_ENTITY: i8 = 4;

/// Breathing is missing here, as the client turns it off by itself under water.
const MODE_FLAGS: [ActorFlags; 5] = [ActorFlags::HasGravity, ActorFlags::CanWalk, ActorFlags::CanClimb, ActorFlags::HasCollision, ActorFlags::Silent];

fn bit(flag: ActorFlags) -> u128 {
    1u128 << flag as u32
}

fn mode_flag_mask() -> u128 {
    MODE_FLAGS.into_iter().fold(0, |bits, flag| bits | bit(flag))
}

fn status_from_flags(flags: u128) -> StatusFlags {
    let has = |flag: ActorFlags| flags & bit(flag) != 0;
    StatusFlags {
        sneaking: has(ActorFlags::Sneaking),
        sprinting: has(ActorFlags::Sprinting),
        gliding: has(ActorFlags::Gliding),
        swimming: has(ActorFlags::Swimming),
        crawling: has(ActorFlags::Crawling),
    }
}

fn descend_intent(mode: &InputMode, has: impl Fn(PlayerAuthInputData) -> bool) -> bool {
    match mode {
        InputMode::Mouse => has(PlayerAuthInputData::Sneaking),
        InputMode::Touch => has(PlayerAuthInputData::DescendBlock),
        InputMode::GamePad | InputMode::Count => has(PlayerAuthInputData::SneakToggleDown) && has(PlayerAuthInputData::SneakDown) && has(PlayerAuthInputData::Sneaking),
        _ => false,
    }
}

pub fn decode_input(packet: &PlayerAuthInputPacket<BedrockProtocol>) -> MovementInput {
    let flags = &packet.input_data;
    let has = |flag: PlayerAuthInputData| flags.contains(&flag);
    MovementInput {
        eye_position: Vec3::new(packet.player_position.0, packet.player_position.1, packet.player_position.2),
        rotation: Vec2::new(packet.player_rotation.0, packet.player_rotation.1),
        interact_rotation: Vec2::new(packet.interact_rotation.0, packet.interact_rotation.1),
        move_vector: Vec2::new(packet.move_vector.0, packet.move_vector.1),
        analog_move_vector: Vec2::new(packet.analog_move_vector.0, packet.analog_move_vector.1),
        delta: Vec3::new(packet.pos_delta.0, packet.pos_delta.1, packet.pos_delta.2),
        tick: packet.client_tick,
        flags: InputFlags {
            jumping: has(PlayerAuthInputData::StartJumping),
            jump_held: has(PlayerAuthInputData::Jumping),
            sneaking: has(PlayerAuthInputData::Sneaking),
            sneak_down: has(PlayerAuthInputData::SneakDown),
            descend_block: has(PlayerAuthInputData::Descend),
            descend_through_blocks: descend_intent(&packet.input_mode, has),
            up: has(PlayerAuthInputData::Up),
            down: has(PlayerAuthInputData::Down),
            left: has(PlayerAuthInputData::Left),
            right: has(PlayerAuthInputData::Right),
            up_left: has(PlayerAuthInputData::UpLeft),
            up_right: has(PlayerAuthInputData::UpRight),
            down_left: has(PlayerAuthInputData::DownLeft),
            down_right: has(PlayerAuthInputData::DownRight),
            horizontal_collision: has(PlayerAuthInputData::HorizontalCollision),
            vertical_collision: has(PlayerAuthInputData::VerticalCollision),
            sprinting: has(PlayerAuthInputData::Sprinting),
            start_sprinting: has(PlayerAuthInputData::StartSprinting),
            stop_sprinting: has(PlayerAuthInputData::StopSprinting),
            start_flying: has(PlayerAuthInputData::StartFlying),
            stop_flying: has(PlayerAuthInputData::StopFlying),
            ascend: has(PlayerAuthInputData::WantUp),
            ascend_slow: has(PlayerAuthInputData::WantUpSlow),
            descend: has(PlayerAuthInputData::WantDown),
            descend_slow: has(PlayerAuthInputData::WantDownSlow),
            start_gliding: has(PlayerAuthInputData::StartGliding),
            stop_gliding: has(PlayerAuthInputData::StopGliding),
            start_swimming: has(PlayerAuthInputData::StartSwimming),
            stop_swimming: has(PlayerAuthInputData::StopSwimming),
            start_crawling: has(PlayerAuthInputData::StartCrawling),
            stop_crawling: has(PlayerAuthInputData::StopCrawling),
            handled_teleport: has(PlayerAuthInputData::HandleTeleport),
        },
    }
}

pub fn correction_packet(message: &MovementCorrection) -> BedrockProtocol {
    BedrockProtocol::CorrectPlayerMovePredictionPacket(
        CorrectPlayerMovePredictionPacket {
            prediction_type: PredictionType::Player,
            position: (message.eye_position.x, message.eye_position.y, message.eye_position.z),
            velocity: (message.velocity.x, message.velocity.y, message.velocity.z),
            rotation: (message.rotation.x, message.rotation.y),
            vehicle_angular_velocity: None,
            on_ground: message.on_ground,
            tick: message.tick,
        }
        .into(),
    )
}

fn speed_modifier(id: &str, name: &str, amount: f32) -> AttributeModifier<BedrockProtocol> {
    AttributeModifier {
        id: id.to_string(),
        name: name.to_string(),
        amount,
        operation: AttributeModifierOperation::MultiplyTotal,
        operand: AttributeOperands::Current,
        is_serializable: false,
    }
}

fn soul_speed_modifier(amount: f32) -> AttributeModifier<BedrockProtocol> {
    AttributeModifier {
        id: SOUL_SPEED_MODIFIER_ID.to_string(),
        name: SOUL_SPEED_MODIFIER_NAME.to_string(),
        amount,
        operation: AttributeModifierOperation::Addition,
        operand: AttributeOperands::Current,
        is_serializable: false,
    }
}

fn speed_modifiers(sprinting: bool, effects: &MovementEffects, soul_speed_boost: Option<f32>) -> Vec<AttributeModifier<BedrockProtocol>> {
    let per_level = |amplifier: u8, amount: f32| (f32::from(amplifier) + 1.0) * amount;
    let mut modifiers: Vec<_> = soul_speed_boost.map(soul_speed_modifier).into_iter().collect();
    if sprinting {
        modifiers.push(speed_modifier(SPRINT_MODIFIER_ID, SPRINT_MODIFIER_NAME, SPRINT_MODIFIER_AMOUNT));
    }
    if let Some(amplifier) = effects.speed {
        modifiers.push(speed_modifier(SPEED_MODIFIER_ID, SPEED_MODIFIER_NAME, per_level(amplifier, SPEED_PER_LEVEL)));
    }
    if let Some(amplifier) = effects.slowness {
        modifiers.push(speed_modifier(SLOWNESS_MODIFIER_ID, SLOWNESS_MODIFIER_NAME, per_level(amplifier, -SLOWNESS_PER_LEVEL)));
    }
    modifiers
}

fn modified_value(value: f32, modifiers: &[AttributeModifier<BedrockProtocol>]) -> f32 {
    let of = |operation| modifiers.iter().filter(move |modifier| modifier.operation == operation);
    let added = value + of(AttributeModifierOperation::Addition).map(|modifier| modifier.amount).sum::<f32>();
    of(AttributeModifierOperation::MultiplyTotal).fold(added, |value, modifier| value * (1.0 + modifier.amount)).max(0.0)
}

pub fn movement_attributes_packet(actor: &ActorId, attributes: &MovementAttributes, sprinting: bool, effects: &MovementEffects, soul_speed_boost: Option<f32>) -> BedrockProtocol {
    let attribute = |name: &str, value: f32, modifiers: Vec<AttributeModifier<BedrockProtocol>>| AttributeData {
        min_value: 0.0,
        max_value: f32::MAX,
        current_value: modified_value(value, &modifiers),
        default_min: 0.0,
        default_max: f32::MAX,
        default_value: value,
        attribute_name: name.to_string(),
        attribute_modifiers: modifiers,
    };
    BedrockProtocol::UpdateAttributesPacket(
        UpdateAttributesPacket {
            target_runtime_id: ActorRuntimeID(actor.runtime_id),
            attribute_list: vec![
                attribute("minecraft:movement", attributes.speed, speed_modifiers(sprinting, effects, soul_speed_boost)),
                attribute("minecraft:underwater_movement", attributes.underwater_speed, vec![]),
                attribute("minecraft:lava_movement", attributes.lava_speed, vec![]),
            ],
            ticks_since_sim_started: 0,
        }
        .into(),
    )
}

pub fn decode_player_input(
    mut reader: MessageReader<PacketReceived<PlayerAuthInputPacket<BedrockProtocol>>>,
    players: Query<(&Session, &MovementAbilities, &AuthoritativeMovement, Option<&PlayerFlags>)>,
    mut writer: MessageWriter<MovementInputReceived>,
) {
    for event in reader.read() {
        let packet = &event.packet;
        let Ok((session, abilities, movement, flags)) = players.get(event.entity) else {
            continue;
        };
        if session.get_state() != SessionState::Play {
            continue;
        }
        let mut input = decode_input(packet);
        if !abilities.can_glide {
            input.flags.start_gliding = false;
            input.flags.stop_gliding |= movement.state.gliding || flags.is_some_and(|flags| flags.gliding);
        }
        writer.write(MovementInputReceived { entity: event.entity, input });
    }
}

pub fn decode_client_report(
    mut reader: MessageReader<PacketReceived<MovementPredictionSyncPacket<BedrockProtocol>>>,
    mut players: Query<(&mut Session, &ActorId, &Gamemode, &PlayerFlags)>,
    mut writer: MessageWriter<ClientReported>,
) {
    let mut corrected: Vec<Entity> = Vec::new();
    for event in reader.read() {
        let packet = &event.packet;
        let Ok((mut session, actor, gamemode, flags)) = players.get_mut(event.entity) else {
            continue;
        };
        if session.get_state() != SessionState::Play {
            continue;
        }
        if (packet.flags ^ gamemode.actor_flag_bits()) & mode_flag_mask() != 0 && !corrected.contains(&event.entity) {
            corrected.push(event.entity);
            session.send(flags_packet(actor, gamemode, flags));
        }
        writer.write(ClientReported {
            entity: event.entity,
            report: ReportedState {
                attributes: MovementAttributes {
                    speed: packet.speed,
                    underwater_speed: packet.underwater_speed,
                    lava_speed: packet.lava_speed,
                    jump_strength: packet.jump_strength,
                },
                flying: packet.is_flying,
                status: status_from_flags(packet.flags),
                bounds: [packet.bounding_box.0, packet.bounding_box.1, packet.bounding_box.2],
            },
        });
    }
}

pub fn send_movement_kicks(mut reader: MessageReader<MovementKickRequest>, mut sessions: Query<&mut Session>) {
    for message in reader.read() {
        if let Ok(mut session) = sessions.get_mut(message.entity) {
            session.close(Some("multiplayer.disconnect.invalid_player_movement"));
        }
    }
}

pub fn send_corrections(mut reader: MessageReader<MovementCorrection>, mut sessions: Query<&mut Session>) {
    for message in reader.read() {
        if let Ok(mut session) = sessions.get_mut(message.entity) {
            session.send(correction_packet(message));
        }
    }
}

pub fn forced_move_packet(actor: &ActorId, message: &ForcedMoveRequest) -> BedrockProtocol {
    BedrockProtocol::MoveActorAbsolutePacket(
        MoveActorAbsolutePacket {
            move_data: MoveActorAbsoluteData {
                actor_runtime_id: ActorRuntimeID(actor.runtime_id),
                header: MOVE_FORCE_LOCAL_ENTITY | if message.on_ground { MOVE_ON_GROUND } else { 0 },
                position: (message.eye_position.x, message.eye_position.y, message.eye_position.z),
                rotation_x: crate::actor::net::angle(message.rotation.x),
                rotation_y: crate::actor::net::angle(message.rotation.y),
                rotation_y_head: crate::actor::net::angle(message.rotation.y),
            },
        }
        .into(),
    )
}

pub fn send_forced_moves(mut reader: MessageReader<ForcedMoveRequest>, mut players: Query<(&mut Session, &ActorId)>) {
    for message in reader.read() {
        if let Ok((mut session, actor)) = players.get_mut(message.entity) {
            session.send(forced_move_packet(actor, message));
        }
    }
}

const ITEM_USE_MOVEMENT_MODIFIER: f32 = 0.35;

pub fn equipment_movement(inventory: &PlayerInventory, items: &ItemRegistry, abilities: &MovementAbilities, using_item: bool, effects: &mut MovementEffects) {
    let level = |stack: &ItemStack, id| stack.enchantment_level(id).min(u16::from(u8::MAX)) as u8;
    let armor = inventory.armor().slots();
    let feet = armor.get(FEET_ARMOR_SLOT).filter(|stack| !stack.is_empty());
    effects.depth_strider = armor.iter().map(|stack| level(stack, enchantment::DEPTH_STRIDER)).max().unwrap_or(0);
    effects.soul_speed = feet.map_or(0, |stack| level(stack, enchantment::SOUL_SPEED));
    effects.walks_on_powder_snow = abilities.walks_on_powder_snow;
    effects.item_use_slowdown = using_item.then(|| items.use_movement_modifier(inventory.held_item().id).unwrap_or(ITEM_USE_MOVEMENT_MODIFIER));
}

type EquipmentChanged = Or<(Changed<PlayerInventory>, Changed<PlayerFlags>, Changed<MovementAbilities>, Added<AuthoritativeMovement>)>;

pub fn apply_equipment(items: Res<ItemRegistry>, mut players: Query<(&PlayerInventory, &PlayerFlags, &MovementAbilities, &mut AuthoritativeMovement), EquipmentChanged>) {
    for (inventory, flags, abilities, mut movement) in &mut players {
        let mut effects = movement.state.effects;
        equipment_movement(inventory, &items, abilities, flags.using_item, &mut effects);
        if movement.state.effects != effects {
            movement.state.effects = effects;
        }
    }
}

fn with_status(flags: &PlayerFlags, status: StatusFlags) -> PlayerFlags {
    PlayerFlags {
        sneaking: status.sneaking,
        sprinting: status.sprinting,
        gliding: status.gliding,
        swimming: status.swimming,
        crawling: status.crawling,
        ..*flags
    }
}

type Resynced = (
    &'static mut Session,
    &'static ActorId,
    &'static Gamemode,
    &'static PlayerFlags,
    &'static FlySpeed,
    &'static CommandPermission,
    &'static AuthoritativeMovement,
    Option<&'static MayFly>,
);

pub fn send_resyncs(mut reader: MessageReader<ClientResyncRequest>, mut players: Query<Resynced>) {
    for message in reader.read() {
        let Ok((mut session, actor, gamemode, flags, fly_speed, permission, movement, may_fly)) = players.get_mut(message.entity) else {
            continue;
        };
        if message.discrepancy.attributes {
            let state = &movement.state;
            session.send(movement_attributes_packet(actor, &state.attributes, state.sprinting, &state.effects, state.soul_speed_boost));
        }
        if message.discrepancy.flying {
            session.send(gamemode.abilities_packet(actor, permission.0, Flight::of(gamemode, may_fly), Some(movement.state.flying), *fly_speed));
        }
        if message.discrepancy.status {
            session.send(flags_packet(actor, gamemode, &with_status(flags, movement.state.status())));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::item_data::ItemData;

    fn registry() -> ItemRegistry {
        use bevy_ecs::system::RunSystemOnce;

        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).expect("item registry loads");
        world.remove_resource::<ItemRegistry>().expect("item registry inserted")
    }

    fn enchanted(items: &ItemRegistry, identifier: &str, enchantments: Vec<(u16, u16)>) -> ItemStack {
        ItemStack {
            id: items.get(identifier).expect("a vanilla item"),
            count: 1,
            ..ItemStack::default()
        }
        .with_data(Some(ItemData { enchantments, ..ItemData::default() }))
    }

    #[test]
    fn worn_armor_and_the_used_item_reach_the_movement_simulation() {
        let items = registry();
        let walker = MovementAbilities {
            walks_on_powder_snow: true,
            ..MovementAbilities::default()
        };
        let mut inventory = PlayerInventory::new();
        inventory.armor_mut().set(0, enchanted(&items, "minecraft:iron_helmet", vec![(enchantment::DEPTH_STRIDER, 1)]));
        inventory.armor_mut().set(
            FEET_ARMOR_SLOT,
            enchanted(&items, "minecraft:leather_boots", vec![(enchantment::DEPTH_STRIDER, 2), (enchantment::SOUL_SPEED, 3)]),
        );
        inventory.main_mut().set(0, enchanted(&items, "minecraft:apple", Vec::new()));
        let mut effects = MovementEffects::default();
        equipment_movement(&inventory, &items, &walker, true, &mut effects);
        assert_eq!(
            (effects.depth_strider, effects.soul_speed, effects.walks_on_powder_snow, effects.item_use_slowdown),
            (2, 3, true, Some(0.35))
        );

        inventory.armor_mut().set(FEET_ARMOR_SLOT, enchanted(&items, "minecraft:iron_boots", Vec::new()));
        inventory.main_mut().set(0, enchanted(&items, "minecraft:iron_spear", Vec::new()));
        equipment_movement(&inventory, &items, &MovementAbilities::default(), true, &mut effects);
        assert_eq!(
            (effects.depth_strider, effects.soul_speed, effects.walks_on_powder_snow, effects.item_use_slowdown),
            (1, 0, false, Some(1.0))
        );
        equipment_movement(&inventory, &items, &MovementAbilities::default(), false, &mut effects);
        assert_eq!(effects.item_use_slowdown, None);
    }

    #[test]
    fn the_descend_intent_follows_the_input_mode() {
        let held = |flags: &'static [PlayerAuthInputData]| move |flag: PlayerAuthInputData| flags.contains(&flag);
        assert!(descend_intent(&InputMode::Mouse, held(&[PlayerAuthInputData::Sneaking])));
        assert!(!descend_intent(&InputMode::Mouse, held(&[PlayerAuthInputData::DescendBlock])));
        assert!(descend_intent(&InputMode::Touch, held(&[PlayerAuthInputData::DescendBlock])));
        assert!(!descend_intent(&InputMode::Touch, held(&[PlayerAuthInputData::Sneaking])));
        let pad = [PlayerAuthInputData::SneakToggleDown, PlayerAuthInputData::SneakDown, PlayerAuthInputData::Sneaking];
        assert!(descend_intent(&InputMode::GamePad, |flag| pad.contains(&flag)));
        assert!(!descend_intent(&InputMode::GamePad, held(&[PlayerAuthInputData::Sneaking])));
        assert!(!descend_intent(&InputMode::Undefined, |flag| pad.contains(&flag)));
    }

    #[test]
    fn speed_effects_and_sprint_travel_as_modifiers_on_the_movement_attribute() {
        let effects = MovementEffects {
            speed: Some(1),
            slowness: Some(0),
            ..MovementEffects::default()
        };
        let BedrockProtocol::UpdateAttributesPacket(packet) = movement_attributes_packet(&ActorId { runtime_id: 1, unique_id: 1 }, &MovementAttributes::default(), true, &effects, None) else {
            panic!("an attribute packet");
        };
        let movement = &packet.attribute_list[0];
        let names: Vec<&str> = movement.attribute_modifiers.iter().map(|modifier| modifier.name.as_str()).collect();
        assert_eq!(names, [SPRINT_MODIFIER_NAME, SPEED_MODIFIER_NAME, SLOWNESS_MODIFIER_NAME]);
        assert!((movement.current_value - 0.1 * 1.3 * 1.4 * 0.85).abs() < 1e-6, "{}", movement.current_value);
    }

    #[test]
    fn a_correction_carries_the_server_rotation() {
        let message = MovementCorrection {
            entity: Entity::PLACEHOLDER,
            eye_position: Vec3::new(1.0, 2.0, 3.0),
            velocity: Vec3::ZERO,
            rotation: glam::Vec2::new(12.5, -90.0),
            on_ground: true,
            tick: 7,
        };
        let BedrockProtocol::CorrectPlayerMovePredictionPacket(packet) = correction_packet(&message) else {
            panic!("a correction packet");
        };
        assert_eq!(packet.rotation, (12.5, -90.0));
    }

    #[test]
    fn a_swimmer_out_of_breath_is_left_alone_and_a_correction_keeps_them_swimming() {
        use crate::network::session::state::SessionStateChanged;
        use bedrock::protocol::v2168::enums::DataItemType;
        use bevy_ecs::system::RunSystemOnce;

        let swimming = PlayerFlags {
            swimming: true,
            ..PlayerFlags::default()
        };
        let sent = |lost: ActorFlags| {
            let mut world = World::new();
            world.init_resource::<Messages<PacketReceived<MovementPredictionSyncPacket<BedrockProtocol>>>>();
            world.init_resource::<Messages<ClientReported>>();
            world.init_resource::<Messages<SessionStateChanged>>();
            let gamemode = Gamemode::Survival;
            let actor = ActorId { unique_id: 1, runtime_id: 1 };
            let session = Session::new(
                Entity::PLACEHOLDER,
                crate::network::transport::SessionId {
                    transport: "test",
                    key: "swimmer".into(),
                    encryption: false,
                },
                crate::network::session::login::LoginConfig {
                    options: bedrock::network::login::LoginOptions::default(),
                    settings: bedrock::network::login::NetworkSettings::default(),
                    encryption: false,
                },
                &crate::core::config::NetworkLimitsConfig::default(),
            );
            let entity = world.spawn((session, actor, gamemode, swimming)).id();
            world
                .run_system_once(move |mut sessions: Query<&mut Session>, mut writer: MessageWriter<SessionStateChanged>| {
                    sessions.get_mut(entity).unwrap().set_state(SessionState::Play, &mut writer);
                })
                .unwrap();
            world.write_message(PacketReceived::<MovementPredictionSyncPacket<BedrockProtocol>> {
                entity,
                sequence: 0,
                packet: MovementPredictionSyncPacket {
                    flags: (gamemode.actor_flag_bits() | bit(ActorFlags::Swimming)) & !bit(lost),
                    bounding_box: (0.6, 0.6, 0.6),
                    speed: 0.1,
                    underwater_speed: 0.02,
                    lava_speed: 0.02,
                    jump_strength: 0.42,
                    health: 20.0,
                    hunger: 20.0,
                    friction_modifier: 1.0,
                    bounciness: 0.0,
                    air_drag_modifier: 1.0,
                    runtime_entity_id: ActorRuntimeID(1),
                    is_flying: false,
                },
            });
            world.run_system_once(decode_client_report).unwrap();
            world.get::<Session>(entity).unwrap().queued().to_vec()
        };
        assert!(sent(ActorFlags::Breathing).is_empty());
        let corrected = sent(ActorFlags::CanClimb);
        let [BedrockProtocol::SetActorDataPacket(packet)] = corrected.as_slice() else {
            panic!("one correction");
        };
        let DataItemType::Int64(low) = packet.actor_data[0].data_item_type else {
            panic!("the flags");
        };
        assert_ne!(low & (1 << ActorFlags::Swimming as i64), 0);
    }
}
