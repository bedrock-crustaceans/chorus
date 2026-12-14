use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct WindowKind(pub CowArc<'static, str>);

impl WindowKind {
    pub const fn new(id: &'static str) -> Self {
        Self(CowArc::Static(id))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpeningSounds {
    pub open: CowArc<'static, str>,
    pub close: CowArc<'static, str>,
}

impl OpeningSounds {
    pub const fn new(open: &'static str, close: &'static str) -> Self {
        Self {
            open: CowArc::Static(open),
            close: CowArc::Static(close),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpeningFeedback {
    Lid(OpeningSounds),
    OpenBit(OpeningSounds),
}

impl OpeningFeedback {
    pub fn sounds(&self) -> &OpeningSounds {
        match self {
            Self::Lid(sounds) | Self::OpenBit(sounds) => sounds,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowComponent {
    pub window: WindowKind,
    pub opening: Option<OpeningFeedback>,
}

impl BlockComponent for WindowComponent {}
