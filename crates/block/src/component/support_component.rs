use std::sync::Arc;

use crate::component::block_component::BlockComponent;
use atomicow::CowArc;
use chorus_core::math::enums::block_face::BlockFace;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SupportFace {
    Inner,
    Outer,
    All,
}

impl SupportFace {
    pub fn holds(self, need: SupportFace) -> bool {
        self == SupportFace::All || self == need
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct SupportKind(CowArc<'static, str>);

impl SupportKind {
    pub const fn new(id: &'static str) -> Self {
        Self(CowArc::Static(id))
    }

    pub fn owned(id: impl AsRef<str>) -> Self {
        Self(CowArc::Owned(Arc::from(id.as_ref())))
    }

    pub fn id(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupportFaces(pub [Option<SupportFace>; 6]);

impl SupportFaces {
    pub const NONE: Self = Self([None; 6]);
    pub const ALL: Self = Self([Some(SupportFace::All); 6]);
    pub const TOP: Self = Self::NONE.with(BlockFace::Up, SupportFace::All);
    pub const BOTTOM: Self = Self::NONE.with(BlockFace::Down, SupportFace::All);
    pub const POST: Self = Self::NONE.with(BlockFace::Down, SupportFace::Inner).with(BlockFace::Up, SupportFace::Inner);

    pub const fn with(mut self, face: BlockFace, support: SupportFace) -> Self {
        self.0[face as usize] = Some(support);
        self
    }

    pub fn face(&self, face: BlockFace) -> Option<SupportFace> {
        self.0[face as usize]
    }

    pub fn holds(&self, face: BlockFace, need: SupportFace) -> bool {
        self.face(face).is_some_and(|own| own.holds(need))
    }
}

#[derive(Clone, Debug)]
pub struct SupportComponent {
    pub faces: SupportFaces,
    pub accepts: CowArc<'static, [SupportKind]>,
    pub rejects: CowArc<'static, [SupportKind]>,
}

impl BlockComponent for SupportComponent {}

impl SupportComponent {
    pub const NONE: Self = Self::of(SupportFaces::NONE);
    pub const ALL: Self = Self::of(SupportFaces::ALL);
    pub const TOP: Self = Self::of(SupportFaces::TOP);
    pub const BOTTOM: Self = Self::of(SupportFaces::BOTTOM);
    pub const POST: Self = Self::of(SupportFaces::POST);

    pub const fn of(faces: SupportFaces) -> Self {
        Self::new(faces, &[], &[])
    }

    pub const fn new(faces: SupportFaces, accepts: &'static [SupportKind], rejects: &'static [SupportKind]) -> Self {
        Self {
            faces,
            accepts: CowArc::Static(accepts),
            rejects: CowArc::Static(rejects),
        }
    }

    pub const fn with(mut self, face: BlockFace, support: SupportFace) -> Self {
        self.faces = self.faces.with(face, support);
        self
    }

    pub fn face(&self, face: BlockFace) -> Option<SupportFace> {
        self.faces.face(face)
    }

    pub fn holds(&self, face: BlockFace, need: SupportFace) -> bool {
        self.faces.holds(face, need)
    }

    pub fn accepts(&self, kind: &SupportKind) -> bool {
        self.accepts.contains(kind)
    }

    pub fn rejects(&self, kind: &SupportKind) -> bool {
        self.rejects.contains(kind)
    }
}
