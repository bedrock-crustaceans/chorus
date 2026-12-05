use crate::block::BlockId;
use crate::block::component::explosive_component::ExplosiveComponent;
use crate::block::component::interactable_component::InteractableComponent;
use crate::block::component::mineable_component::MineableComponent;
use crate::block::tick::liquid_of;
use crate::level::DimensionId;
use crate::level::level::Level;
use crate::registry::block_registry::BlockRegistry;
use bevy_ecs::message::Message;
use bevy_ecs::prelude::Component as EcsComponent;
use glam::{IVec3, Vec3};
use rustc_hash::FxHashSet;

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct Ignition {
    pub dimension: DimensionId,
    pub position: IVec3,
    pub explosive: ExplosiveComponent,
}

pub fn explosive(blocks: &BlockRegistry, block: BlockId) -> Option<ExplosiveComponent> {
    blocks.component::<ExplosiveComponent>(block).copied()
}

pub fn explosive_item(blocks: &BlockRegistry, item: &str) -> Option<ExplosiveComponent> {
    explosive(blocks, blocks.block_for_item(item)?)
}

pub fn ignites(blocks: &BlockRegistry, block: BlockId, item: &str) -> bool {
    blocks.component::<InteractableComponent>(block).is_some_and(|interactable| interactable.items.contains(&item))
}

#[derive(EcsComponent, Clone, Copy, Debug)]
pub struct PrimedTnt {
    pub fuse: u32,
    pub radius: f32,
}

pub fn reached_blocks(level: &Level, blocks: &BlockRegistry, air: BlockId, dimension: DimensionId, center: Vec3, radius: f32) -> Vec<IVec3> {
    let mut reached: FxHashSet<IVec3> = FxHashSet::default();
    let last = RAY_GRID - 1;
    for x in 0..RAY_GRID {
        for y in 0..RAY_GRID {
            for z in 0..RAY_GRID {
                if x != 0 && x != last && y != 0 && y != last && z != 0 && z != last {
                    continue;
                }
                let direction = (Vec3::new(x as f32, y as f32, z as f32) / last as f32 * 2.0 - Vec3::ONE).normalize();
                let mut intensity = radius * (0.7 + rand::random::<f32>() * 0.6);
                let mut point = center;
                while intensity > 0.0 {
                    let cell = point.floor().as_ivec3();
                    let Some(block) = level.get_block(dimension, cell.into(), 0) else {
                        break;
                    };
                    let liquid = is_liquid(blocks, block);
                    let strength = resistance(blocks, block, liquid);
                    if block != air {
                        intensity -= (strength + RAY_STEP) * RAY_STEP;
                        if intensity > 0.0 && !liquid {
                            reached.insert(cell);
                        }
                    }
                    intensity -= AIR_DECAY;
                    point += direction * RAY_STEP;
                }
            }
        }
    }
    reached.into_iter().collect()
}

const RAY_GRID: i32 = 16;

pub const RAY_STEP: f32 = 0.3;

const AIR_DECAY: f32 = 0.225;

fn resistance(blocks: &BlockRegistry, block: BlockId, liquid: bool) -> f32 {
    if liquid {
        return LIQUID_RESISTANCE;
    }
    match blocks.component::<MineableComponent>(block) {
        Some(mineable) if mineable.hardness < 0.0 => f32::INFINITY,
        Some(mineable) => mineable.hardness * RESISTANCE_PER_HARDNESS,
        None => 0.0,
    }
}

pub fn is_liquid(blocks: &BlockRegistry, block: BlockId) -> bool {
    liquid_of(blocks, block).is_some()
}

const RESISTANCE_PER_HARDNESS: f32 = 5.0;

const LIQUID_RESISTANCE: f32 = 100.0;
