pub const DEFAULT_NAMESPACE: &str = "minecraft:";
pub const ITEM_ACTOR: &str = "minecraft:item";
pub const XP_ORB_ACTOR: &str = "minecraft:xp_orb";
pub const PLAYER_ACTOR: &str = "minecraft:player";
pub const ITEM_ACTOR_NUMERIC_ID: i32 = 64;
pub const XP_ORB_ACTOR_NUMERIC_ID: i32 = 69;

pub fn without_default_namespace(identifier: &str) -> &str {
    identifier.strip_prefix(DEFAULT_NAMESPACE).unwrap_or(identifier)
}
