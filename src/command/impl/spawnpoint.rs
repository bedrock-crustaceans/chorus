use crate::command::command_definition::CommandDefinition;
use crate::command::r#impl::kill::resolve_player;
use crate::command::parameter::{ArgumentType, CommandParameter};
use crate::entity::components::transform::Transform;
use crate::level::DimensionId;
use crate::network::session::Session;
use crate::player::spawn::SpawnPoint;
use crate::player::identity::PlayerIdentity;
use crate::player::{PLAYER_EYE_HEIGHT, Player};
use crate::world::announce::player_spawn_changed;
use chorus_core::permission::PermissionLevel;
use glam::Vec3;

pub const SPAWNPOINT_COMMAND: CommandDefinition = CommandDefinition::new("spawnpoint", "Sets the spawn point of a player", |context, args| {
    let sender_is_player = context.get::<Player>().is_some();
    let target = match args.string("target") {
        Some(name) => resolve_player(context, name)?,
        None if sender_is_player => context.sender(),
        None => return Err("A player is required when running from the console.".to_owned()),
    };

    let origin = if sender_is_player { context.sender() } else { target };
    let (feet, rotation) = {
        let Some(transform) = context.world().get::<Transform>(origin) else {
            return Err("must be sent by player!".to_owned());
        };
        (transform.position - Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0), transform.rotation)
    };
    let dimension = context.world().get::<DimensionId>(target).map_or(0, |dimension| dimension.0);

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
    if let Some(mut session) = world.get_mut::<Session>(target) {
        session.send(player_spawn_changed(position, dimension));
    }

    context.reply_translated(
        "commands.spawnpoint.success.single",
        vec![name.clone(), position.x.to_string(), position.y.to_string(), position.z.to_string()],
        format!("Set {name}'s spawn point to ({}, {}, {})", position.x, position.y, position.z),
    );
    Ok(())
})
.permission(PermissionLevel::Operator)
.overloads(crate::overloads![[
    CommandParameter::new("target", ArgumentType::Target).optional(),
    CommandParameter::new("spawnPos", ArgumentType::Position).optional(),
]]);
