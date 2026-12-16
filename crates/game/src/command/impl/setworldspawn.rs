use crate::actor::query::ActorView;
use crate::command::command_definition::CommandDefinition;
use crate::command::parameter::{ArgumentType, CommandParameter};
use crate::level::DimensionId;
use crate::level::levels;
use crate::world::announce::{broadcast, world_spawn_changed};
use chorus_core::permission::PermissionLevel;
use glam::{Vec2, Vec3};

const OVERWORLD: DimensionId = DimensionId(0);

pub const SETWORLDSPAWN_COMMAND: CommandDefinition = CommandDefinition::new("setworldspawn", "Sets the world spawn", |context, args| {
    let sender = context.components::<ActorView>().map(|actor| (actor.feet(), actor.transform.rotation));
    let (feet, rotation) = sender.unwrap_or((Vec3::ZERO, Vec2::ZERO));

    let spawn = match args.position("spawnPoint") {
        Some(position) => position.resolve_block_checked(feet.as_dvec3(), rotation)?,
        None if sender.is_some() => feet.as_dvec3().floor().as_ivec3(),
        None => return Err("A position is required when running from the console.".into()),
    };

    if context.get::<DimensionId>().is_some_and(|dimension| *dimension != OVERWORLD) {
        return Err("The world spawn can not be set in this dimension.".into());
    }
    levels::default_level_mut(context.world_mut()).spawn = spawn;
    let announcement = world_spawn_changed(levels::dimension(context.world(), OVERWORLD).expect("overworld dimension not initialised"), spawn, OVERWORLD);
    broadcast(context.world_mut(), announcement);
    context.reply_translated(
        "commands.setworldspawn.success",
        vec![spawn.x.to_string(), spawn.y.to_string(), spawn.z.to_string()],
        format!("Set the world spawn point to ({}, {}, {})", spawn.x, spawn.y, spawn.z),
    );
    Ok(())
})
.permission(PermissionLevel::Operator)
.overloads(crate::overloads![[CommandParameter::new("spawnPoint", ArgumentType::Position).optional()]]);
