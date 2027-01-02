use crate::component::block_component::BlockComponent;
use crate::state::block_state::BlockState;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StackingComponent {
    Counted { state: CowArc<'static, str>, values: CowArc<'static, [BlockState]> },
    Doubled { block: CowArc<'static, str> },
    Faces,
}

impl StackingComponent {
    pub const fn counted(state: &'static str, values: &'static [BlockState]) -> Self {
        Self::Counted {
            state: CowArc::Static(state),
            values: CowArc::Static(values),
        }
    }

    pub const fn doubled(block: &'static str) -> Self {
        Self::Doubled { block: CowArc::Static(block) }
    }
}

impl BlockComponent for StackingComponent {}
