use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnDrag {
    Down,
    Up,
    Inherited,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeedsBubbleColumn {
    pub column: CowArc<'static, str>,
    pub drag: ColumnDrag,
}

impl BlockComponent for FeedsBubbleColumn {}
