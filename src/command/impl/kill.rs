use crate::command::command_definition::CommandDefinition;
use crate::command::context::CommandContext;
use crate::command::parameter::{ArgumentType, CommandParameter};
use crate::player::Player;
use crate::player::health::{DamageIds, DamageRequest, DamageSource, Dead};
use crate::player::identity::PlayerIdentity;
use bevy_ecs::entity::Entity;
use chorus_core::permission::PermissionLevel;

pub(super) fn resolve_player(context: &CommandContext, target: &str) -> Result<Entity, String> {
    if target == "@s" {
        return if context.get::<Player>().is_some() { Ok(context.sender()) } else { Err("must be sent by player!".to_owned()) };
    }
    context
        .world()
        .iter_entities()
        .find(|entity| entity.contains::<Player>() && entity.get::<PlayerIdentity>().is_some_and(|identity| identity.name().eq_ignore_ascii_case(target)))
        .map(|entity| entity.id())
        .ok_or_else(|| format!("No player named \"{target}\" is online."))
}

pub const KILL_COMMAND: CommandDefinition = CommandDefinition::new("kill", "Kills you or another player", |context, args| {
    let entity = resolve_player(context, args.string("target").unwrap_or("@s"))?;
    let name = context.world().get::<PlayerIdentity>(entity).map(|identity| identity.name().to_owned()).unwrap_or_default();
    if context.world().get::<Dead>(entity).is_some() {
        return Err(format!("{name} is already dead."));
    }

    let id = context.world_mut().resource_mut::<DamageIds>().allocate();
    context.world_mut().write_message(DamageRequest {
        id,
        entity,
        amount: 0.0,
        source: DamageSource::Kill,
    });

    context.reply(format!("Killed {name}"));
    Ok(())
})
.permission(PermissionLevel::Operator)
.overloads(crate::overloads![[CommandParameter::new("target", ArgumentType::Target).optional()]]);
