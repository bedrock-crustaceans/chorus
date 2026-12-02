use crate::entity::components::actor_id::ActorId;
use crate::item::item_data::enchantment;
use crate::network::BedrockProtocol;
use crate::network::handler::PacketReceivedMessage;
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::player::PlayerFlags;
use crate::player::combat::KnockbackParameters;
use crate::player::gamemode::Gamemode;
use crate::player::health::cause;
use crate::player::shield::{BlockedChoice, BlockedKnockback, BlockingItem, ConditionalCause, ItemCooldownStartedMessage, PlayerSwungMessage, Shield, ShieldRules};
use crate::registry::item_registry::ItemRegistry;
use crate::vanilla::actor::flags_packet;
use bedrock::protocol::v662::packets::PlayerStartItemCooldownPacket;
use bedrock::protocol::v898::packets::AnimatePacketAction;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Query, Res, ResMut};

const SHIELD: &str = "minecraft:shield";
const SHIELD_COOLDOWN_TICKS: u32 = 100;
const ACTIVATION_DELAY_TICKS: i64 = 4;
const DEFAULT_SWING_TICKS: i64 = 6;
const BLOCKED_CAUSES: [u8; 6] = [
    cause::ENTITY_ATTACK,
    cause::PROJECTILE,
    cause::BLOCK_EXPLOSION,
    cause::ENTITY_EXPLOSION,
    cause::THORNS,
    cause::FIREWORKS,
];
const CONTACT_BLOCKERS: [&str; 1] = ["minecraft:pufferfish"];
const BLOCK_SOUND: &str = "item.shield.block";
const BREAK_SOUND: &str = "item.break";
const BREAKER_TAG: &str = "minecraft:is_axe";
const SHIELD_COOLDOWN_CATEGORY: &str = "shield";
const RAVAGER_BLOCKED_STRENGTH: f32 = 3.0;
const RAVAGER_STUN_EVENT: &str = "minecraft:become_stunned";
const RAVAGER_STUNNED_STRENGTH: f32 = 1.5;
const COOLDOWN_NAMESPACE: &str = "minecraft";
const ATTACKER_KNOCKBACK: KnockbackParameters = KnockbackParameters {
    power: 0.6,
    height: 0.6,
    height_cap: 0.4,
    retention: 0.5,
};

pub fn vanilla_shield_rules() -> ShieldRules {
    ShieldRules {
        breaker_tag: Some(BREAKER_TAG.to_string()),
        activation_delay: ACTIVATION_DELAY_TICKS,
        default_swing_ticks: DEFAULT_SWING_TICKS,
        blocked_causes: BLOCKED_CAUSES.iter().fold(0, |mask, cause| mask | (1 << cause)),
        conditional_causes: vec![ConditionalCause {
            cause: cause::CONTACT,
            damagers: CONTACT_BLOCKERS.iter().map(|name| name.to_string()).collect(),
        }],
        block_sound: BLOCK_SOUND,
        break_sound: BREAK_SOUND,
        attacker_knockback: ATTACKER_KNOCKBACK,
        piercing_enchantment: Some(enchantment::PIERCING),
        loyalty_enchantment: Some(enchantment::LOYALTY),
        ..ShieldRules::default()
    }
}

pub fn vanilla_ravager_blocked() -> BlockedKnockback {
    BlockedKnockback {
        strength: RAVAGER_BLOCKED_STRENGTH,
        choices: vec![
            BlockedChoice {
                weight: 1,
                event: Some(RAVAGER_STUN_EVENT.to_string()),
                strength: RAVAGER_STUNNED_STRENGTH,
            },
            BlockedChoice {
                weight: 1,
                event: None,
                strength: RAVAGER_BLOCKED_STRENGTH,
            },
        ],
    }
}

