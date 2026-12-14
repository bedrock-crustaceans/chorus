use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug)]
pub struct MineableComponent {
    pub hardness: f32,
    pub item_specific_hardness: CowArc<'static, [(CowArc<'static, str>, f32)]>,
}

impl BlockComponent for MineableComponent {}

impl MineableComponent {
    pub const fn hardness(hardness: f32) -> Self {
        Self {
            hardness,
            item_specific_hardness: CowArc::Static(&[]),
        }
    }
}
