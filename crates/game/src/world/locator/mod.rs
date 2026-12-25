pub mod sync;

use crate::inventory::PlayerInventory;
use crate::level::DimensionId;
use crate::player::Player;
use crate::registry::item_registry::ItemRegistry;
use crate::schedule::{Finish, FinishStage};
use bevy_app::{App, Plugin};
use bevy_ecs::prelude::{Component, Entity, IntoScheduleConfigs, On, Remove, ResMut, Resource};
use glam::{Vec2, Vec3};
use rustc_hash::FxHashMap;
use uuid::Uuid;

const PLAYER_WAYPOINT_NAMESPACE: Uuid = Uuid::from_u128(0x6d3c_91b4_4f82_4a17_9c63_2e5b_8104_a7d1);

pub mod update_flags {
    pub const POSITION: u32 = 1 << 0;
    pub const VISIBILITY: u32 = 1 << 1;
    pub const TEXTURE_PATH: u32 = 1 << 2;
    pub const ICON_SIZE: u32 = 1 << 3;
    pub const COLOR: u32 = 1 << 4;
    pub const CLIENT_POSITION_AUTHORITY: u32 = 1 << 5;
    pub const ALL: u32 = POSITION | VISIBILITY | TEXTURE_PATH | ICON_SIZE | COLOR | CLIENT_POSITION_AUTHORITY;
}

pub struct LocatorBarPlugin;

impl Plugin for LocatorBarPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LocatorBar>()
            .init_resource::<LocatorBarRules>()
            .init_resource::<sync::LocatorBarSync>()
            .add_observer(remove_waypoints_of_leaving_player)
            .add_systems(Finish, sync::sync_locator_bar.in_set(FinishStage::Send));
    }
}

fn remove_waypoints_of_leaving_player(player: On<Remove<Player>>, mut bar: ResMut<LocatorBar>) {
    bar.remove_for_player(player.entity);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WaypointId(pub Uuid);

impl WaypointId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn for_player(unique_id: i64) -> Self {
        Self(Uuid::new_v5(&PLAYER_WAYPOINT_NAMESPACE, &unique_id.to_le_bytes()))
    }
}

impl Default for WaypointId {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WaypointColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl WaypointColor {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn from_rgb_u32(rgb: u32) -> Self {
        Self::rgb(((rgb >> 16) & 0xff) as u8, ((rgb >> 8) & 0xff) as u8, (rgb & 0xff) as u8)
    }

    pub const fn to_argb_i32(self) -> i32 {
        (((self.a as u32) << 24) | ((self.r as u32) << 16) | ((self.g as u32) << 8) | (self.b as u32)) as i32
    }

    /// Deterministically derives a bright, readable locator color from a UUID.
    pub fn from_uuid(uuid: Uuid) -> Self {
        let (hi, lo) = uuid.as_u64_pair();
        let mixed = hi ^ lo;
        let hash = (mixed as u32) ^ ((mixed >> 32) as u32);
        let hue = (hash % 360) as f32;
        hsl_to_rgb(hue, 0.72, 0.62)
    }
}

fn hsl_to_rgb(hue: f32, saturation: f32, lightness: f32) -> WaypointColor {
    let chroma = (1.0 - (2.0 * lightness - 1.0).abs()) * saturation;
    let sector = (hue / 60.0).rem_euclid(6.0);
    let second = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let (r1, g1, b1) = match sector as u32 {
        0 => (chroma, second, 0.0),
        1 => (second, chroma, 0.0),
        2 => (0.0, chroma, second),
        3 => (0.0, second, chroma),
        4 => (second, 0.0, chroma),
        _ => (chroma, 0.0, second),
    };
    let offset = lightness - chroma * 0.5;
    let channel = |value: f32| ((value + offset).clamp(0.0, 1.0) * 255.0).round() as u8;
    WaypointColor::rgb(channel(r1), channel(g1), channel(b1))
}

/// Optional override for a player's locator bar waypoint color.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayerWaypointColor(pub WaypointColor);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WaypointAudience {
    #[default]
    Everyone,
    Player(Entity),
}

