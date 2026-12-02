use crate::Tick;
use crate::actor::ai::AiRng;
use crate::actor::item::spawn_item_at;
use crate::actor::projectile::{Projectile, Projectiles, body_box, rotation_for_velocity, tick_projectiles};
use crate::actor::viewers::{ActorSet, Despawn, update_viewers};
use crate::entity::components::actor_id::ActorId;
use crate::entity::components::transform::Transform;
use crate::item::ItemTakenMessage;
use crate::item::item_entity::ItemEntity;
use crate::level::{DimensionId, LevelEventMessage, LevelSoundMessage};
use crate::player::gamemode::Gamemode;
use crate::player::health::{Dead, below_world};
use crate::player::{PLAYER_EYE_HEIGHT, PLAYER_HEIGHT, PLAYER_WIDTH, Player};
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use crate::server_auth::inventory::{InventoryChangedMessage, PlayerInventory};
use bevy_app::{App, Plugin};
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{Commands, Component, Entity, Has, Query, Res, ResMut, With, Without};
use bevy_ecs::schedule::IntoScheduleConfigs;
use glam::Vec3;

const NO_SOUND_DATA: i32 = -1;
const CREATIVE_PICKUP_SPREAD: f32 = 0.7;
const CREATIVE_PICKUP_SCALE: f32 = 2000.0;

#[derive(Component, Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retrievable {
    pub player_owned: bool,
    pub creative: bool,
    pub slot: Option<u8>,
    pub ground_ticks: u32,
    pub returning: bool,
    pub return_ticks: u32,
    pub announced_returning: bool,
}

impl Retrievable {
    pub fn counts_ground_time(&mut self, on_ground: bool, needed: u32) {
        if on_ground {
            self.ground_ticks += 1;
        }
        if self.ground_ticks >= needed {
            self.returning = true;
        }
    }
}

pub fn pickup_allowed(loyal: bool, player_owned: bool, on_ground: bool, returning: bool, owner_is_player: bool) -> bool {
    player_owned && (!loyal || owner_is_player) && (on_ground || (returning && owner_is_player))
}

type Returning = (Entity, &'static mut Projectile, &'static mut Retrievable, &'static mut Transform, &'static DimensionId);

#[allow(clippy::too_many_arguments)]
pub fn return_to_owner(
    mut projectiles: Query<Returning, Without<Despawn>>,
    owners: Query<(&Transform, Has<Dead>), Without<Retrievable>>,
    definitions: Res<Projectiles>,
    mut sounds: MessageWriter<LevelSoundMessage>,
    mut server_state: ResMut<ServerState>,
    mut commands: Commands,
) {
    for (entity, mut projectile, mut retrievable, mut transform, dimension) in &mut projectiles {
        let Some(retrieval) = definitions.definitions.get(&projectile.identifier).and_then(|definition| definition.retrieval.as_ref()) else {
            continue;
        };
        let level = projectile.item.enchantment_level(retrieval.return_enchantment);
        retrievable.counts_ground_time(projectile.stuck.is_some(), retrieval.ground_ticks);
        if below_world(dimension.0, transform.position.y) {
            if level == 0 {
                commands.entity(entity).insert(Despawn);
                continue;
            }
            retrievable.returning = true;
        }
        if level == 0 || !retrievable.returning {
            continue;
        }
        let Some((owner_transform, owner_dead)) = projectile.owner.and_then(|owner| owners.get(owner).ok()) else {
            continue;
        };
        if owner_dead {
            spawn_item_at(&mut commands, &mut server_state, ItemEntity::new(projectile.item.clone()), transform.position, Vec3::ZERO, dimension.0);
            commands.entity(entity).insert(Despawn);
            continue;
        }
        let (position, velocity) = retrieval.return_step(transform.position, transform.velocity, owner_transform.position, level);
        projectile.stuck = None;
        if retrievable.return_ticks == 0 {
            sounds.write(LevelSoundMessage {
                dimension_id: dimension.0,
                name: retrieval.return_sound.0,
                position: owner_transform.position,
                data: NO_SOUND_DATA,
            });
        }
        retrievable.return_ticks += 1;
        transform.position = position + velocity;
        transform.velocity = velocity;
        transform.rotation = rotation_for_velocity(velocity, transform.rotation.y);
    }
}

