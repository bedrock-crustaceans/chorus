use crate::command::permission::CommandPermission;
use crate::command::report::Report;
use crate::command::style::CommandStyle;
use crate::console::{self, Console};
use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::player::identity::PlayerIdentity;
use crate::registry::command_registry::CommandRegistry;
use bedrock::protocol::ProtoVersionPackets;
use bedrock::protocol::v924::enums::TextPacketType;
use bevy_ecs::component::Mutable;
use bevy_ecs::prelude::{Component, Entity, Mut, Resource, World};
use bevy_ecs::query::{ReleaseStateQueryData, SingleEntityQueryData};
use chorus_core::permission::PermissionLevel;
use chorus_core::permission_nodes::Permissions;

type TextPacket = <BedrockProtocol as ProtoVersionPackets>::TextPacket;

pub struct CommandContext<'w> {
    world: &'w mut World,
    sender: Entity,
    style: CommandStyle,
}

impl<'w> CommandContext<'w> {
    pub fn new(world: &'w mut World, sender: Entity) -> Self {
        Self {
            world,
            sender,
            style: CommandStyle::default(),
        }
    }

    pub fn set_style(&mut self, style: CommandStyle) {
        self.style = style;
    }

    pub fn style(&self) -> CommandStyle {
        self.style
    }

    pub fn report(&self) -> Report {
        Report::new(self.style)
    }

    pub fn reply_report(&mut self, report: Report) {
        for line in report.into_lines() {
            self.reply(line);
        }
    }

    pub fn world(&self) -> &World {
        self.world
    }

    pub fn world_mut(&mut self) -> &mut World {
        self.world
    }

    pub fn resource<R: Resource>(&self) -> &R {
        self.world.resource::<R>()
    }

    pub fn registry(&self) -> &CommandRegistry {
        self.resource::<CommandRegistry>()
    }

    pub fn sender(&self) -> Entity {
        self.sender
    }

    pub fn sender_name(&self) -> &str {
        if self.is_console() {
            return "Server";
        }
        self.get::<PlayerIdentity>().map_or("", |identity| identity.name())
    }

    pub fn get<C: Component>(&self) -> Option<&C> {
        self.world.get::<C>(self.sender)
    }

    pub fn get_mut<C: Component<Mutability = Mutable>>(&mut self) -> Option<Mut<'_, C>> {
        self.world.get_mut::<C>(self.sender)
    }

    pub fn components_mut<Q: ReleaseStateQueryData + SingleEntityQueryData>(&mut self) -> Option<Q::Item<'_, 'static>> {
        self.world.get_entity_mut(self.sender).ok()?.into_components_mut::<Q>().ok()
    }

    pub fn is_console(&self) -> bool {
        self.get::<Console>().is_some()
    }

    pub fn permission_level(&self) -> PermissionLevel {
        if self.is_console() {
            return PermissionLevel::Owner;
        }
        self.get::<CommandPermission>().map_or(PermissionLevel::Member, |permission| permission.0)
    }

    pub fn node_state(&self, node: &str) -> Option<bool> {
        let identity = self.get::<PlayerIdentity>()?;
        self.world.get_resource::<Permissions>()?.resolve(identity.name(), identity.xuid(), node)
    }

    pub fn can_use(&self, node: &str, required: PermissionLevel) -> bool {
        let level = self.permission_level();
        if level >= PermissionLevel::Owner {
            return true;
        }
        self.node_state(node).unwrap_or(level >= required)
    }

    pub fn reply_translated(&mut self, key: &str, parameters: Vec<String>, console_text: impl Into<String>) {
        let Some(mut session) = self.get_mut::<Session>() else {
            if self.is_console() {
                console::reply(&console_text.into());
            }
            return;
        };

        session.send(BedrockProtocol::TextPacket(
            TextPacket {
                localize: true,
                message_type: TextPacketType::Translate {
                    message: key.to_owned(),
                    parameter_list: parameters,
                },
                sender_xuid: String::new(),
                platform_id: String::new(),
                filtered_message: None,
            }
            .into(),
        ));
    }

    pub fn reply(&mut self, message: impl Into<String>) {
        let message = message.into();
        let Some(mut session) = self.get_mut::<Session>() else {
            if self.is_console() {
                console::reply(&message);
                if let Some(output) = self.world.get_resource::<console::ConsoleOutput>() {
                    output.push(message);
                }
            }
            return;
        };

        session.send(BedrockProtocol::TextPacket(
            TextPacket {
                localize: false,
                message_type: TextPacketType::SystemMessage(message),
                sender_xuid: String::new(),
                platform_id: String::new(),
                filtered_message: None,
            }
            .into(),
        ));
    }
}
