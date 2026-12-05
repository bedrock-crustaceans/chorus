use bedrock::protocol::v662::packets::AvailableActorIdentifiersPacket;
use chorus_network::protocol::BedrockProtocol;
use nbtx::{Compound, Value, ValueList};
use std::collections::HashMap;

pub const FIRST_CLIENT_ACTOR_ID: i32 = 1000;

const LIST: &str = "idlist";
const IDENTIFIER: &str = "id";
const RUNTIME_IDENTIFIER: &str = "bid";
const NUMERIC_ID: &str = "rid";
const SPAWN_EGG: &str = "hasspawnegg";
const SUMMONABLE: &str = "summonable";
const EXPERIMENTAL: &str = "experimental";

#[derive(Clone, Debug, PartialEq)]
pub struct ClientActor {
    pub identifier: String,
    pub runtime_identifier: String,
    pub numeric_id: Option<i32>,
    pub spawn_egg: bool,
    pub summonable: bool,
    pub experimental: bool,
}

impl ClientActor {
    pub fn new(identifier: impl Into<String>) -> Self {
        Self {
            identifier: identifier.into(),
            runtime_identifier: String::new(),
            numeric_id: None,
            spawn_egg: false,
            summonable: true,
            experimental: false,
        }
    }

    pub fn runtime_identifier(mut self, identifier: impl Into<String>) -> Self {
        self.runtime_identifier = identifier.into();
        self
    }

    pub fn numeric_id(mut self, id: i32) -> Self {
        self.numeric_id = Some(id);
        self
    }

    pub fn spawn_egg(mut self, spawn_egg: bool) -> Self {
        self.spawn_egg = spawn_egg;
        self
    }

    pub fn summonable(mut self, summonable: bool) -> Self {
        self.summonable = summonable;
        self
    }

    pub fn experimental(mut self, experimental: bool) -> Self {
        self.experimental = experimental;
        self
    }

    fn from_entry(entry: &Compound) -> Option<Self> {
        let string = |key: &str| match entry.get(key.as_bytes()) {
            Some(Value::String(value)) => Some(value.to_string()),
            _ => None,
        };
        let flag = |key: &str| matches!(entry.get(key.as_bytes()), Some(Value::Byte(value)) if *value != 0);
        Some(Self {
            identifier: string(IDENTIFIER)?,
            runtime_identifier: string(RUNTIME_IDENTIFIER).unwrap_or_default(),
            numeric_id: match entry.get(NUMERIC_ID.as_bytes()) {
                Some(Value::Int(id)) => Some(*id),
                _ => None,
            },
            spawn_egg: flag(SPAWN_EGG),
            summonable: flag(SUMMONABLE),
            experimental: flag(EXPERIMENTAL),
        })
    }

    fn to_entry(&self, numeric_id: i32) -> Compound {
        let byte = |value: bool| Value::Byte(i8::from(value));
        Compound::from([
            (IDENTIFIER.into(), Value::String(self.identifier.as_str().into())),
            (RUNTIME_IDENTIFIER.into(), Value::String(self.runtime_identifier.as_str().into())),
            (NUMERIC_ID.into(), Value::Int(numeric_id)),
            (SPAWN_EGG.into(), byte(self.spawn_egg)),
            (SUMMONABLE.into(), byte(self.summonable)),
            (EXPERIMENTAL.into(), byte(self.experimental)),
        ])
    }
}

pub fn decode_client_actors(bytes: &[u8]) -> Vec<ClientActor> {
    let mut reader = bytes;
    let value: Value = nbtx::from_be_bytes(&mut reader).expect("the actor identifiers are big-endian NBT");
    let Value::Compound(root) = value else { panic!("the actor identifiers root is a compound") };
    let Some(Value::List(ValueList::Compound(entries))) = root.get(LIST.as_bytes()) else {
        panic!("the actor identifiers have an {LIST} list")
    };
    entries.iter().map(|entry| ClientActor::from_entry(entry).expect("an actor identifier entry has an id")).collect()
}

pub fn client_actor_entries<'a>(actors: impl IntoIterator<Item = &'a ClientActor>) -> Vec<Compound> {
    let mut next = FIRST_CLIENT_ACTOR_ID;
    actors
        .into_iter()
        .map(|actor| {
            let id = actor.numeric_id.unwrap_or_else(|| {
                next += 1;
                next - 1
            });
            actor.to_entry(id)
        })
        .collect()
}

pub fn client_actors_packet<'a>(actors: impl IntoIterator<Item = &'a ClientActor>) -> BedrockProtocol {
    let actor_info_list = HashMap::from([(LIST.to_string(), Value::List(ValueList::Compound(client_actor_entries(actors))))]);
    BedrockProtocol::AvailableActorIdentifiersPacket(AvailableActorIdentifiersPacket { actor_info_list }.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_without_a_numeric_id_count_up_from_the_first_client_id() {
        let actors = [
            ClientActor::new("game:guide").runtime_identifier("game:npc"),
            ClientActor::new("game:known").numeric_id(12),
            ClientActor::new("game:balloon").summonable(false),
        ];
        let entries = client_actor_entries(&actors);
        let rid = |index: usize| entries[index].get(NUMERIC_ID.as_bytes()).cloned();
        assert_eq!(rid(0), Some(Value::Int(FIRST_CLIENT_ACTOR_ID)));
        assert_eq!(rid(1), Some(Value::Int(12)));
        assert_eq!(rid(2), Some(Value::Int(FIRST_CLIENT_ACTOR_ID + 1)));
        assert_eq!(entries[0].get(RUNTIME_IDENTIFIER.as_bytes()), Some(&Value::String("game:npc".into())));
        assert_eq!(entries[2].get(SUMMONABLE.as_bytes()), Some(&Value::Byte(0)));
        assert_eq!(ClientActor::from_entry(&entries[1]), Some(actors[1].clone()));
    }
}
