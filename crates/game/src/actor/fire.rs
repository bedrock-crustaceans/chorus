use crate::actor::query::ActorView;
use crate::actor::spawning::{Cell, Terrain};
use crate::actor::ticking::Ticking;
use crate::actor::viewers::ActorBurningChanged;
use crate::inventory::PlayerInventory;
use crate::level::{DimensionAccess, DimensionId, Dimensions};
use crate::player::gamemode::Gamemode;
use crate::player::health::{DamageIds, DamageRequest, DamageSource, Dead};
use crate::player::{Player, PlayerFlags};
use crate::registry::block_registry::BlockRegistry;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Commands, Component, Entity, Has, Query, Res, ResMut, Resource, With, Without};
use glam::IVec3;
use std::collections::HashMap;

pub const BURN_DAMAGE: f32 = 1.0;
pub const BURN_DAMAGE_INTERVAL_TICKS: u32 = 20;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Burning(pub u32);

#[derive(Message, Clone, Copy, Debug)]
pub struct SetOnFireRequest {
    pub entity: Entity,
    pub ticks: u32,
}

#[derive(Resource, Clone, Debug, Default)]
pub struct FireRules {
    pub protection_enchantment: Option<u16>,
    pub protection_per_level: f32,
}

impl FireRules {
    pub fn protection_levels(&self, inventory: &PlayerInventory) -> u32 {
        let Some(enchantment) = self.protection_enchantment else { return 0 };
        inventory
            .armor()
            .slots()
            .iter()
            .filter(|stack| !stack.is_empty())
            .map(|stack| u32::from(stack.enchantment_level(enchantment)))
            .sum()
    }

