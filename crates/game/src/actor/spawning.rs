use crate::actor::ai::AiRng;
use crate::actor::fire::SetOnFireRequest;
use crate::actor::hostile::{BurnsInDaylight, Hostile};
use crate::actor::physics::BlockCollision;
use crate::actor::query::ActorView;
use crate::actor::ticking::{Persistent, Ticking};
use crate::actor::viewers::Despawn;
use crate::block::BlockId;
use crate::entity::components::transform::Transform;
use crate::level::world_state::{Difficulty, WorldState};
use crate::level::{DimensionId, Level};
use crate::network::session::Session;
use crate::player::Player;
use crate::player::chunk_view::ChunkView;
use crate::player::gamemode::Gamemode;
use crate::player::health::Dead;
use crate::registry::block_registry::BlockRegistry;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{Commands, Entity, Local, Query, Res, ResMut, Resource, With, Without};
use glam::IVec3;
use glam::Vec3;
use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    Air,
    Water,
    Lava,
    Solid,
    Grass,
    Other,
    Unloaded,
}

impl Cell {
    pub fn supports(self) -> bool {
        matches!(self, Self::Solid | Self::Grass)
    }
}

pub type Probe<'a> = &'a dyn Fn(IVec3) -> Cell;

pub struct Terrain<'a> {
    pub level: &'a Level,
    pub blocks: &'a BlockRegistry,
    pub dimension: DimensionId,
    pub air: Option<BlockId>,
    cache: RefCell<HashMap<BlockId, Cell>>,
}

impl<'a> Terrain<'a> {
    pub fn new(level: &'a Level, blocks: &'a BlockRegistry, dimension: DimensionId, air: Option<BlockId>) -> Self {
        Self {
            level,
            blocks,
            dimension,
            air,
            cache: RefCell::new(HashMap::new()),
        }
    }

    pub fn cell(&self, position: IVec3) -> Cell {
        let Some(id) = self.level.get_block(self.dimension, position.into(), 0) else {
            return Cell::Unloaded;
        };
        if Some(id) == self.air {
            return Cell::Air;
        }
        if let Some(&cell) = self.cache.borrow().get(&id) {
            return cell;
        }
        let cell = self.classify(id, position);
        self.cache.borrow_mut().insert(id, cell);
        cell
    }

    fn classify(&self, id: BlockId, position: IVec3) -> Cell {
        let identifier = self.blocks.get_permutation(id).map(|permutation| permutation.get_identifier()).unwrap_or_default();
        if identifier.ends_with("water") {
            return Cell::Water;
        }
        if identifier.ends_with("lava") {
            return Cell::Lava;
        }
        if identifier == "minecraft:grass_block" {
            return Cell::Grass;
        }
        if identifier.contains("leaves") {
            return Cell::Other;
        }
        let collision = BlockCollision {
            level: self.level,
            blocks: self.blocks,
            dimension: self.dimension,
            air: self.air,
            moving: None,
        };
        match collision.collision_box(position) {
            Some((min, max)) if max.y - min.y >= 0.99 => Cell::Solid,
            _ => Cell::Other,
        }
    }
}

pub const OVERWORLD: DimensionId = DimensionId(0);

pub const NIGHT_START: i64 = 12600;

pub const NIGHT_END: i64 = 23400;

pub const DESPAWN_INTERVAL: i64 = 20;

pub const DESPAWN_INSTANT_DISTANCE: f32 = 128.0;

pub const DESPAWN_IDLE_DISTANCE: f32 = 32.0;

pub const DESPAWN_IDLE_CHANCE: f32 = 1.0 / 40.0;

pub const BURN_INTERVAL: i64 = 20;

pub const BURN_TICKS: u32 = 160;

pub const SKY_SCAN_HEIGHT: i32 = 128;

#[derive(Resource, Clone, Debug, Default)]
pub struct SpawnRng(pub AiRng);

#[derive(Resource, Default)]
pub struct PassiveSpawned(pub HashSet<(DimensionId, (i32, i32))>);

