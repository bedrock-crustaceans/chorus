use crate::chat::{AnnouncementRequest, CHAT_BYPASS, CHAT_NOTICE, valid_line};
use crate::command::command_definition::CommandDefinition;
use crate::command::command_message::CommandMessage;
use crate::command::parameter::{ArgumentType, CommandParameter};
use crate::command::selector::{expand_message, split_message};
use crate::player::identity::PlayerIdentity;
use chorus_core::permission::PermissionLevel;
use tracing::info;

const INVALID_MESSAGE_KEY: &str = "commands.generic.invalidMessage";
const INVALID_MESSAGE_TEXT: &str = "The message is invalid";

fn invalid_message() -> CommandMessage {
    CommandMessage::translated(INVALID_MESSAGE_KEY, Vec::new(), INVALID_MESSAGE_TEXT)
}

pub static SAY_COMMAND: CommandDefinition = CommandDefinition::new("say", "Sends a message in the chat to other players", |context, args| {
    let parts = split_message(args.string("message").unwrap_or_default())?;
    let message = expand_message(context, &parts);
    if message.trim().is_empty() {
        return Err(invalid_message());
    }
    let sender = context.sender_name().to_owned();
    let text = format!("[{sender}] {message}");
    let limit = context.world().get_resource::<chorus_core::config::NetworkConfig>().map_or_else(|| chorus_core::config::NetworkLimitsConfig::default().max_chat_length, |config| config.limits.max_chat_length);
    if !valid_line(&text, limit) {
        return Err(invalid_message());
    }
    if !context.is_console() && context.node_state(CHAT_BYPASS) != Some(true)
        && let Some(mut session) = context.get_mut::<crate::network::session::Session>()
        && !session.allow_chat(&message, std::time::Instant::now()) {
        return Err(CHAT_NOTICE.into());
    }
    let xuid = context.get::<PlayerIdentity>().map(|identity| identity.xuid().to_owned()).unwrap_or_default();
    info!("{text}");
    context.world_mut().write_message(AnnouncementRequest {
        sender_name: sender,
        sender_xuid: xuid,
        text,
    });
    Ok(())
})
.permission(PermissionLevel::Operator)
.overloads(crate::overloads![[CommandParameter::new("message", ArgumentType::Message)]]);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::storage::ActorIdentifier;
    use crate::command::command_result::CommandResult;
    use crate::command::context::CommandContext;
    use crate::command::permission::CommandPermission;
    use crate::chat::{PlayerTextRequest, PlayerTranslatedRequest};
    use crate::console::{Console, ConsoleOutput};
    use crate::core::config::NetworkLimitsConfig;
    use crate::network::session::Session;
    use crate::network::session::login::LoginConfig;
    use crate::network::transport::SessionId;
    use bedrock::network::login::{LoginOptions, NetworkSettings};
    use crate::entity::components::transform::Transform;
    use crate::level::DimensionId;
    use crate::player::Player;
    use crate::player::health::Dead;
    use crate::registry::command_registry::CommandRegistry;
    use bevy_ecs::message::Messages;
    use bevy_ecs::prelude::{Entity, World};
    use glam::Vec3;
    use std::sync::Arc;

    struct Setup {
        world: World,
        steve: Entity,
        alex: Entity,
    }

    fn player(world: &mut World, name: &str, xuid: &str, level: PermissionLevel, position: Vec3) -> Entity {
        world
            .spawn((
                Player,
                PlayerIdentity::new(name.into(), xuid.into(), None),
                CommandPermission(level),
                Transform::at(position),
                DimensionId(0),
            ))
            .id()
    }

    fn setup() -> Setup {
        let mut registry = CommandRegistry::new();
        registry.register_dynamic(SAY_COMMAND.clone());
        let mut world = World::new();
        world.insert_resource(registry);
        world.init_resource::<Messages<AnnouncementRequest>>();
        world.init_resource::<Messages<PlayerTextRequest>>();
        let steve = player(&mut world, "Steve", "2535", PermissionLevel::Operator, Vec3::ZERO);
        let alex = player(&mut world, "Alex", "", PermissionLevel::Member, Vec3::new(3.0, 0.0, 0.0));
        player(&mut world, "Far", "", PermissionLevel::Member, Vec3::new(30.0, 0.0, 0.0));
        world.spawn((ActorIdentifier("minecraft:iron_golem"), Transform::at(Vec3::new(1.0, 0.0, 0.0)), DimensionId(0)));
        Setup { world, steve, alex }
    }

    fn say(setup: &mut Setup, sender: Entity, line: &str) -> (CommandResult, Vec<AnnouncementRequest>) {
        let result = CommandRegistry::dispatch(&mut CommandContext::new(&mut setup.world, sender), line);
        (result, setup.world.resource_mut::<Messages<AnnouncementRequest>>().drain().collect())
    }

    #[test]
    fn a_player_announces_under_their_name_with_selectors_expanded() {
        let mut setup = setup();
        let steve = setup.steve;
        let (result, sent) = say(&mut setup, steve, "/say hi  @a[name=Alex] and @e[type=iron_golem], also @p[rm=1] @p mail@a.com");
        assert_eq!(result, CommandResult::Succeeded);
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].sender_name, "Steve");
        assert_eq!(sent[0].sender_xuid, "2535");
        assert_eq!(sent[0].text, "[Steve] hi  Alex and Iron Golem, also Alex Steve mail@a.com");
    }

    #[test]
    fn counts_order_by_distance_and_random_picks_one_player() {
        let mut setup = setup();
        let steve = setup.steve;
        let (_, sent) = say(&mut setup, steve, "/say @a[c=2] | @a[c=-1] | @e[c=2] | @r[name=!Steve,name=!Far]");
        assert_eq!(sent[0].text, "[Steve] Steve, Alex | Far | Steve, Iron Golem | Alex");
    }

    #[test]
    fn dead_players_are_listed_by_all_players_only() {
        let mut setup = setup();
        let (steve, alex) = (setup.steve, setup.alex);
        setup.world.entity_mut(alex).insert(Dead);
        let (_, sent) = say(&mut setup, steve, "/say @a[name=Alex] / @e[name=Alex] / @p[name=Alex]");
        assert_eq!(sent[0].text, "[Steve] Alex /  / ");
    }

    #[test]
    fn the_console_speaks_as_the_server() {
        let mut setup = setup();
        let console = setup.world.spawn(Console).id();
        let (result, sent) = say(&mut setup, console, "say restarting soon @a[name=Alex]");
        assert_eq!(result, CommandResult::Succeeded);
        assert_eq!(sent[0].sender_name, "Server");
        assert_eq!(sent[0].sender_xuid, "");
        assert_eq!(sent[0].text, "[Server] restarting soon Alex");
    }

    #[test]
    fn members_may_not_say() {
        let mut setup = setup();
        let alex = setup.alex;
        let (result, sent) = say(&mut setup, alex, "/say hi");
        assert_eq!(result, CommandResult::Denied);
        assert!(sent.is_empty());
    }

    #[test]
    fn empty_and_oversized_messages_are_invalid() {
        let mut setup = setup();
        let steve = setup.steve;
        let (result, sent) = say(&mut setup, steve, "/say @a[name=Nobody]");
        assert_eq!(result, CommandResult::Failed(invalid_message()));
        assert!(sent.is_empty());
        let (result, sent) = say(&mut setup, steve, &format!("/say {}", "a".repeat(505)));
        assert_eq!(result, CommandResult::Failed(invalid_message()));
        assert!(sent.is_empty());
        let (result, _) = say(&mut setup, steve, &format!("/say {}", "a".repeat(504)));
        assert_eq!(result, CommandResult::Succeeded);
        let (result, _) = say(&mut setup, steve, "/say @a[scores={x=1}]");
        assert!(matches!(result, CommandResult::Failed(_)));
    }

    fn session() -> Session {
        Session::new(
            Entity::PLACEHOLDER,
            SessionId {
                transport: "test",
                key: Arc::from("steve"),
                encryption: false,
            },
            LoginConfig {
                options: LoginOptions::default(),
                settings: NetworkSettings::default(),
                encryption: false,
            },
            &NetworkLimitsConfig::default(),
        )
    }

    #[test]
    fn repeat_protection_respects_the_bypass_node() {
        let mut setup = setup();
        let steve = setup.steve;
        setup.world.entity_mut(steve).insert(session());
        let line = format!("/say {}", "界".repeat(504));
        assert_eq!(say(&mut setup, steve, &line).1.len(), 1);
        assert!(say(&mut setup, steve, &line).1.is_empty());
        let mut permissions = chorus_core::permission_nodes::Permissions::default();
        permissions.grant("Steve", CHAT_BYPASS).unwrap();
        setup.world.insert_resource(permissions);
        assert_eq!(say(&mut setup, steve, &line).1.len(), 1);
        assert!(say(&mut setup, steve, "/say a\nb").1.is_empty());
    }

    #[test]
    fn an_invalid_message_reaches_the_player_by_key_and_the_console_as_text() {
        let mut setup = setup();
        setup.world.init_resource::<Messages<PlayerTranslatedRequest>>();
        setup.world.init_resource::<ConsoleOutput>();
        let session = session();
        let steve = setup.steve;
        setup.world.entity_mut(steve).insert(session);
        let (result, _) = say(&mut setup, steve, "/say @a[name=Nobody]");
        assert_eq!(result, CommandResult::Failed(invalid_message()));
        let sent: Vec<_> = setup.world.resource_mut::<Messages<PlayerTranslatedRequest>>().drain().collect();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].entity, steve);
        assert_eq!(sent[0].key, INVALID_MESSAGE_KEY);
        assert!(sent[0].parameters.is_empty());
        assert!(setup.world.resource::<Messages<PlayerTextRequest>>().is_empty());

        let console = setup.world.spawn(Console).id();
        say(&mut setup, console, "say @a[name=Nobody]");
        let lines: Vec<String> = setup.world.resource::<ConsoleOutput>().drain().collect();
        assert_eq!(lines, vec![format!("§c{INVALID_MESSAGE_TEXT}")]);
    }
}