impl WaypointAudience {
    pub fn includes(self, viewer: Entity) -> bool {
        match self {
            Self::Everyone => true,
            Self::Player(target) => target == viewer,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Waypoint {
    pub position: Vec3,
    pub dimension: DimensionId,
    pub audience: WaypointAudience,
    pub visible: bool,
    pub color: Option<WaypointColor>,
    pub texture_path: Option<String>,
    pub icon_size: Option<Vec2>,
}

impl Waypoint {
    pub fn new(dimension: DimensionId, position: Vec3) -> Self {
        Self {
            position,
            dimension,
            audience: WaypointAudience::Everyone,
            visible: true,
            color: None,
            texture_path: None,
            icon_size: None,
        }
    }

    pub fn for_player(mut self, player: Entity) -> Self {
        self.audience = WaypointAudience::Player(player);
        self
    }

    pub fn for_everyone(mut self) -> Self {
        self.audience = WaypointAudience::Everyone;
        self
    }

    pub fn color(mut self, color: WaypointColor) -> Self {
        self.color = Some(color);
        self
    }

    pub fn texture(mut self, path: impl Into<String>) -> Self {
        self.texture_path = Some(path.into());
        self
    }

    pub fn icon_size(mut self, size: Vec2) -> Self {
        self.icon_size = Some(size);
        self
    }

    pub fn icon(mut self, path: impl Into<String>, size: Vec2) -> Self {
        self.texture_path = Some(path.into());
        self.icon_size = Some(size);
        self
    }

    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }
}

#[derive(Resource, Default, Debug)]
pub struct LocatorBar {
    waypoints: FxHashMap<WaypointId, Waypoint>,
}

impl LocatorBar {
    pub fn add(&mut self, waypoint: Waypoint) -> WaypointId {
        let id = WaypointId::new();
        self.waypoints.insert(id, waypoint);
        id
    }

    pub fn set(&mut self, id: WaypointId, waypoint: Waypoint) -> Option<Waypoint> {
        self.waypoints.insert(id, waypoint)
    }

    pub fn update(&mut self, id: WaypointId, edit: impl FnOnce(&mut Waypoint)) -> bool {
        let Some(waypoint) = self.waypoints.get_mut(&id) else {
            return false;
        };
        edit(waypoint);
        true
    }

    pub fn remove(&mut self, id: WaypointId) -> Option<Waypoint> {
        self.waypoints.remove(&id)
    }

    pub fn remove_for_player(&mut self, player: Entity) -> usize {
        let before = self.waypoints.len();
        self.waypoints.retain(|_, waypoint| waypoint.audience != WaypointAudience::Player(player));
        before - self.waypoints.len()
    }

    pub fn get(&self, id: WaypointId) -> Option<&Waypoint> {
        self.waypoints.get(&id)
    }

    pub fn iter(&self) -> impl Iterator<Item = (WaypointId, &Waypoint)> {
        self.waypoints.iter().map(|(id, waypoint)| (*id, waypoint))
    }

    pub fn clear(&mut self) {
        self.waypoints.clear();
    }

    pub fn len(&self) -> usize {
        self.waypoints.len()
    }

    pub fn is_empty(&self) -> bool {
        self.waypoints.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct WaypointTextureTier {
    pub min_distance: f32,
    pub texture_path: String,
    /// A scale, 1 is the full size of a dot.
    pub icon_size: Vec2,
}

pub type PlayerConcealCheck = fn(&PlayerInventory, &ItemRegistry) -> bool;

#[derive(Resource, Clone, Debug)]
pub struct LocatorBarRules {
    pub player_waypoints: bool,
    pub update_interval_ticks: u64,
    pub position_angle_threshold_radians: f32,
    pub position_distance_threshold: f32,
    pub min_move_distance: f32,
    pub client_authority_factor: f32,
    pub player_texture_tiers: Vec<WaypointTextureTier>,
    pub default_custom_texture_tiers: Vec<WaypointTextureTier>,
    pub player_conceal_checks: Vec<PlayerConcealCheck>,
}

impl Default for LocatorBarRules {
    fn default() -> Self {
        Self {
            player_waypoints: true,
            update_interval_ticks: 10,
            position_angle_threshold_radians: 4.0_f32.to_radians(),
            position_distance_threshold: 16.0,
            min_move_distance: 0.25,
            client_authority_factor: 0.95,
            player_texture_tiers: Vec::new(),
            default_custom_texture_tiers: Vec::new(),
            player_conceal_checks: Vec::new(),
        }
    }
}

impl LocatorBarRules {
    pub fn select_texture(tiers: &[WaypointTextureTier], distance: f32) -> Option<&WaypointTextureTier> {
        tiers.iter().rfind(|tier| distance >= tier.min_distance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::world::World;

    #[test]
    fn color_encodes_as_argb_i32() {
        let color = WaypointColor::rgb(0x12, 0x34, 0x56);
        assert_eq!(color.to_argb_i32(), 0xff12_3456_u32 as i32);
        assert_eq!(WaypointColor::from_rgb_u32(0x123456), color);
        assert_eq!(WaypointColor::rgba(0x12, 0x34, 0x56, 0x80).to_argb_i32(), 0x8012_3456_u32 as i32);
    }

    #[test]
    fn uuid_colors_are_stable_and_opaque() {
        let id = Uuid::from_u128(0x0123_4567_89ab_cdef_fedc_ba98_7654_3210);
        let first = WaypointColor::from_uuid(id);
        let second = WaypointColor::from_uuid(id);
        assert_eq!(first, second);
        assert_eq!(first.a, 255);
    }

    #[test]
    fn custom_waypoints_can_be_added_updated_and_removed() {
        let mut world = World::new();
        let player = world.spawn_empty().id();
        let mut bar = LocatorBar::default();
        let id = bar.add(
            Waypoint::new(DimensionId(0), Vec3::new(10.0, 64.0, -20.0))
                .for_player(player)
                .color(WaypointColor::rgb(255, 0, 0))
                .icon("textures/ui/locator_bar_dot_0", Vec2::splat(1.0)),
        );
        assert_eq!(bar.len(), 1);
        assert!(bar.update(id, |wp| wp.position = Vec3::new(20.0, 64.0, -20.0)));
        assert_eq!(bar.get(id).unwrap().position, Vec3::new(20.0, 64.0, -20.0));
        assert_eq!(bar.remove_for_player(player), 1);
        assert!(bar.is_empty());
        assert!(!bar.update(id, |_| {}));
    }

    #[test]
    fn a_leaving_player_takes_only_their_own_waypoints() {
        let mut app = App::new();
        app.add_plugins(LocatorBarPlugin);
        let leaving = app.world_mut().spawn(Player).id();
        let staying = app.world_mut().spawn(Player).id();
        let mut bar = app.world_mut().resource_mut::<LocatorBar>();
        let waypoint = Waypoint::new(DimensionId(0), Vec3::ZERO);
        let lost = bar.add(waypoint.clone().for_player(leaving));
        let kept = [bar.add(waypoint.clone().for_player(staying)), bar.add(waypoint)];

        app.world_mut().entity_mut(leaving).despawn();

        let bar = app.world().resource::<LocatorBar>();
        assert!(bar.get(lost).is_none());
        assert!(kept.iter().all(|id| bar.get(*id).is_some()));
    }

    #[test]
    fn texture_tier_selection_picks_highest_matching_lower_bound() {
        let tiers = vec![
            WaypointTextureTier {
                min_distance: 0.0,
                texture_path: "near".to_owned(),
                icon_size: Vec2::splat(1.0),
            },
            WaypointTextureTier {
                min_distance: 179.0,
                texture_path: "mid".to_owned(),
                icon_size: Vec2::splat(5.0),
            },
            WaypointTextureTier {
                min_distance: 281.0,
                texture_path: "far".to_owned(),
                icon_size: Vec2::splat(3.0),
            },
        ];
        assert_eq!(LocatorBarRules::select_texture(&tiers, 0.0).unwrap().texture_path, "near");
        assert_eq!(LocatorBarRules::select_texture(&tiers, 178.9).unwrap().texture_path, "near");
        assert_eq!(LocatorBarRules::select_texture(&tiers, 179.0).unwrap().texture_path, "mid");
        assert_eq!(LocatorBarRules::select_texture(&tiers, 500.0).unwrap().texture_path, "far");
    }
}
