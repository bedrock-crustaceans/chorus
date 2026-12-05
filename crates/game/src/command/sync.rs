use crate::command::command_definition::{CommandDefinition, CommandFlags};
use crate::command::parameter::{ArgumentType, COMMAND_NAME_ENUM, ChainedSubcommand, CommandEnum, CommandOverload, CommandParameter, EnumConstraints, ParameterKind, ParameterOptions};
use crate::network::session::Session;
use crate::network::session::state::SessionState;
use crate::protocol::BedrockProtocol;
use crate::protocol::ProtoVersionPackets;
use crate::registry::command_registry::{CommandRegistry, SoftEnumChange, SoftEnumChanged};
use bedrock::protocol::v662::enums::SoftEnumUpdateType;
use bedrock::protocol::v898::packets::AvailableCommandsPacket;
use bedrock::protocol::v898::packets::ChainedSubCommandDataEntry;
use bedrock::protocol::v898::packets::CommandsEntry;
use bedrock::protocol::v898::packets::ConstraintsEntry;
use bedrock::protocol::v898::packets::EnumDataEntry;
use bedrock::protocol::v898::packets::OverloadsEntry;
use bedrock::protocol::v898::packets::ParameterDataEntry;
use bedrock::protocol::v898::packets::SoftEnumsEntry;
use bedrock::protocol::v898::packets::SubCommandValues;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Query, ResMut};
use indexmap::{IndexMap, IndexSet};
use std::collections::HashMap;

type UpdateSoftEnumPacket = <BedrockProtocol as ProtoVersionPackets>::UpdateSoftEnumPacket;

const ARG_FLAG_VALID: u32 = 0x100000;
const ARG_FLAG_ENUM: u32 = 0x200000;
const ARG_FLAG_POSTFIX: u32 = 0x1000000;
const ARG_FLAG_SOFT_ENUM: u32 = 0x4000000;

const fn argument_symbol(argument: ArgumentType) -> u32 {
    match argument {
        ArgumentType::Int => 1,
        ArgumentType::Float => 3,
        ArgumentType::Value => 4,
        ArgumentType::WildcardInt => 5,
        ArgumentType::Operator => 6,
        ArgumentType::CompareOperator => 7,
        ArgumentType::Target => 8,
        ArgumentType::WildcardTarget => 10,
        ArgumentType::FilePath => 17,
        ArgumentType::IntegerRange => 23,
        ArgumentType::EquipmentSlot => 47,
        ArgumentType::String => 56,
        ArgumentType::BlockPosition => 64,
        ArgumentType::Position => 65,
        ArgumentType::Message => 67,
        ArgumentType::RawText => 70,
        ArgumentType::Json => 74,
        ArgumentType::BlockStates => 84,
        ArgumentType::Command => 87,
    }
}

fn option_bits(options: ParameterOptions) -> i8 {
    [
        (ParameterOptions::COLLAPSE_ENUM, 1),
        (ParameterOptions::HAS_SEMANTIC_CONSTRAINT, 2),
        (ParameterOptions::AS_CHAINED_COMMAND, 4),
    ]
    .into_iter()
    .filter(|(option, _)| options.contains(*option))
    .fold(0, |bits, (_, bit)| bits | bit)
}

fn command_flag_bits(flags: CommandFlags) -> u16 {
    [
        (CommandFlags::TEST_USAGE, 0x1),
        (CommandFlags::HIDDEN_FROM_COMMAND_BLOCKS, 0x2),
        (CommandFlags::HIDDEN_FROM_PLAYERS, 0x4),
        (CommandFlags::HIDDEN_FROM_AUTOMATION, 0x8),
        (CommandFlags::LOCAL_SYNC, 0x10),
        (CommandFlags::EXECUTE_DISALLOWED, 0x20),
        (CommandFlags::MESSAGE_TYPE, 0x40),
        (CommandFlags::NOT_CHEAT, 0x80),
        (CommandFlags::ASYNC, 0x100),
    ]
    .into_iter()
    .filter(|(flag, _)| flags.contains(*flag))
    .fold(0, |bits, (_, bit)| bits | bit)
}

