pub use chorus_game::world::locator::*;

use crate::inventory::PlayerInventory;
use crate::registry::item_registry::ItemRegistry;
use bevy_app::{App, Plugin};
use glam::Vec2;

const HELMET_SLOT: usize = 0;

const CONCEALING_HEAD_ITEMS: [&str; 9] = [
    "minecraft:carved_pumpkin",
    "minecraft:skeleton_skull",
    "minecraft:wither_skeleton_skull",
    "minecraft:zombie_head",
    "minecraft:player_head",
    "minecraft:creeper_head",
    "minecraft:dragon_head",
    "minecraft:piglin_head",
    "minecraft:skull",
];

pub fn vanilla_player_texture_tiers() -> Vec<WaypointTextureTier> {
    vec![
        WaypointTextureTier {
            min_distance: 0.0,
            texture_path: "textures/ui/locator_bar_dot_0".to_owned(),
            icon_size: Vec2::new(7.0, 7.0),
        },
        WaypointTextureTier {
            min_distance: 179.0,
            texture_path: "textures/ui/locator_bar_dot_1".to_owned(),
            icon_size: Vec2::new(7.0, 7.0),
        },
        WaypointTextureTier {
            min_distance: 230.0,
            texture_path: "textures/ui/locator_bar_dot_2".to_owned(),
            icon_size: Vec2::new(5.0, 5.0),
        },
        WaypointTextureTier {
            min_distance: 281.0,
            texture_path: "textures/ui/locator_bar_dot_3".to_owned(),
            icon_size: Vec2::new(3.0, 3.0),
        },
    ]
}

pub fn is_wearing_concealing_head(inventory: &PlayerInventory, items: &ItemRegistry) -> bool {
    let Some(helmet) = inventory.armor().get(HELMET_SLOT) else {
        return false;
    };
    if helmet.is_empty() {
        return false;
    }
    items.identifier(helmet.id).is_some_and(|identifier| CONCEALING_HEAD_ITEMS.contains(&identifier))
}

pub struct VanillaLocatorBarPlugin;

