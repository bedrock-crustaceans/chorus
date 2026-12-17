use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FeedsBubbleColumn {
    pub column: &'static str,
}

impl BlockComponent for FeedsBubbleColumn {}
