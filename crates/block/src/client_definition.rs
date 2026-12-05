use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq)]
pub struct ClientBlockDefinition {
    pub name: String,
    pub definition: HashMap<String, nbtx::Value>,
}

fn field<'a>(compound: &'a nbtx::Compound, name: &str) -> Option<&'a nbtx::Value> {
    compound.iter().find(|(key, _)| AsRef::<[u8]>::as_ref(key) == name.as_bytes()).map(|(_, value)| value)
}

pub fn decode_client_definitions(bytes: &[u8]) -> Vec<ClientBlockDefinition> {
    let mut reader = bytes;
    let value: nbtx::Value = nbtx::from_be_bytes(&mut reader).expect("the block definitions are big-endian NBT");
    let nbtx::Value::Compound(root) = value else { panic!("the block definitions root is a compound") };
    let Some(nbtx::Value::List(list)) = field(&root, "properties") else {
        panic!("the block definitions have a properties list")
    };
    list.iter()
        .map(|entry| {
            let nbtx::Value::Compound(entry) = entry else { panic!("a block definition is a compound") };
            let Some(nbtx::Value::String(name)) = field(&entry, "name") else {
                panic!("a block definition has a name")
            };
            let Some(nbtx::Value::Compound(definition)) = field(&entry, "properties") else {
                panic!("a block definition has properties")
            };
            ClientBlockDefinition {
                name: name.to_string(),
                definition: definition.iter().map(|(key, value)| (key.to_string(), value.clone())).collect(),
            }
        })
        .collect()
}