impl Plugin for VanillaLocatorBarPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<LocatorBarRules>();
        let mut rules = app.world_mut().resource_mut::<LocatorBarRules>();
        let tiers = vanilla_player_texture_tiers();
        rules.player_texture_tiers = tiers.clone();
        rules.default_custom_texture_tiers = tiers;
        let check: PlayerConcealCheck = is_wearing_concealing_head;
        if !rules.player_conceal_checks.iter().any(|&existing| std::ptr::fn_addr_eq(existing, check)) {
            rules.player_conceal_checks.push(check);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::config::NetworkLimitsConfig;
    use crate::entity::components::actor_id::ActorId;
    use crate::entity::components::transform::Transform;
    use crate::item::item_stack::ItemStack;
    use crate::level::DimensionId;
    use crate::network::session::Session;
    use crate::network::session::login::LoginConfig;
    use crate::network::session::state::{SessionState, SessionStateChanged};
    use crate::network::transport::SessionId;
    use crate::player::gamemode::Gamemode;
    use crate::protocol::BedrockProtocol;
    use crate::server::ServerState;
    use bedrock::network::login::{LoginOptions, NetworkSettings};
    use bedrock::protocol::v975::packets::{LocatorBarPayload, LocatorBarPayloadAction};
    use bevy_ecs::message::MessageWriter;
    use bevy_ecs::prelude::{Entity, Query};
    use bevy_ecs::system::RunSystemOnce;
    use glam::Vec3;
    use std::sync::Arc;

    fn stack(items: &ItemRegistry, identifier: &str) -> ItemStack {
        ItemStack {
            id: items.get(identifier).expect(identifier),
            count: 1,
            ..ItemStack::default()
        }
    }

    fn spawn_player(app: &mut App, unique_id: i64, position: Vec3) -> Entity {
        let session = Session::new(
            Entity::PLACEHOLDER,
            SessionId {
                transport: "test",
                key: Arc::from(unique_id.to_string()),
                encryption: false,
            },
            LoginConfig {
                options: LoginOptions::default(),
                settings: NetworkSettings::default(),
                encryption: false,
            },
            &NetworkLimitsConfig::default(),
        );
        let entity = app
            .world_mut()
            .spawn((
                session,
                ActorId {
                    unique_id,
                    runtime_id: unique_id as u64,
                },
                Transform::at(position),
                DimensionId(0),
                Gamemode::Survival,
                PlayerInventory::default(),
            ))
            .id();
        app.world_mut()
            .run_system_once(move |mut sessions: Query<&mut Session>, mut writer: MessageWriter<SessionStateChanged>| {
                sessions.get_mut(entity).unwrap().set_state(SessionState::Play, &mut writer);
            })
            .unwrap();
        entity
    }

    fn take_payloads(app: &mut App, entity: Entity) -> Vec<LocatorBarPayload> {
        let mut session = app.world_mut().get_mut::<Session>(entity).unwrap();
        let packets = session.queued().to_vec();
        session.take_outgoing();
        packets
            .into_iter()
            .filter_map(|packet| match packet {
                BedrockProtocol::LocatorBarPacket(locator) => Some(locator.waypoints),
                _ => None,
            })
            .flatten()
            .collect()
    }

    #[test]
    fn carved_pumpkin_and_mob_heads_conceal_player_while_regular_helmets_do_not() {
        let items = ItemRegistry::vanilla();
        let mut app = App::new();
        app.insert_resource(ServerState::new())
            .insert_resource(items)
            .init_resource::<LocatorBar>()
            .init_resource::<sync::LocatorBarSync>()
            .add_message::<SessionStateChanged>()
            .add_plugins(VanillaLocatorBarPlugin);

        let viewer = spawn_player(&mut app, 1, Vec3::ZERO);
        let target = spawn_player(&mut app, 2, Vec3::new(100.0, 64.0, 0.0));

        app.world_mut().run_system_once(sync::sync_locator_bar).unwrap();
        let added = take_payloads(&mut app, viewer);
        assert_eq!(added.len(), 1);
        assert!(matches!(added[0].action, LocatorBarPayloadAction::Add));
        assert_eq!(added[0].waypoint.texture_path.as_deref(), Some("textures/ui/locator_bar_dot_0"));
        assert_eq!(added[0].waypoint.icon_size, Some((7.0, 7.0)));

        // Iron helmet keeps the waypoint visible.
        let iron = stack(app.world().resource::<ItemRegistry>(), "minecraft:iron_helmet");
        app.world_mut().get_mut::<PlayerInventory>(target).unwrap().armor_mut().set(HELMET_SLOT, iron);
        app.world_mut().run_system_once(sync::sync_locator_bar).unwrap();
        assert!(take_payloads(&mut app, viewer).is_empty());

        // Carved pumpkin hides the waypoint.
        let pumpkin = stack(app.world().resource::<ItemRegistry>(), "minecraft:carved_pumpkin");
        app.world_mut().get_mut::<PlayerInventory>(target).unwrap().armor_mut().set(HELMET_SLOT, pumpkin);
        app.world_mut().run_system_once(sync::sync_locator_bar).unwrap();
        let hidden = take_payloads(&mut app, viewer);
        assert_eq!(hidden.len(), 1);
        assert!(matches!(hidden[0].action, LocatorBarPayloadAction::Remove));

        // Swapping to a mob head keeps it hidden.
        let head = stack(app.world().resource::<ItemRegistry>(), "minecraft:creeper_head");
        app.world_mut().get_mut::<PlayerInventory>(target).unwrap().armor_mut().set(HELMET_SLOT, head);
        app.world_mut().run_system_once(sync::sync_locator_bar).unwrap();
        assert!(take_payloads(&mut app, viewer).is_empty());

        // Removing the head reveals the waypoint again.
        app.world_mut().get_mut::<PlayerInventory>(target).unwrap().armor_mut().set(HELMET_SLOT, ItemStack::air());
        app.world_mut().run_system_once(sync::sync_locator_bar).unwrap();
        let shown = take_payloads(&mut app, viewer);
        assert_eq!(shown.len(), 1);
        assert!(matches!(shown[0].action, LocatorBarPayloadAction::Add));
    }

    #[test]
    fn vanilla_distance_tiers_update_texture_and_icon_size() {
        let mut app = App::new();
        app.insert_resource(ServerState::new())
            .init_resource::<LocatorBar>()
            .init_resource::<sync::LocatorBarSync>()
            .add_message::<SessionStateChanged>()
            .add_plugins(VanillaLocatorBarPlugin);

        let viewer = spawn_player(&mut app, 1, Vec3::ZERO);
        let target = spawn_player(&mut app, 2, Vec3::new(100.0, 64.0, 0.0));

        app.world_mut().run_system_once(sync::sync_locator_bar).unwrap();
        let _ = take_payloads(&mut app, viewer);

        app.world_mut().get_mut::<Transform>(target).unwrap().position = Vec3::new(300.0, 64.0, 0.0);
        for _ in 0..10 {
            app.world_mut().resource_mut::<ServerState>().advance_tick();
        }
        app.world_mut().run_system_once(sync::sync_locator_bar).unwrap();
        let updated = take_payloads(&mut app, viewer);
        assert_eq!(updated.len(), 1);
        assert!(matches!(updated[0].action, LocatorBarPayloadAction::Update));
        assert_ne!(updated[0].waypoint.update_flag & update_flags::TEXTURE_PATH, 0);
        assert_ne!(updated[0].waypoint.update_flag & update_flags::ICON_SIZE, 0);
        assert_eq!(updated[0].waypoint.texture_path.as_deref(), Some("textures/ui/locator_bar_dot_3"));
        assert_eq!(updated[0].waypoint.icon_size, Some((3.0, 3.0)));
    }
}
