use crate::command::command_definition::CommandDefinition;
use crate::command::args::ParsedArgs;
use crate::command::command_message::CommandMessage;
use crate::command::context::CommandContext;
use crate::command::targets;
use bevy_ecs::entity::Entity;
use crate::command::parameter::{ArgumentType, CommandParameter};
use crate::actor::query::ActorView;
use crate::level::DimensionId;
use crate::player::spawn::SpawnPoint;
use crate::player::identity::PlayerIdentity;
use crate::player::Player;
use crate::player::spawn::SpawnPointChanged;
use chorus_core::permission::PermissionLevel;

pub const SPAWNPOINT_COMMAND: CommandDefinition = CommandDefinition::new("spawnpoint", "Sets the spawn point of a player", |context, args| {
    let sender_is_player = context.get::<Player>().is_some();
    let selected = match args.string("target") {
        Some(target) => targets::players(context, target)?,
        None if sender_is_player => vec![context.sender()],
        None => return Err("A player is required when running from the console.".into()),
    };
    for target in selected {
        set_spawn_point(context, args, sender_is_player, target)?;
    }
    Ok(())
})
.permission(PermissionLevel::Operator)
.overloads(crate::overloads![[
    CommandParameter::new("target", ArgumentType::Target).optional(),
    CommandParameter::new("spawnPos", ArgumentType::Position).optional(),
]]);

fn set_spawn_point(context: &mut CommandContext, args: &ParsedArgs, sender_is_player: bool, target: Entity) -> Result<(), CommandMessage> {

    let origin = if sender_is_player { context.sender() } else { target };
    let (feet, rotation) = {
        let Some(actor) = context.world().get_entity(origin).ok().and_then(|entity| entity.get_components::<ActorView>().ok()) else {
            return Err("must be sent by player!".into());
        };
        (actor.feet(), actor.transform.rotation)
    };
    let dimension = context.world().get::<DimensionId>(target).copied().unwrap_or_default();

    let position = match args.position("spawnPos") {
        Some(position) => position.resolve_block_checked(feet.as_dvec3(), rotation)?,
        None => feet.as_dvec3().floor().as_ivec3(),
    };

    let name = context.world().get::<PlayerIdentity>(target).map(|identity| identity.name().to_owned()).unwrap_or_default();
    let world = context.world_mut();
    world.entity_mut(target).insert(SpawnPoint {
        dimension,
        position,
        forced: true,
    });
    world.write_message(SpawnPointChanged {
        entity: target,
        position,
        dimension,
    });

    context.reply_translated(
        "commands.spawnpoint.success.single",
        vec![name.clone(), position.x.to_string(), position.y.to_string(), position.z.to_string()],
        format!("Set {name}'s spawn point to ({}, {}, {})", position.x, position.y, position.z),
    );
    Ok(())
}
