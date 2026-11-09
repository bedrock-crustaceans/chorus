use super::kill::resolve_player;
use crate::command::command_definition::CommandDefinition;
use crate::command::parameter::{ArgumentType, CommandParameter};
use crate::player::experience::Experience;
use crate::player::identity::PlayerIdentity;
use chorus_core::permission::PermissionLevel;

pub const XP_COMMAND: CommandDefinition = CommandDefinition::new("xp", "Adds or removes player experience", |context, args| {
    let entity = resolve_player(context, args.string("target").unwrap_or("@s"))?;
    let name = context.world().get::<PlayerIdentity>(entity).map(|identity| identity.name().to_owned()).unwrap_or_default();
    let amount = args.int("amount").ok_or("an amount is required.")?;
    let levels = args.overload() == 1;

    if !levels && amount < 0 {
        context.reply_translated("commands.xp.failure.widthdrawXp", Vec::new(), "Cannot give player negative experience points");
        return Ok(());
    }

    let Some(mut experience) = context.world_mut().get_mut::<Experience>(entity) else {
        return Err(format!("{name} cannot have experience."));
    };
    if levels {
        experience.add_levels(amount);
    } else {
        experience.add_points(amount);
    }

    match (levels, amount < 0) {
        (false, _) => context.reply_translated("commands.xp.success", vec![amount.to_string(), name.clone()], format!("Gave {amount} experience points to {name}")),
        (true, false) => context.reply_translated("commands.xp.success.levels", vec![amount.to_string(), name.clone()], format!("Gave {amount} experience levels to {name}")),
        (true, true) => {
            let taken = amount.unsigned_abs().to_string();
            context.reply_translated("commands.xp.success.negative.levels", vec![taken.clone(), name.clone()], format!("Took {taken} experience levels from {name}"));
        }
    }
    Ok(())
})
.permission(PermissionLevel::Operator)
.overloads(crate::overloads![
    [CommandParameter::new("amount", ArgumentType::Int), CommandParameter::new("target", ArgumentType::Target).optional()],
    [CommandParameter::postfix("amount", "L"), CommandParameter::new("target", ArgumentType::Target).optional()],
]);
