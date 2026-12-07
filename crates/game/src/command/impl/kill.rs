use crate::command::command_definition::CommandDefinition;
use crate::command::parameter::{ArgumentType, CommandParameter};
use crate::command::targets;
use crate::player::health::{DamageIds, DamageRequest, DamageSource, Dead};
use bevy_ecs::entity::Entity;
use chorus_core::permission::PermissionLevel;

pub const KILL_COMMAND: CommandDefinition = CommandDefinition::new("kill", "Kills you or another player", |context, args| {
    let selected = targets::players(context, args.string("target").unwrap_or("@s"))?;
    let living: Vec<Entity> = selected.iter().copied().filter(|entity| context.world().get::<Dead>(*entity).is_none()).collect();
    if living.is_empty() {
        return Err(format!("{} is already dead.", targets::names(context, &selected)).into());
    }

    for entity in &living {
        let id = context.world_mut().resource_mut::<DamageIds>().allocate();
        context.world_mut().write_message(DamageRequest::new(id, *entity, 0.0, DamageSource::Kill));
    }

    context.reply(format!("Killed {}", targets::names(context, &living)));
    Ok(())
})
.permission(PermissionLevel::Operator)
.overloads(crate::overloads![[CommandParameter::new("target", ArgumentType::Target).optional()]]);
