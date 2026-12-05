use crate::command::command_definition::CommandDefinition;
use crate::command::parameter::{ArgumentType, CommandEnum, CommandParameter};
use crate::player::Player;
use crate::player::health::{DamageIds, DamageRequest, DamageSource};
use crate::values;
use chorus_core::permission::PermissionLevel;

const DAMAGE_CAUSES: CommandEnum = CommandEnum::new("DamageCause", values!["generic", "void", "fall", "magic", "poison", "wither"]);

pub const DAMAGE_COMMAND: CommandDefinition = CommandDefinition::new("damage", "Damages you", |context, args| {
    let amount = args.float("amount").ok_or("an amount is required.")?;
    if amount <= 0.0 {
        return Err("The amount must be greater than 0.".to_owned());
    }
    let cause = args.string("cause").unwrap_or("generic");
    let source = DamageSource::from_alias(cause).ok_or_else(|| format!("\"{cause}\" is not a valid damage cause."))?;
    if context.get::<Player>().is_none() {
        return Err("must be sent by player!".to_owned());
    }

    let entity = context.sender();
    let id = context.world_mut().resource_mut::<DamageIds>().allocate();
    context.world_mut().write_message(DamageRequest::new(id, entity, amount, source));

    context.reply(format!("Dealt {amount} damage to yourself"));
    Ok(())
})
.permission(PermissionLevel::Operator)
.overloads(crate::overloads![[CommandParameter::new("amount", ArgumentType::Float), CommandParameter::enumeration("cause", DAMAGE_CAUSES).optional()]]);