pub fn register_shield_items(items: Res<ItemRegistry>, mut rules: ResMut<ShieldRules>) {
    if let Some(id) = items.get(SHIELD) {
        rules.items.insert(
            id,
            BlockingItem {
                cooldown_ticks: SHIELD_COOLDOWN_TICKS,
                cooldown_category: SHIELD_COOLDOWN_CATEGORY.to_string(),
            },
        );
    }
}

pub fn decode_swings(mut reader: MessageReader<PacketReceivedMessage>, mut writer: MessageWriter<PlayerSwungMessage>) {
    for message in reader.read() {
        let BedrockProtocol::AnimatePacket(packet) = &message.packet else { continue };
        if matches!(packet.action, AnimatePacketAction::Swing) {
            writer.write(PlayerSwungMessage { entity: message.entity });
        }
    }
}

fn namespaced(category: &str) -> String {
    if category.contains(':') {
        category.to_string()
    } else {
        format!("{COOLDOWN_NAMESPACE}:{category}")
    }
}

pub fn send_item_cooldowns(mut reader: MessageReader<ItemCooldownStartedMessage>, mut sessions: Query<&mut Session>) {
    for started in reader.read() {
        let Ok(mut session) = sessions.get_mut(started.entity) else { continue };
        if session.get_state() != SessionState::Play {
            continue;
        }
        session.send(BedrockProtocol::PlayerStartItemCooldownPacket(
            PlayerStartItemCooldownPacket {
                item_category: namespaced(&started.category),
                duration_ticks: started.ticks as i32,
            }
            .into(),
        ));
    }
}

pub fn send_own_shield_flags(mut players: Query<(&mut Session, &ActorId, &Gamemode, &PlayerFlags, &mut Shield)>) {
    for (mut session, actor, gamemode, flags, mut shield) in &mut players {
        if shield.echoed() == flags.shield {
            continue;
        }
        shield.set_echoed(flags.shield);
        if session.get_state() == SessionState::Play {
            session.send(flags_packet(actor, gamemode, flags));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cooldown_categories_get_the_default_namespace() {
        assert_eq!(namespaced("shield"), "minecraft:shield");
        assert_eq!(namespaced("custom:shield"), "custom:shield");
    }

    #[test]
    fn vanilla_rules_carry_the_decompiled_constants() {
        let rules = vanilla_shield_rules();
        assert_eq!(rules.activation_delay, 4);
        assert_eq!(rules.attacker_knockback, ATTACKER_KNOCKBACK);
        assert_eq!(rules.block_sound, "item.shield.block");
        assert_eq!(rules.default_swing_ticks, 6);
    }

    #[test]
    fn the_ravager_chooses_between_the_stun_and_full_strength() {
        use crate::actor::ai::AiRng;
        let ravager = vanilla_ravager_blocked();
        let mut rng = AiRng::new(3);
        let outcomes: Vec<(f32, Option<&str>)> = (0..64).map(|_| ravager.choose(&mut rng)).collect();
        assert!(outcomes.contains(&(1.5, Some("minecraft:become_stunned"))));
        assert!(outcomes.contains(&(3.0, None)));
        assert!(outcomes.iter().all(|outcome| matches!(outcome, (1.5, Some(_)) | (3.0, None))));
    }

    #[test]
    fn the_blocked_cause_mask_matches_the_decompiled_value() {
        assert_eq!(vanilla_shield_rules().blocked_causes, 0x840c0c);
    }

    #[test]
    fn contact_damage_is_blocked_only_from_a_pufferfish() {
        use crate::player::health::{DamageId, DamageRequest, DamageSource};
        use bevy_ecs::prelude::Entity;
        let rules = vanilla_shield_rules();
        let request = DamageRequest::new(DamageId(1), Entity::PLACEHOLDER, 2.0, DamageSource::Contact(Entity::PLACEHOLDER));
        assert!(rules.blocks(&request, Some("minecraft:pufferfish")));
        assert!(!rules.blocks(&request, Some("minecraft:cactus")));
        assert!(!rules.blocks(&request, None));
    }
}
