use crate::command::command_definition::CommandDefinition;
use crate::command::command_message::CommandMessage;
use crate::command::parameter::{ArgumentType, CommandParameter};
use crate::command::targets;
use crate::player::experience::Experience;
use bevy_ecs::entity::Entity;
use chorus_core::permission::PermissionLevel;

pub const XP_COMMAND: CommandDefinition = CommandDefinition::new("xp", "Adds or removes player experience", |context, args| {
    let selected = targets::players(context, args.string("target").unwrap_or("@s"))?;
    let amount = args.int("amount").ok_or("an amount is required.")?;
    let levels = args.overload() == 1;

    if !levels && amount < 0 {
        return Err(CommandMessage::translated("commands.xp.failure.widthdrawXp", Vec::new(), "Cannot give player negative experience points"));
    }

    let gained: Vec<Entity> = selected.iter().copied().filter(|entity| context.world().get::<Experience>(*entity).is_some()).collect();
    if gained.is_empty() {
        return Err(format!("{} cannot have experience.", targets::names(context, &selected)).into());
    }
    for entity in &gained {
        if let Some(mut experience) = context.world_mut().get_mut::<Experience>(*entity) {
            if levels {
                experience.add_levels(amount);
            } else {
                experience.add_points(amount);
            }
        }
    }
    let name = targets::names(context, &gained);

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
