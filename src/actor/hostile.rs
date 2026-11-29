use crate::actor::ai::{GoalContext, GoalDef, GoalStatus, clear_state, no_start};
use crate::actor::viewers::{Viewers, send_to_viewers};
use crate::entity::components::actor_id::ActorId;
use crate::level::world_state::Difficulty;
use crate::network::BedrockProtocol;
use crate::network::session::Session;
use crate::player::combat::{armor_of, reduce_for_armor};
use crate::player::health::{DamageIds, DamageRequest, DamageSource, Dead};
use crate::player::inventory::PlayerInventory;
use crate::registry::item_registry::ItemRegistry;
use bedrock::protocol::v662::types::ActorRuntimeID;
use bedrock::protocol::v898::packets::AnimatePacketAction;
use bedrock::protocol::v2225::packets::AnimatePacket;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::prelude::{Component, Entity, Query, Res, ResMut, Without};
use glam::Vec3;

pub const FOLLOW_RANGE: f32 = 16.0;
pub const LOSE_RANGE: f32 = 24.0;
pub const TARGET_INTERVAL: i64 = 10;
pub const CHASE_SPEED: f32 = 0.23;
pub const CHASE_STOP_DISTANCE: f32 = 1.2;
pub const MELEE_START_REACH: f32 = 1.5;
pub const MELEE_KEEP_REACH: f32 = 2.0;
pub const MELEE_VERTICAL_REACH: f32 = 1.0;
pub const MELEE_INTERVAL: i64 = 20;

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct Hostile;

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct BurnsInDaylight;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Target(pub Option<Entity>);

#[derive(Component, Clone, Copy, Debug)]
pub struct AttackDamage {
    pub easy: f32,
    pub normal: f32,
    pub hard: f32,
}

