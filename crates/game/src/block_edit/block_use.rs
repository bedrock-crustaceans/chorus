use crate::block::BlockId;
use crate::block_edit::{BlockActionKind, BlockEditRejected, RejectReason};
use crate::chat::PlayerTextRequest;
use crate::inventory::block_window::BlockWindowRequest;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::world::bed::SleepRequest;
use bevy_ecs::message::Message;
use bevy_ecs::prelude::{Entity, EntityEvent, World};
use bevy_ecs::system::Command;
use glam::{IVec3, Vec3};

#[derive(Message, Clone, Copy, Debug, PartialEq)]
pub struct BlockUsed {
    pub entity: Entity,
    pub dimension: DimensionId,
    pub position: IVec3,
    pub face: i32,
    pub click_position: Vec3,
}

#[derive(EntityEvent, Clone, Debug)]
pub struct BlockInteractAttempt {
    #[event_target]
    pub entity: Entity,
    pub dimension: DimensionId,
    pub position: IVec3,
    pub face: i32,
    pub block: BlockId,
    pub item: ItemStack,
    pub click_position: Vec3,
    cancelled: Option<Option<String>>,
}

crate::request::attempt!(BlockInteractAttempt);

impl BlockInteractAttempt {
    pub fn new(entity: Entity, dimension: DimensionId, position: IVec3, face: i32, block: BlockId, item: ItemStack) -> Self {
        Self {
            entity,
            dimension,
            position,
            face,
            block,
            item,
            click_position: Vec3::ZERO,
            cancelled: None,
        }
    }

    pub fn clicking(mut self, click_position: Vec3) -> Self {
        self.click_position = click_position;
        self
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Interaction {
    Window(BlockWindowRequest),
    Sleep(SleepRequest),
    Use(BlockUsed),
}

pub(crate) fn interact_command(mut attempt: BlockInteractAttempt, interaction: Interaction, predicted: bool) -> impl Command {
    move |world: &mut World| {
        world.trigger_ref(&mut attempt);
        let Some(reason) = attempt.cancelled else {
            match interaction {
                Interaction::Window(request) => {
                    world.write_message(request);
                }
                Interaction::Sleep(request) => {
                    world.write_message(request);
                }
                Interaction::Use(used) => {
                    world.write_message(used);
                }
            }
            return;
        };
        world.write_message(BlockEditRejected {
            entity: attempt.entity,
            position: attempt.position,
            target: attempt.position,
            kind: BlockActionKind::Place,
            reason: RejectReason::Vetoed,
            predicted,
        });
        if let Some(text) = reason {
            world.write_message(PlayerTextRequest { entity: attempt.entity, text });
        }
    }
}
