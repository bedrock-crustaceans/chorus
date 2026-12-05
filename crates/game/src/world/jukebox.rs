use nbtx::{Compound, Value};

pub fn record_in(tag: &Compound) -> Option<&str> {
    match tag.get(RECORD_KEY.as_bytes()) {
        Some(Value::Compound(record)) => match record.get("Name".as_bytes()) {
            Some(Value::String(name)) => std::str::from_utf8(name.as_ref()).ok(),
            _ => None,
        },
        _ => None,
    }
}

pub const RECORD_KEY: &str = "RecordItem";