pub fn is_night(time: i64) -> bool {
    (NIGHT_START..NIGHT_END).contains(&time.rem_euclid(24000))
}

pub fn sky_open(probe: Probe, from: IVec3, height: i32) -> bool {
    for y in from.y..from.y + height {
        match probe(IVec3::new(from.x, y, from.z)) {
            Cell::Air => {}
            Cell::Unloaded => return true,
            _ => return false,
        }
    }
    true
}

pub fn should_despawn(nearest_player: f32, rng: &mut AiRng) -> bool {
    nearest_player > DESPAWN_INSTANT_DISTANCE || (nearest_player > DESPAWN_IDLE_DISTANCE && rng.chance(DESPAWN_IDLE_CHANCE))
}

pub type Observer = (&'static ChunkView, ActorView, &'static Gamemode);

pub type ObserverFilter = (With<Player>, With<Session>, Without<Dead>);

pub fn observers(views: &Query<Observer, ObserverFilter>) -> Vec<(DimensionId, Vec3, (i32, i32))> {
    views
        .iter()
        .filter(|(_, _, gamemode)| gamemode.visible())
        .filter_map(|(view, actor, _)| Some((view.dimension(), actor.feet(), view.center?)))
        .collect()
}

pub fn advance(clock: &mut i64, interval: i64) -> bool {
    let due = *clock % interval == 0;
    *clock += 1;
    due
}

pub fn despawn_distant_hostiles(
    mut clock: Local<i64>,
    mut rng: ResMut<SpawnRng>,
    world_state: Res<WorldState>,
    views: Query<Observer, ObserverFilter>,
    hostiles: Query<(Entity, &Transform, &DimensionId), Removable>,
    mut commands: Commands,
) {
    if !advance(&mut clock, DESPAWN_INTERVAL) {
        return;
    }
    if world_state.difficulty == Difficulty::Peaceful {
        for (entity, ..) in &hostiles {
            commands.entity(entity).insert(Despawn);
        }
        return;
    }
    let players = observers(&views);
    for (entity, transform, dimension) in &hostiles {
        let nearest = players
            .iter()
            .filter(|(player_dimension, ..)| *player_dimension == *dimension)
            .map(|(_, position, _)| position.distance(transform.position))
            .min_by(f32::total_cmp);
        if nearest.is_some_and(|distance| should_despawn(distance, &mut rng.0)) {
            commands.entity(entity).insert(Despawn);
        }
    }
}

pub type Removable = (With<Hostile>, Without<Dead>, Without<Despawn>, Without<Persistent>);

pub type Burner = (Entity, &'static Transform, &'static DimensionId);

pub fn burn_in_daylight(
    mut clock: Local<i64>,
    world_state: Res<WorldState>,
    level: Option<Res<Level>>,
    blocks: Res<BlockRegistry>,
    mut ignitions: MessageWriter<SetOnFireRequest>,
    burners: Query<Burner, (With<BurnsInDaylight>, Without<Dead>, With<Ticking>)>,
) {
    if !advance(&mut clock, BURN_INTERVAL) {
        return;
    }
    let Some(level) = level else { return };
    let daytime = !is_night(world_state.time) && !world_state.weather.is_raining();
    let air = Some(blocks.air());
    let mut terrains: HashMap<i32, Terrain> = HashMap::new();
    for (entity, transform, dimension) in &burners {
        let feet = transform.position.floor().as_ivec3();
        let terrain = terrains.entry(dimension.0).or_insert_with(|| Terrain::new(&level, &blocks, *dimension, air));
        let probe = |position: IVec3| terrain.cell(position);
        if probe(feet) == Cell::Unloaded {
            continue;
        }
        let sunlit = daytime && *dimension == OVERWORLD && sky_open(&probe, feet + IVec3::new(0, 2, 0), SKY_SCAN_HEIGHT);
        if sunlit && probe(feet) != Cell::Water {
            ignitions.write(SetOnFireRequest { entity, ticks: BURN_TICKS });
        }
    }
}
