use crate::command::command_definition::CommandDefinition;
use crate::command::parameter::{ArgumentType, CommandEnum, CommandParameter};
use crate::command::targets;
use crate::player::effect::{ActiveEffect, EffectKind, Effects, seconds_to_ticks};
use bevy_ecs::entity::Entity;
use crate::values;
use chorus_core::permission::PermissionLevel;

const DEFAULT_SECONDS: i32 = 30;
const MAX_SECONDS: i32 = 1_000_000;
const MAX_AMPLIFIER: i32 = 255;

const EFFECTS: CommandEnum = CommandEnum::new(
    "Effect",
    values![
        "speed",
        "slowness",
        "haste",
        "mining_fatigue",
        "strength",
        "instant_health",
        "instant_damage",
        "jump_boost",
        "nausea",
        "regeneration",
        "resistance",
        "fire_resistance",
        "water_breathing",
        "invisibility",
        "blindness",
        "night_vision",
        "hunger",
        "weakness",
        "poison",
        "wither",
        "health_boost",
        "absorption",
        "saturation",
        "levitation",
        "fatal_poison",
        "conduit_power",
        "slow_falling",
        "bad_omen",
        "village_hero",
        "darkness",
        "trial_omen",
        "wind_charged",
        "weaving",
        "oozing",
        "infested",
        "raid_omen",
        "freezing"
    ],
);
const BOOLEAN: CommandEnum = CommandEnum::new("Boolean", values!["true", "false"]);

pub const EFFECT_COMMAND: CommandDefinition = CommandDefinition::new("effect", "Adds or removes status effects", |context, args| {
    let selected = targets::players(context, args.string("target").unwrap_or("@s"))?;
    let name = targets::names(context, &selected);

    if args.overload() == 0 {
        let removed = selected.iter().filter(|entity| context.world_mut().get_mut::<Effects>(**entity).is_some_and(|mut effects| effects.clear() > 0)).count();
        if removed == 0 {
            return Err(format!("{name} has no effects to remove.").into());
        }
        context.reply_translated("commands.effect.success.removed.all", vec![name.clone()], format!("Took all effects from {name}"));
        return Ok(());
    }

    let effect_name = args.string("effect").unwrap_or_default();
    let kind = EffectKind::from_name(effect_name).ok_or_else(|| format!("\"{effect_name}\" is not a valid effect."))?;
    let seconds = args.int("seconds").unwrap_or(DEFAULT_SECONDS);
    if !(0..=MAX_SECONDS).contains(&seconds) {
        return Err(format!("The duration must be between 0 and {MAX_SECONDS} seconds.").into());
    }
    let amplifier = args.int("amplifier").unwrap_or(0);
    if !(0..=MAX_AMPLIFIER).contains(&amplifier) {
        return Err(format!("The amplifier must be between 0 and {MAX_AMPLIFIER}.").into());
    }
    let hide_particles = args.string("hideParticles") == Some("true");

    let affected: Vec<Entity> = selected.iter().copied().filter(|entity| context.world().get::<Effects>(*entity).is_some()).collect();
    if affected.is_empty() {
        return Err(format!("{name} cannot have effects.").into());
    }
    let name = targets::names(context, &affected);
    if seconds == 0 && !kind.is_instant() {
        let removed = affected.iter().filter(|entity| context.world_mut().get_mut::<Effects>(**entity).is_some_and(|mut effects| effects.remove(kind))).count();
        if removed == 0 {
            return Err(format!("{name} does not have {}.", kind.name()).into());
        }
        context.reply_translated("commands.effect.success.removed", vec![kind.translation_key(), name.clone()], format!("Took {} from {name}", kind.name()));
        return Ok(());
    }

    let effect = ActiveEffect {
        amplifier: amplifier as u8,
        remaining: if kind.is_instant() { 1 } else { seconds_to_ticks(seconds) },
        ambient: false,
        show_particles: !hide_particles,
    };
    for entity in &affected {
        if let Some(mut effects) = context.world_mut().get_mut::<Effects>(*entity) {
            effects.set(kind, effect);
        }
    }
    context.reply_translated(
        "commands.effect.success",
        vec![kind.translation_key(), amplifier.to_string(), name.clone(), seconds.to_string()],
        format!("Gave {} * {amplifier} to {name} for {seconds} seconds", kind.name()),
    );
    Ok(())
})
.permission(PermissionLevel::Operator)
.overloads(crate::overloads![
    [CommandParameter::new("target", ArgumentType::Target), CommandParameter::literal("clear")],
    [
        CommandParameter::new("target", ArgumentType::Target),
        CommandParameter::enumeration("effect", EFFECTS),
        CommandParameter::new("seconds", ArgumentType::Int).optional(),
        CommandParameter::new("amplifier", ArgumentType::Int).optional(),
        CommandParameter::enumeration("hideParticles", BOOLEAN).optional(),
    ],
]);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn effect_enum_matches_the_table() {
        let effects = EFFECTS;
        let names: Vec<&str> = effects.values.iter().map(|value| value.as_ref()).collect();
        let table: Vec<&str> = EffectKind::ALL.iter().map(|kind| kind.name()).collect();
        assert_eq!(names, table);
    }
}
