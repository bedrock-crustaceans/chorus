use bevy_ecs::prelude::*;
use uuid::Uuid;

#[derive(Component, Clone, Debug)]
pub struct PlayerIdentity {
    name: String,
    xuid: String,
    uuid: Uuid,
}

impl PlayerIdentity {
    pub fn new(name: String, xuid: String, identity: Option<&str>) -> Self {
        let uuid = identity
            .and_then(|identity| Uuid::parse_str(identity).ok())
            .unwrap_or_else(|| Uuid::new_v5(&Uuid::NAMESPACE_OID, format!("OfflinePlayer:{name}").as_bytes()));
        Self { name, xuid, uuid }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn xuid(&self) -> &str {
        &self.xuid
    }

    pub fn uuid(&self) -> Uuid {
        self.uuid
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_login_uuid_is_used_as_is() {
        let identity = PlayerIdentity::new("Steve".into(), "1".into(), Some("2535f2a0-0000-3000-8000-000000000001"));
        assert_eq!(identity.uuid().to_string(), "2535f2a0-0000-3000-8000-000000000001");
    }

    #[test]
    fn a_missing_or_invalid_uuid_falls_back_to_the_name() {
        let named = PlayerIdentity::new("Steve".into(), String::new(), None);
        assert_eq!(named.uuid(), PlayerIdentity::new("Steve".into(), String::new(), Some("not a uuid")).uuid());
        assert_ne!(named.uuid(), PlayerIdentity::new("Alex".into(), String::new(), None).uuid());
    }
}
