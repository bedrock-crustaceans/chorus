use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColumnDrag {
    Down,
    Up,
    Inherited,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeedsBubbleColumn {
    pub column: &'static str,
    pub drag: ColumnDrag,
}

impl BlockComponent for FeedsBubbleColumn {}