type Picker = (Entity, &'static Transform, &'static DimensionId, &'static ActorId, &'static Gamemode, &'static mut PlayerInventory);

#[allow(clippy::too_many_arguments)]
pub fn pick_up_retrievables(
    mut players: Query<Picker, (With<Player>, Without<Dead>)>,
    retrievables: Query<(Entity, &Projectile, &Retrievable, &Transform, &DimensionId), Without<Despawn>>,
    definitions: Res<Projectiles>,
    items: Res<ItemRegistry>,
    mut rng: ResMut<AiRng>,
    mut taken: MessageWriter<ItemTakenMessage>,
    mut events: MessageWriter<LevelEventMessage>,
    mut changed: MessageWriter<InventoryChangedMessage>,
    actors: Query<&ActorId>,
    mut commands: Commands,
) {
    let mut claimed = Vec::new();
    for (player, transform, dimension, player_actor, gamemode, mut inventory) in &mut players {
        if !gamemode.allows_interaction() {
            continue;
        }
        let feet = transform.position - Vec3::Y * PLAYER_EYE_HEIGHT;
        let (low, high) = body_box(feet, PLAYER_WIDTH, PLAYER_HEIGHT);
        for (entity, projectile, retrievable, projectile_transform, projectile_dimension) in &retrievables {
            if projectile_dimension.0 != dimension.0 || claimed.contains(&entity) {
                continue;
            }
            let Some(retrieval) = definitions.definitions.get(&projectile.identifier).and_then(|definition| definition.retrieval.as_ref()) else {
                continue;
            };
            let owner_is_player = projectile.owner == Some(player);
            let loyal = projectile.item.enchantment_level(retrieval.return_enchantment) > 0;
            if !pickup_allowed(loyal, retrievable.player_owned, projectile.stuck.is_some(), retrievable.returning, owner_is_player) {
                continue;
            }
            let (item_low, item_high) = body_box(projectile_transform.position - Vec3::Y * (retrieval.size[1] / 2.0), retrieval.size[0], retrieval.size[1]);
            if !(item_low.cmple(high).all() && item_high.cmpge(low).all()) {
                continue;
            }
            if retrievable.creative {
                events.write(LevelEventMessage {
                    dimension_id: dimension.0,
                    event_id: retrieval.creative_event,
                    position: projectile_transform.position,
                    data: ((rng.gaussian() * CREATIVE_PICKUP_SPREAD + 1.0) * CREATIVE_PICKUP_SCALE) as i32,
                });
            } else {
                let stack = projectile.item.clone();
                let favored = retrievable.slot.map(usize::from).filter(|slot| inventory.main().get(*slot).is_some_and(|held| held.is_empty()));
                let stored = match favored {
                    Some(slot) => inventory.main_mut().set(slot, stack),
                    None => inventory.main_mut().add(stack.clone(), items.max_stack_size(stack.id)),
                };
                if !stored {
                    continue;
                }
                changed.write(InventoryChangedMessage { entity: player });
            }
            if let Ok(actor) = actors.get(entity) {
                taken.write(ItemTakenMessage {
                    item_entity: entity,
                    dimension_id: dimension.0,
                    item_unique_id: actor.unique_id,
                    item_runtime_id: actor.runtime_id,
                    player_runtime_id: player_actor.runtime_id,
                });
            }
            claimed.push(entity);
            commands.entity(entity).insert(Despawn);
        }
    }
}

pub struct RetrievalPlugin;

impl Plugin for RetrievalPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<ItemTakenMessage>()
            .add_message::<LevelEventMessage>()
            .add_message::<LevelSoundMessage>()
            .add_message::<InventoryChangedMessage>()
            .add_systems(
                Tick,
                (return_to_owner.before(tick_projectiles), pick_up_retrievables.after(tick_projectiles))
                    .in_set(ActorSet::Simulate)
                    .before(update_viewers),
            );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::projectile::{Retrieval, SoundName, stick_expired};

    fn retrieval() -> Retrieval {
        Retrieval {
            size: [0.25, 0.35],
            return_enchantment: 31,
            ground_ticks: 5,
            height_pull: 0.015,
            pull: 0.05,
            drag: 0.05,
            return_sound: SoundName("return"),
            creative_event: 1030,
        }
    }

    #[test]
    fn a_trident_starts_returning_after_five_ticks_on_the_ground() {
        let mut state = Retrievable::default();
        for _ in 0..4 {
            state.counts_ground_time(true, 5);
        }
        assert!(!state.returning);
        state.counts_ground_time(true, 5);
        assert!(state.returning);
        let mut airborne = Retrievable::default();
        for _ in 0..10 {
            airborne.counts_ground_time(false, 5);
        }
        assert!(!airborne.returning);
    }

    #[test]
    fn the_return_pulls_towards_the_owner_scaled_by_loyalty_and_damps_the_velocity() {
        let retrieval = retrieval();
        let (position, velocity) = retrieval.return_step(Vec3::new(0.0, 0.0, 0.0), Vec3::new(1.0, 0.0, 0.0), Vec3::new(0.0, 10.0, 0.0), 2);
        assert!((position.y - 10.0 * 0.015 * 2.0).abs() < 1e-5);
        assert!((velocity.x - 0.95).abs() < 1e-6);
        assert!((velocity.y - 0.05 * 2.0).abs() < 1e-6);
        let (still, kept) = retrieval.return_step(Vec3::ONE, Vec3::ZERO, Vec3::ONE, 3);
        assert_eq!((still, kept), (Vec3::ONE, Vec3::ZERO));
    }

    #[test]
    fn a_loyal_trident_is_only_picked_up_by_its_owner_and_a_flying_one_only_while_returning() {
        assert!(pickup_allowed(false, true, true, false, false));
        assert!(!pickup_allowed(true, true, true, false, false));
        assert!(pickup_allowed(true, true, true, false, true));
        assert!(!pickup_allowed(false, true, false, false, true));
        assert!(pickup_allowed(true, true, false, true, true));
        assert!(!pickup_allowed(false, false, true, false, true));
    }

    #[test]
    fn a_stuck_player_trident_never_expires_while_other_projectiles_do() {
        let mut stuck = 2;
        assert!(!stick_expired(&mut stuck, true));
        assert!(!stick_expired(&mut stuck, true));
        assert!(!stick_expired(&mut stuck, true));
        let mut arrow = 2;
        assert!(!stick_expired(&mut arrow, false));
        assert!(stick_expired(&mut arrow, false));
    }
}