fn constraint_ids(constraints: EnumConstraints) -> Vec<i8> {
    [EnumConstraints::CHEATS_ENABLED, EnumConstraints::OPERATOR_PERMISSIONS, EnumConstraints::HOST_PERMISSIONS]
        .into_iter()
        .enumerate()
        .filter(|(_, constraint)| constraints.contains(*constraint))
        .map(|(id, _)| id as i8)
        .collect()
}

fn overload_entry(overload: &CommandOverload, mut symbol: impl FnMut(&CommandParameter) -> u32) -> OverloadsEntry {
    OverloadsEntry {
        is_chaining: overload.chaining,
        parameter_data: overload
            .parameters
            .iter()
            .map(|parameter| ParameterDataEntry {
                name: parameter.name.to_string(),
                parse_symbol: symbol(parameter),
                is_optional: parameter.optional,
                options: option_bits(parameter.options),
            })
            .collect(),
    }
}

pub fn available_commands(registry: &CommandRegistry) -> AvailableCommandsPacket {
    let mut packet = PacketBuilder::new(registry.soft_enums(), registry.commands().map(|command| command.name.to_string()).collect());
    let commands = registry.commands().map(|command| packet.command(command)).collect();
    packet.finish(commands)
}

pub fn broadcast_command_updates(mut registry: ResMut<CommandRegistry>, mut sessions: Query<&mut Session>) {
    if !registry.take_commands_changed() {
        return;
    }
    for mut session in sessions.iter_mut().filter(|session| session.get_state() == SessionState::Play) {
        session.send(BedrockProtocol::AvailableCommandsPacket(available_commands(&registry).into()));
    }
}

pub fn send_soft_enum_updates(mut reader: MessageReader<SoftEnumChanged>, mut sessions: Query<&mut Session>) {
    for message in reader.read() {
        let update_type = match message.change {
            SoftEnumChange::Replace => SoftEnumUpdateType::Replace,
            SoftEnumChange::Add => SoftEnumUpdateType::Add,
            SoftEnumChange::Remove => SoftEnumUpdateType::Remove,
        };
        for mut session in sessions.iter_mut().filter(|session| session.get_state() == SessionState::Play) {
            session.send(BedrockProtocol::UpdateSoftEnumPacket(
                UpdateSoftEnumPacket {
                    enum_name: message.name.clone(),
                    values: message.values.clone(),
                    update_type: update_type.clone(),
                }
                .into(),
            ));
        }
    }
}

struct PacketBuilder {
    enum_values: Vec<String>,
    value_index: HashMap<String, u32>,
    enum_data: Vec<EnumDataEntry>,
    enum_index: HashMap<String, u32>,
    postfixes: Vec<String>,
    soft_enums: Vec<SoftEnumsEntry>,
    constraints: Vec<ConstraintsEntry>,
    sub_command_values: Vec<String>,
    chained: Vec<ChainedSubCommandDataEntry>,
    command_names: Vec<String>,
}

impl PacketBuilder {
    fn new(soft_enums: &IndexMap<String, IndexSet<String>>, mut command_names: Vec<String>) -> Self {
        command_names.sort_unstable();
        Self {
            command_names,
            enum_values: Vec::new(),
            value_index: HashMap::new(),
            enum_data: Vec::new(),
            enum_index: HashMap::new(),
            postfixes: Vec::new(),
            constraints: Vec::new(),
            sub_command_values: Vec::new(),
            chained: Vec::new(),
            soft_enums: soft_enums
                .iter()
                .map(|(name, values)| SoftEnumsEntry {
                    enum_name: name.clone(),
                    enum_options: values.iter().cloned().collect(),
                })
                .collect(),
        }
    }

