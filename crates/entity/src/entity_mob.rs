use bevy_ecs::prelude::Component;
use std::array::from_fn;
use std::collections::HashMap;

#[derive(Component)]
pub struct EntityMob {
    // NBT fields
    pub active_effects: Option<Vec<HashMap<String, nbtx::Value>>>,
    pub air: i16,
    pub armor: [HashMap<String, nbtx::Value>; 5],
    pub attack_time: i16,
    pub attributes: Vec<HashMap<String, nbtx::Value>>,
    pub body_rot: Option<f32>,
    pub bound_x: i32,
    pub bound_y: i32,
    pub bound_z: i32,
    pub can_pickup_items: bool,
    pub dead: bool,
    pub death_time: i16,
    pub has_bound_origin: bool,
    pub has_set_can_pickup_items: bool,
    pub hurt_time: i16,
    pub leasher_id: i64,
    pub limited_life: i64,
    pub mainhand: [HashMap<String, nbtx::Value>; 1],
    pub natural_spawn: bool,
    pub offhand: [HashMap<String, nbtx::Value>; 1],
    pub persisting_offers: Option<HashMap<String, nbtx::Value>>,
    pub persisting_riches: Option<i32>,
    pub surface: bool,
    pub target_captain_id: Option<i64>,
    pub target_id: i64,
    pub trade_experience: Option<i32>,
    pub trade_tier: Option<i32>,
    pub wants_to_be_jockey: Option<bool>,
    pub exp_drop_enabled: bool,
}

impl Default for EntityMob {
    fn default() -> Self {
        Self {
            active_effects: None,
            air: 0,
            armor: from_fn(|_| HashMap::new()), // TODO: Air::ITEM
            attack_time: 0,
            attributes: vec![],
            body_rot: None,
            bound_x: 0,
            bound_y: 0,
            bound_z: 0,
            can_pickup_items: true,
            dead: false,
            death_time: 0,
            has_bound_origin: false,
            has_set_can_pickup_items: true,
            hurt_time: 0,
            leasher_id: -1,
            limited_life: 0,
            mainhand: from_fn(|_| HashMap::new()), // TODO: Air::ITEM
            natural_spawn: false,
            offhand: from_fn(|_| HashMap::new()), // TODO: Air::ITEM
            persisting_offers: None,
            persisting_riches: None,
            surface: false,
            target_captain_id: None,
            target_id: -1,
            trade_experience: None,
            trade_tier: None,
            wants_to_be_jockey: None,
            exp_drop_enabled: true,
        }
    }
}
