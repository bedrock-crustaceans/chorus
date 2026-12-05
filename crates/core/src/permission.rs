use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
#[serde(rename_all = "snake_case")]
pub enum PermissionLevel {
    #[default]
    #[serde(alias = "any")]
    Member,
    #[serde(alias = "game_directors", alias = "gamedirectors", alias = "op")]
    Operator,
    Admin,
    Host,
    Owner,
    Internal,
}

impl PermissionLevel {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Member => "member",
            Self::Operator => "operator",
            Self::Admin => "admin",
            Self::Host => "host",
            Self::Owner => "owner",
            Self::Internal => "internal",
        }
    }
}