impl AttackDamage {
    pub fn for_difficulty(&self, difficulty: Difficulty) -> f32 {
        match difficulty {
            Difficulty::Peaceful => 0.0,
            Difficulty::Easy => self.easy,
            Difficulty::Normal => self.normal,
            Difficulty::Hard => self.hard,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TargetCandidate {
    pub entity: Entity,
    pub position: Vec3,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct MobAttackMessage {
    pub attacker: Entity,
    pub target: Entity,
    pub damage: f32,
}

fn horizontal(from: Vec3, to: Vec3) -> f32 {
    (to - from).with_y(0.0).length()
}

fn tracked(context: &GoalContext) -> Option<TargetCandidate> {
    if context.difficulty == Difficulty::Peaceful {
        return None;
    }
    let target = context.target?;
    context
        .candidates
        .iter()
        .find(|candidate| candidate.entity == target && (candidate.position - context.position).length() <= LOSE_RANGE)
        .copied()
}

fn in_melee_reach(context: &GoalContext, candidate: &TargetCandidate, reach: f32) -> bool {
    horizontal(context.position, candidate.position) <= reach && (candidate.position.y - context.position.y).abs() <= MELEE_VERTICAL_REACH
}

fn target_can_start(context: &mut GoalContext) -> bool {
    if context.tick < context.state.remaining {
        return false;
    }
    context.state.remaining = context.tick + TARGET_INTERVAL;
    context.difficulty != Difficulty::Peaceful && context.candidates.iter().any(|candidate| (candidate.position - context.position).length() <= FOLLOW_RANGE)
}

fn target_tick(context: &mut GoalContext) -> GoalStatus {
    let position = context.position;
    let nearest = context
        .candidates
        .iter()
        .filter(|candidate| (candidate.position - position).length() <= FOLLOW_RANGE)
        .min_by(|a, b| a.position.distance_squared(position).total_cmp(&b.position.distance_squared(position)));
    if let Some(nearest) = nearest {
        context.steer.set_target = Some(Some(nearest.entity));
    }
    GoalStatus::Finished
}

fn chase_can_start(context: &mut GoalContext) -> bool {
    tracked(context).is_some()
}

fn chase_tick(context: &mut GoalContext) -> GoalStatus {
    let Some(target) = tracked(context) else {
        context.steer.set_target = Some(None);
        return GoalStatus::Finished;
    };
    if horizontal(context.position, target.position) > CHASE_STOP_DISTANCE {
        context.steer.walk_to = Some(target.position);
        context.steer.walk_speed = Some(CHASE_SPEED);
    } else {
        context.steer.look_at = Some(target.position);
    }
    GoalStatus::Running
}

fn melee_can_start(context: &mut GoalContext) -> bool {
    tracked(context).is_some_and(|target| in_melee_reach(context, &target, MELEE_START_REACH))
}

fn melee_tick(context: &mut GoalContext) -> GoalStatus {
    let Some(target) = tracked(context).filter(|target| in_melee_reach(context, target, MELEE_KEEP_REACH)) else {
        return GoalStatus::Finished;
    };
    context.steer.look_at = Some(target.position);
    if context.state.remaining > 0 {
        context.state.remaining -= 1;
    }
    if context.state.remaining == 0 {
        context.steer.attack = true;
        context.state.remaining = MELEE_INTERVAL;
    }
    GoalStatus::Running
}

pub const MELEE_ATTACK: GoalDef = GoalDef {
    name: "melee_attack",
    priority: 0,
    cooldown: (0, 0),
    can_start: melee_can_start,
    start: no_start,
    tick: melee_tick,
    stop: no_start,
};

pub const CHASE_TARGET: GoalDef = GoalDef {
    name: "chase_target",
    priority: 1,
    cooldown: (0, 0),
    can_start: chase_can_start,
    start: no_start,
    tick: chase_tick,
    stop: clear_state,
};

pub const NEAREST_PLAYER_TARGET: GoalDef = GoalDef {
    name: "nearest_player_target",
    priority: 2,
    cooldown: (0, 0),
    can_start: target_can_start,
    start: no_start,
    tick: target_tick,
    stop: no_start,
};

type Attacker<'a> = (&'a ActorId, &'a Viewers);

#[allow(clippy::too_many_arguments)]
pub fn resolve_mob_attacks(
    mut attacks: MessageReader<MobAttackMessage>,
    items: Res<ItemRegistry>,
    mut ids: ResMut<DamageIds>,
    mut requests: MessageWriter<DamageRequest>,
    attackers: Query<Attacker, Without<Dead>>,
    victims: Query<Option<&PlayerInventory>, Without<Dead>>,
    mut sessions: Query<&mut Session>,
) {
    for attack in attacks.read() {
        let (Ok((actor, viewers)), Ok(inventory)) = (attackers.get(attack.attacker), victims.get(attack.target)) else {
            continue;
        };
        let mut damage = attack.damage;
        if let Some(inventory) = inventory {
            let (points, toughness) = armor_of(inventory, &items);
            damage = reduce_for_armor(damage, points, toughness);
        }
        requests.write(DamageRequest {
            id: ids.allocate(),
            entity: attack.target,
            amount: damage,
            source: DamageSource::Mob(attack.attacker),
        });
        let swing = BedrockProtocol::AnimatePacket(
            AnimatePacket {
                action: AnimatePacketAction::Swing,
                target_runtime_id: ActorRuntimeID(actor.runtime_id),
                data: 0.0,
                swing_source: None,
                hand: 0,
            }
            .into(),
        );
        send_to_viewers(viewers, &mut sessions, &swing);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::ai::{AiRng, Brain, BrainInput};
    use bevy_ecs::world::World;
    use glam::{IVec3, Vec2};

    fn open(_: IVec3) -> bool {
        false
    }

    fn candidates(world: &mut World, positions: &[Vec3]) -> Vec<TargetCandidate> {
        positions
            .iter()
            .map(|position| TargetCandidate {
                entity: world.spawn_empty().id(),
                position: *position,
            })
            .collect()
    }

    fn input<'a>(candidates: &'a [TargetCandidate], target: Option<Entity>, tick: i64, difficulty: Difficulty) -> BrainInput<'a> {
        BrainInput {
            position: Vec3::ZERO,
            rotation: Vec2::ZERO,
            tick,
            nearest_player: None,
            candidates,
            target,
            difficulty,
            solid: &open,
        }
    }

    const ZOMBIE: [GoalDef; 3] = [MELEE_ATTACK, CHASE_TARGET, NEAREST_PLAYER_TARGET];

    #[test]
    fn targeting_picks_the_nearest_player_within_follow_range() {
        let mut world = World::new();
        let players = candidates(&mut world, &[Vec3::new(10.0, 0.0, 0.0), Vec3::new(5.0, 0.0, 0.0), Vec3::new(30.0, 0.0, 0.0)]);
        let mut brain = Brain::default();
        let steer = brain.update(&ZOMBIE, &input(&players, None, 0, Difficulty::Normal), &mut AiRng::new(1));
        assert_eq!(steer.set_target, Some(Some(players[1].entity)));

        let far = candidates(&mut world, &[Vec3::new(17.0, 0.0, 0.0)]);
        let steer = Brain::default().update(&ZOMBIE, &input(&far, None, 0, Difficulty::Normal), &mut AiRng::new(1));
        assert_eq!(steer.set_target, None);
    }

    #[test]
    fn creative_and_spectators_are_not_candidates_so_nothing_is_targeted() {
        let steer = Brain::default().update(&ZOMBIE, &input(&[], None, 0, Difficulty::Normal), &mut AiRng::new(1));
        assert_eq!(steer.set_target, None);
    }

    #[test]
    fn the_target_is_kept_until_it_leaves_lose_range_or_disappears() {
        let mut world = World::new();
        let mut players = candidates(&mut world, &[Vec3::new(20.0, 0.0, 0.0)]);
        let entity = players[0].entity;
        let mut brain = Brain::default();
        let steer = brain.update(&ZOMBIE, &input(&players, Some(entity), 0, Difficulty::Normal), &mut AiRng::new(1));
        assert_eq!(steer.walk_to, Some(players[0].position));
        assert_eq!(steer.walk_speed, Some(CHASE_SPEED));

        players[0].position = Vec3::new(25.0, 0.0, 0.0);
        let steer = brain.update(&ZOMBIE, &input(&players, Some(entity), 1, Difficulty::Normal), &mut AiRng::new(1));
        assert_eq!(steer.set_target, Some(None));
        assert!(brain.active.is_none());

        let steer = Brain::default().update(&ZOMBIE, &input(&[], Some(entity), 0, Difficulty::Normal), &mut AiRng::new(1));
        assert_eq!(steer.walk_to, None);
    }

    #[test]
    fn peaceful_stops_targeting_and_chasing() {
        let mut world = World::new();
        let players = candidates(&mut world, &[Vec3::new(3.0, 0.0, 0.0)]);
        let steer = Brain::default().update(&ZOMBIE, &input(&players, None, 0, Difficulty::Peaceful), &mut AiRng::new(1));
        assert_eq!(steer.set_target, None);
        let steer = Brain::default().update(&ZOMBIE, &input(&players, Some(players[0].entity), 0, Difficulty::Peaceful), &mut AiRng::new(1));
        assert_eq!(steer.walk_to, None);
        assert!(!steer.attack);
    }

    #[test]
    fn chasing_walks_at_reach_distance_and_stops() {
        let mut world = World::new();
        let players = candidates(&mut world, &[Vec3::new(0.0, 0.0, 3.0)]);
        let mut brain = Brain::default();
        let steer = brain.update(&ZOMBIE, &input(&players, Some(players[0].entity), 0, Difficulty::Normal), &mut AiRng::new(1));
        assert!(steer.walk_to.is_some());

        let close = candidates(&mut world, &[Vec3::new(0.0, 0.0, 1.1)]);
        let steer = Brain::default().update(&[CHASE_TARGET], &input(&close, Some(close[0].entity), 0, Difficulty::Normal), &mut AiRng::new(1));
        assert!(steer.walk_to.is_none() && steer.look_at.is_some());
    }

    #[test]
    fn melee_attacks_every_twenty_ticks_while_in_reach() {
        let mut world = World::new();
        let players = candidates(&mut world, &[Vec3::new(0.0, 0.0, 1.0)]);
        let entity = players[0].entity;
        let mut brain = Brain::default();
        let attacks: Vec<i64> = (0..45)
            .filter(|tick| brain.update(&ZOMBIE, &input(&players, Some(entity), *tick, Difficulty::Normal), &mut AiRng::new(1)).attack)
            .collect();
        assert_eq!(attacks, vec![0, 20, 40]);
    }

    #[test]
    fn melee_needs_horizontal_and_vertical_reach() {
        let mut world = World::new();
        for (position, expected) in [
            (Vec3::new(1.4, 0.0, 0.0), true),
            (Vec3::new(1.6, 0.0, 0.0), false),
            (Vec3::new(0.0, 1.5, 0.5), false),
            (Vec3::new(0.0, -0.9, 0.5), true),
        ] {
            let players = candidates(&mut world, &[position]);
            let steer = Brain::default().update(&ZOMBIE, &input(&players, Some(players[0].entity), 0, Difficulty::Normal), &mut AiRng::new(1));
            assert_eq!(steer.attack, expected, "{position}");
        }
    }

    #[test]
    fn damage_scales_with_difficulty() {
        let zombie = AttackDamage { easy: 2.0, normal: 3.0, hard: 4.5 };
        assert_eq!(zombie.for_difficulty(Difficulty::Peaceful), 0.0);
        assert_eq!(zombie.for_difficulty(Difficulty::Easy), 2.0);
        assert_eq!(zombie.for_difficulty(Difficulty::Normal), 3.0);
        assert_eq!(zombie.for_difficulty(Difficulty::Hard), 4.5);
    }
}
