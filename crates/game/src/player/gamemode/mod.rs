pub mod sync;

use bevy_ecs::prelude::Component;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gamemode {
    #[default]
    Survival,
    Creative,
    Adventure,
    Spectator,
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct FlySpeed {
    pub horizontal: f32,
    pub vertical: f32,
}

impl Default for FlySpeed {
    fn default() -> Self {
        Self { horizontal: 1.0, vertical: 1.0 }
    }
}

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MayFly {
    pub held: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flight {
    pub allowed: bool,
    pub held: bool,
}

impl Flight {
    pub fn of(gamemode: &Gamemode, may_fly: Option<&MayFly>) -> Self {
        Self {
            allowed: gamemode.allows_flying() || may_fly.is_some(),
            held: !gamemode.has_collision() || may_fly.is_some_and(|may_fly| may_fly.held),
        }
    }
}

impl Gamemode {
    pub fn from_alias(alias: &str) -> Option<Self> {
        match alias.to_lowercase().as_str() {
            "survival" | "s" | "0" => Some(Self::Survival),
            "creative" | "c" | "1" => Some(Self::Creative),
            "adventure" | "a" | "2" => Some(Self::Adventure),
            "spectator" | "v" | "view" | "3" => Some(Self::Spectator),
            _ => None,
        }
    }

    pub fn id(&self) -> i32 {
        match self {
            Self::Survival => 0,
            Self::Creative => 1,
            Self::Adventure => 2,
            Self::Spectator => 6,
        }
    }

    pub fn from_id(id: i32) -> Option<Self> {
        match id {
            0 => Some(Self::Survival),
            1 => Some(Self::Creative),
            2 => Some(Self::Adventure),
            6 => Some(Self::Spectator),
            _ => None,
        }
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::Survival => "Survival",
            Self::Creative => "Creative",
            Self::Adventure => "Adventure",
            Self::Spectator => "Spectator",
        }
    }

    /// Whether the player may break and place blocks.
    pub fn allows_editing(&self) -> bool {
        matches!(self, Self::Survival | Self::Creative)
    }

    /// Whether the player touches the world at all: picking up and dropping items, picking blocks,
    /// using doors and containers, attacking.
    pub fn allows_interaction(&self) -> bool {
        *self != Self::Spectator
    }

    pub fn allows_flying(&self) -> bool {
        matches!(self, Self::Creative | Self::Spectator)
    }

    pub fn has_collision(&self) -> bool {
        *self != Self::Spectator
    }

    /// Whether players in other game modes can see this one. Spectators still see each other.
    pub fn visible(&self) -> bool {
        *self != Self::Spectator
    }

    pub fn invulnerable(&self) -> bool {
        matches!(self, Self::Creative | Self::Spectator)
    }
}