    pub fn scaled_ticks(&self, ticks: u32, protection_levels: u32) -> u32 {
        let remaining = (1.0 - self.protection_per_level * protection_levels as f32).clamp(0.0, 1.0);
        (ticks as f32 * remaining) as u32
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BurnStep {
    pub remaining: Option<u32>,
    pub damage: bool,
}

pub fn burn_step(ticks: u32, in_water: bool) -> BurnStep {
    if in_water || ticks == 0 {
        return BurnStep { remaining: None, damage: false };
    }
    let next = ticks - 1;
    BurnStep {
        remaining: Some(next).filter(|&left| left > 0),
        damage: next.is_multiple_of(BURN_DAMAGE_INTERVAL_TICKS),
    }
}

type Ignitable = (ActorView, &'static DimensionId, Option<&'static Burning>, Option<&'static PlayerInventory>, Option<&'static Gamemode>);

fn in_water<'a>(terrains: &mut HashMap<DimensionId, Terrain<'a>>, level: Option<&'a dyn DimensionAccess>, blocks: &'a BlockRegistry, dimension: DimensionId, feet: IVec3) -> bool {
    let Some(level) = level else { return false };
    let air = Some(blocks.air());
    let terrain = terrains.entry(dimension).or_insert_with(|| Terrain::new(level, blocks, dimension, air));
    terrain.cell(feet) == Cell::Water
}

pub fn ignite(
    mut messages: MessageReader<SetOnFireRequest>,
    rules: Res<FireRules>,
    level: Option<Dimensions>,
    blocks: Res<BlockRegistry>,
    targets: Query<Ignitable, Without<Dead>>,
    mut changes: MessageWriter<ActorBurningChanged>,
    mut commands: Commands,
) {
    let mut terrains = HashMap::new();
    for message in messages.read() {
        let Ok((actor, dimension, burning, inventory, gamemode)) = targets.get(message.entity) else {
            continue;
        };
        if gamemode.is_some_and(|gamemode| *gamemode == Gamemode::Creative) {
            continue;
        }
        if in_water(
            &mut terrains,
            level.as_ref().map(|level| level as &dyn DimensionAccess),
            &blocks,
            *dimension,
            actor.feet().floor().as_ivec3(),
        ) {
            continue;
        }
        let ticks = rules.scaled_ticks(message.ticks, inventory.map_or(0, |inventory| rules.protection_levels(inventory)));
        if ticks == 0 {
            continue;
        }
        let ticks = burning.map_or(ticks, |burning| burning.0.max(ticks));
        commands.entity(message.entity).insert(Burning(ticks));
        if burning.is_none() {
            changes.write(ActorBurningChanged { actor: message.entity, burning: true });
        }
    }
}

pub fn tick_burning(
    level: Option<Dimensions>,
    blocks: Res<BlockRegistry>,
    mut ids: ResMut<DamageIds>,
    mut requests: MessageWriter<DamageRequest>,
    mut changes: MessageWriter<ActorBurningChanged>,
    burning: Query<(Entity, ActorView, &DimensionId, &Burning), (Without<Dead>, With<Ticking>)>,
    dead: Query<Entity, (With<Burning>, With<Dead>)>,
    mut commands: Commands,
) {
    for entity in &dead {
        commands.entity(entity).remove::<Burning>();
        changes.write(ActorBurningChanged { actor: entity, burning: false });
    }
    let mut terrains = HashMap::new();
    for (entity, actor, dimension, burning) in &burning {
        let wet = in_water(
            &mut terrains,
            level.as_ref().map(|level| level as &dyn DimensionAccess),
            &blocks,
            *dimension,
            actor.feet().floor().as_ivec3(),
        );
        let step = burn_step(burning.0, wet);
        if step.damage {
            requests.write(DamageRequest::new(ids.allocate(), entity, BURN_DAMAGE, DamageSource::Fire));
        }
        match step.remaining {
            Some(ticks) => {
                commands.entity(entity).insert(Burning(ticks));
            }
            None => {
                commands.entity(entity).remove::<Burning>();
                changes.write(ActorBurningChanged { actor: entity, burning: false });
            }
        }
    }
}

pub fn sync_player_fire(mut players: Query<(&mut PlayerFlags, Has<Burning>), With<Player>>) {
    for (mut flags, burning) in &mut players {
        if flags.on_fire != burning {
            flags.on_fire = burning;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::components::transform::Transform;
    use glam::Vec3;

    #[test]
    fn burning_counts_down_and_hurts_every_second() {
        assert_eq!(burn_step(160, false), BurnStep { remaining: Some(159), damage: false });
        assert_eq!(burn_step(141, false), BurnStep { remaining: Some(140), damage: true });
        assert_eq!(burn_step(1, false), BurnStep { remaining: None, damage: true });
        assert_eq!(burn_step(0, false), BurnStep { remaining: None, damage: false });
    }

    #[test]
    fn water_puts_the_fire_out_without_damage() {
        assert_eq!(burn_step(100, true), BurnStep { remaining: None, damage: false });
    }

    #[test]
    fn fire_protection_scales_the_duration_down_to_nothing() {
        let rules = FireRules {
            protection_enchantment: Some(1),
            protection_per_level: 0.15,
        };
        assert_eq!(rules.scaled_ticks(80, 0), 80);
        assert_eq!(rules.scaled_ticks(80, 2), 56);
        assert_eq!(rules.scaled_ticks(80, 7), 0);
        assert_eq!(rules.scaled_ticks(80, 20), 0);
    }

    fn ignition_world() -> bevy_ecs::world::World {
        use bevy_ecs::message::Messages;
        let mut world = bevy_ecs::world::World::new();
        world.insert_resource(FireRules {
            protection_enchantment: Some(1),
            protection_per_level: 0.15,
        });
        world.insert_resource(BlockRegistry::new());
        world.init_resource::<Messages<SetOnFireRequest>>();
        world.init_resource::<Messages<ActorBurningChanged>>();
        world
    }

    #[test]
    fn igniting_keeps_the_longer_burn_and_announces_only_the_start() {
        use bevy_ecs::message::Messages;
        use bevy_ecs::system::RunSystemOnce;
        let mut world = ignition_world();
        let mob = world.spawn((Transform::at(Vec3::new(0.0, 64.0, 0.0)), DimensionId(0))).id();
        world.write_message(SetOnFireRequest { entity: mob, ticks: 80 });
        world.run_system_once(ignite).unwrap();
        assert_eq!(world.get::<Burning>(mob), Some(&Burning(80)));

        world.write_message(SetOnFireRequest { entity: mob, ticks: 40 });
        world.run_system_once(ignite).unwrap();
        assert_eq!(world.get::<Burning>(mob), Some(&Burning(80)));
        let changes: Vec<ActorBurningChanged> = world.resource_mut::<Messages<ActorBurningChanged>>().drain().collect();
        assert_eq!(changes.len(), 1);
        assert!(changes[0].burning);
    }

    #[test]
    fn creative_players_cannot_be_set_on_fire() {
        use bevy_ecs::system::RunSystemOnce;
        let mut world = ignition_world();
        let player = world.spawn((Player, Transform::at(Vec3::new(0.0, 65.62, 0.0)), DimensionId(0), Gamemode::Creative)).id();
        world.write_message(SetOnFireRequest { entity: player, ticks: 80 });
        world.run_system_once(ignite).unwrap();
        assert!(world.get::<Burning>(player).is_none());
    }

    #[test]
    fn the_player_flag_follows_the_burning_component() {
        use bevy_ecs::system::RunSystemOnce;
        let mut world = ignition_world();
        let player = world.spawn((Player, PlayerFlags::default(), Burning(10))).id();
        world.run_system_once(sync_player_fire).unwrap();
        assert!(world.get::<PlayerFlags>(player).unwrap().on_fire);
        world.entity_mut(player).remove::<Burning>();
        world.run_system_once(sync_player_fire).unwrap();
        assert!(!world.get::<PlayerFlags>(player).unwrap().on_fire);
    }
}
