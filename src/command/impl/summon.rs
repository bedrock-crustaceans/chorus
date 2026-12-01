use crate::actor::kind::{ActorRegistry, SUMMON_ENUM, SpawnContext};
use crate::command::command_definition::CommandDefinition;
use crate::command::parameter::{ArgumentType, CommandParameter};
use crate::entity::components::transform::Transform;
use crate::level::level::Level;
use crate::player::PLAYER_EYE_HEIGHT;
use crate::player::chunk_view::ChunkView;
use crate::server::ServerState;
use chorus_core::permission::PermissionLevel;
use glam::{Vec2, Vec3};

pub const SUMMON_COMMAND: CommandDefinition = CommandDefinition::new("summon", "Summons an entity", |context, args| {
    let name = args.string("entityType").unwrap_or_default();
    let kind = *context.resource::<ActorRegistry>().resolve(name).filter(|kind| kind.summonable).ok_or_else(|| format!("Unknown entity type \"{name}\"."))?;

    let sender = context.get::<Transform>().map(|transform| (transform.position - Vec3::new(0.0, PLAYER_EYE_HEIGHT, 0.0), transform.rotation));
    let position = match (args.position("spawnPos"), sender) {
        (Some(position), sender) => {
            let (feet, rotation) = sender.unwrap_or((Vec3::ZERO, Vec2::ZERO));
            position.resolve_checked(feet.as_dvec3(), rotation)?.as_vec3()
        }
        (None, Some((feet, _))) => feet,
        (None, None) => return Err("A position is required when running from the console.".to_owned()),
    };
    let dimension = context.get::<ChunkView>().map_or(0, |view| view.dimension);
    let block = position.floor().as_ivec3();
    let loaded = context.resource::<Level>().dimension(dimension).is_some_and(|loaded| loaded.get_chunk(block.x >> 4, block.z >> 4).is_some());
    if !loaded {
        return Err("Unable to summon object".to_owned());
    }

    let spawn = SpawnContext::new(&mut context.world_mut().resource_mut::<ServerState>(), position, dimension);
    kind.spawn_in_world(context.world_mut(), spawn);

    context.reply(format!("Summoned {} at {:.2}, {:.2}, {:.2}", kind.identifier, position.x, position.y, position.z));
    Ok(())
})
.permission(PermissionLevel::Operator)
.overloads(crate::overloads![[
    CommandParameter::soft_enum("entityType", SUMMON_ENUM),
    CommandParameter::new("spawnPos", ArgumentType::Position).optional()
]]);