    fn enumeration<'a>(&mut self, name: &str, values: impl IntoIterator<Item = &'a str>) -> u32 {
        if let Some(&index) = self.enum_index.get(name) {
            return index;
        }
        let values = values
            .into_iter()
            .map(|value| {
                *self.value_index.entry(value.to_owned()).or_insert_with(|| {
                    self.enum_values.push(value.to_owned());
                    (self.enum_values.len() - 1) as u32
                })
            })
            .collect();
        self.enum_data.push(EnumDataEntry { name: name.to_owned(), values });
        let index = (self.enum_data.len() - 1) as u32;
        self.enum_index.insert(name.to_owned(), index);
        index
    }

    fn command_enum(&mut self, values: &CommandEnum) -> u32 {
        let known = self.enum_index.contains_key(values.name.as_ref());
        let index = self.enumeration(&values.name, values.values.iter().map(|value| value.as_ref()));
        if !known {
            for value in values.values.iter() {
                let constraints = values.constraints_of(value);
                if !constraints.is_empty() {
                    self.constraints.push(ConstraintsEntry {
                        enum_value_symbol: self.value_index[value.as_ref()],
                        enum_symbol: index,
                        constraint_indices: constraint_ids(constraints),
                    });
                }
            }
        }
        index
    }

    fn sub_command_value(&mut self, value: &str) -> u32 {
        match self.sub_command_values.iter().position(|existing| existing == value) {
            Some(index) => index as u32,
            None => {
                self.sub_command_values.push(value.to_owned());
                (self.sub_command_values.len() - 1) as u32
            }
        }
    }

    fn chained_subcommand(&mut self, chained: &ChainedSubcommand) -> i32 {
        if let Some(index) = self.chained.iter().position(|entry| entry.sub_command_name == chained.name.as_ref()) {
            return index as i32;
        }
        let sub_command_values = chained
            .values
            .iter()
            .map(|(first, second)| SubCommandValues {
                index: self.sub_command_value(first),
                value: self.sub_command_value(second),
            })
            .collect();
        self.chained.push(ChainedSubCommandDataEntry {
            sub_command_name: chained.name.to_string(),
            sub_command_values,
        });
        (self.chained.len() - 1) as i32
    }

    fn symbol(&mut self, parameter: &CommandParameter) -> u32 {
        match &parameter.kind {
            ParameterKind::Argument(kind) => ARG_FLAG_VALID | argument_symbol(*kind),
            ParameterKind::Enum(values) => ARG_FLAG_VALID | ARG_FLAG_ENUM | self.command_enum(values),
            ParameterKind::Literal(word) => ARG_FLAG_VALID | ARG_FLAG_ENUM | self.enumeration(word, [word.as_ref()]),
            ParameterKind::CommandName => {
                let names = std::mem::take(&mut self.command_names);
                let index = self.enumeration(COMMAND_NAME_ENUM, names.iter().map(String::as_str));
                self.command_names = names;
                ARG_FLAG_VALID | ARG_FLAG_ENUM | index
            }
            ParameterKind::SoftEnum(name, _) => {
                let index = match self.soft_enums.iter().position(|entry| entry.enum_name == name.as_ref()) {
                    Some(index) => index,
                    None => {
                        self.soft_enums.push(SoftEnumsEntry {
                            enum_name: name.to_string(),
                            enum_options: Vec::new(),
                        });
                        self.soft_enums.len() - 1
                    }
                };
                ARG_FLAG_VALID | ARG_FLAG_SOFT_ENUM | index as u32
            }
            ParameterKind::Postfix(postfix) => {
                let index = match self.postfixes.iter().position(|existing| existing == postfix.as_ref()) {
                    Some(index) => index,
                    None => {
                        self.postfixes.push(postfix.to_string());
                        self.postfixes.len() - 1
                    }
                };
                ARG_FLAG_POSTFIX | index as u32
            }
        }
    }

    fn command(&mut self, command: &CommandDefinition) -> CommandsEntry {
        let alias_enum = if command.aliases.is_empty() {
            -1
        } else {
            let names: Vec<&str> = std::iter::once(command.name.as_ref()).chain(command.aliases.iter().map(|alias| alias.as_ref())).collect();
            self.enumeration(&format!("{}Aliases", command.name), names) as i32
        };
        let mut overloads: Vec<OverloadsEntry> = command.overloads.iter().map(|overload| overload_entry(overload, |parameter| self.symbol(parameter))).collect();
        if overloads.is_empty() {
            overloads.push(OverloadsEntry {
                is_chaining: false,
                parameter_data: vec![],
            });
        }
        CommandsEntry {
            name: command.name.to_string(),
            description: command.description.to_string(),
            flags: command_flag_bits(command.flags),
            permission_level: crate::protocol::permission::command_permission_level_string(command.permission),
            alias_enum,
            chained_sub_command_indices: command.chained_subcommands.iter().map(|chained| self.chained_subcommand(chained)).collect(),
            overloads,
        }
    }

    fn finish(self, commands: Vec<CommandsEntry>) -> AvailableCommandsPacket {
        AvailableCommandsPacket {
            enum_values: self.enum_values,
            sub_command_values: self.sub_command_values,
            post_fixes: self.postfixes,
            enum_data: self.enum_data,
            chained_sub_command_data: self.chained,
            commands,
            soft_enums: self.soft_enums,
            constraints: self.constraints,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::available_commands;
    use crate::command::r#impl::DEFINITIONS;
    use crate::protocol::codec::ProtoCodec;
    use crate::registry::command_registry::CommandRegistry;
    use bedrock::protocol::v898::packets::AvailableCommandsPacket;

    use super::{ARG_FLAG_ENUM, ARG_FLAG_POSTFIX, ARG_FLAG_SOFT_ENUM};

    #[test]
    fn chained_subcommands_and_constraints_are_encoded() {
        use crate::command::command_definition::CommandDefinition;
        use crate::command::parameter::{ArgumentType, ChainedSubcommand, CommandEnum, CommandParameter, EnumConstraints};
        use crate::{chained, constraints, overloads, values};

        const MODES: CommandEnum =
            CommandEnum::new("TestMode", values!["normal", "secret"]).constrained(constraints![("secret", EnumConstraints::OPERATOR_PERMISSIONS.with(EnumConstraints::CHEATS_ENABLED))]);
        const CHAINED: &[ChainedSubcommand] = &[ChainedSubcommand::new("TestChainedOption_0", chained![("as", "origin"), ("at", "origin")])];
        static TEST: CommandDefinition = CommandDefinition::new("test", "test", |_, _| Ok(()))
            .overloads(overloads![[CommandParameter::enumeration("mode", MODES)], [CommandParameter::new("origin", ArgumentType::Target)]])
            .chained_subcommands(CHAINED);

        let mut registry = CommandRegistry::new();
        registry.register(&TEST);
        let mut bytes = Vec::new();
        available_commands(&registry).serialize(&mut bytes).expect("serialize");
        let decoded = AvailableCommandsPacket::deserialize(&mut bytes.as_slice()).expect("deserialize");

        assert_eq!(decoded.sub_command_values, ["as", "origin", "at"]);
        assert_eq!(decoded.chained_sub_command_data.len(), 1);
        let chained = &decoded.chained_sub_command_data[0];
        assert_eq!(chained.sub_command_name, "TestChainedOption_0");
        let pairs: Vec<(u32, u32)> = chained.sub_command_values.iter().map(|value| (value.index, value.value)).collect();
        assert_eq!(pairs, [(0, 1), (2, 1)]);
        assert_eq!(decoded.commands[0].chained_sub_command_indices, [0]);

        assert_eq!(decoded.constraints.len(), 1);
        let constraint = &decoded.constraints[0];
        assert_eq!(decoded.enum_values[constraint.enum_value_symbol as usize], "secret");
        assert_eq!(decoded.enum_data[constraint.enum_symbol as usize].name, "TestMode");
        assert_eq!(constraint.constraint_indices, [0, 1]);
    }

    #[test]
    fn available_commands_round_trip() {
        let mut registry = CommandRegistry::new();
        registry.register_all(DEFINITIONS.iter().copied());
        let packet = available_commands(&registry);

        let mut bytes = Vec::new();
        packet.serialize(&mut bytes).expect("serialize");
        let decoded = AvailableCommandsPacket::deserialize(&mut bytes.as_slice()).expect("deserialize");

        assert_eq!(decoded.commands.len(), registry.commands().count());
        for command in &decoded.commands {
            assert!(!command.overloads.is_empty(), "{} has no overloads", command.name);
            if command.alias_enum >= 0 {
                let aliases = &decoded.enum_data[command.alias_enum as usize];
                assert!(aliases.values.iter().all(|&index| (index as usize) < decoded.enum_values.len()));
                assert_eq!(decoded.enum_values[aliases.values[0] as usize], command.name);
            }
            for parameter in command.overloads.iter().flat_map(|overload| &overload.parameter_data) {
                let index = (parameter.parse_symbol & 0xFFFF) as usize;
                if parameter.parse_symbol & ARG_FLAG_SOFT_ENUM != 0 {
                    assert!(index < decoded.soft_enums.len(), "{}: soft enum {index}", command.name);
                } else if parameter.parse_symbol & ARG_FLAG_ENUM != 0 {
                    let data = &decoded.enum_data[index];
                    assert!(data.values.iter().all(|&value| (value as usize) < decoded.enum_values.len()), "{}: enum {}", command.name, data.name);
                } else if parameter.parse_symbol & ARG_FLAG_POSTFIX != 0 {
                    assert!(index < decoded.post_fixes.len(), "{}: postfix {index}", command.name);
                }
            }
        }
    }

    #[test]
    fn flags_options_and_constraints_keep_their_wire_values() {
        use super::{command_flag_bits, constraint_ids, option_bits};
        use crate::command::command_definition::CommandFlags;
        use crate::command::parameter::{EnumConstraints, ParameterOptions};

        assert_eq!(command_flag_bits(CommandFlags::NONE), 0);
        assert_eq!(command_flag_bits(CommandFlags::NOT_CHEAT), 0x80);
        assert_eq!(command_flag_bits(CommandFlags::HIGHLIGHTED), 0x81);
        assert_eq!(command_flag_bits(CommandFlags::ASYNC.with(CommandFlags::HIDDEN_FROM_PLAYERS)), 0x104);

        assert_eq!(option_bits(ParameterOptions::NONE), 0);
        assert_eq!(option_bits(ParameterOptions::COLLAPSE_ENUM), 1);
        assert_eq!(option_bits(ParameterOptions::COLLAPSE_ENUM.with(ParameterOptions::AS_CHAINED_COMMAND)), 5);

        assert_eq!(constraint_ids(EnumConstraints::NONE), Vec::<i8>::new());
        assert_eq!(constraint_ids(EnumConstraints::OPERATOR_PERMISSIONS.with(EnumConstraints::CHEATS_ENABLED)), [0, 1]);
        assert_eq!(constraint_ids(EnumConstraints::HOST_PERMISSIONS), [2]);
    }

    #[test]
    fn argument_symbols_match_the_known_ids() {
        use super::argument_symbol;
        use crate::command::parameter::ArgumentType;

        assert_eq!(argument_symbol(ArgumentType::Int), 1);
        assert_eq!(argument_symbol(ArgumentType::Target), 8);
        assert_eq!(argument_symbol(ArgumentType::Position), 65);
        assert_eq!(argument_symbol(ArgumentType::Command), 87);
    }
}
