use crate::component::block_component::BlockComponent;
use crate::component::connection_component::ConnectionId;
use atomicow::CowArc;
use chorus_core::math::enums::block_face::BlockFace;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Accepts {
    All,
    Only(CowArc<'static, [ConnectionId]>),
    None,
}

impl Accepts {
    pub const fn only(ids: &'static [ConnectionId]) -> Self {
        Accepts::Only(CowArc::Static(ids))
    }

    pub fn contains(&self, id: &ConnectionId) -> bool {
        match self {
            Accepts::All => true,
            Accepts::Only(ids) => ids.contains(id),
            Accepts::None => false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConnectionFaces(u8);

impl ConnectionFaces {
    pub const NONE: Self = Self(0);
    pub const ALL: Self = Self(0b11_1111);
    pub const HORIZONTAL: Self = Self::NONE.with(BlockFace::North).with(BlockFace::South).with(BlockFace::West).with(BlockFace::East);

    pub const fn with(self, face: BlockFace) -> Self {
        Self(self.0 | 1 << face as u8)
    }

    pub const fn contains(self, face: BlockFace) -> bool {
        self.0 >> face as u8 & 1 == 1
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectionRuleComponent {
    pub accepts: Accepts,
    pub faces: ConnectionFaces,
}

impl ConnectionRuleComponent {
    pub const fn new(accepts: Accepts, faces: ConnectionFaces) -> Self {
        Self { accepts, faces }
    }

    pub fn can_connect(&self, face: BlockFace, id: &ConnectionId) -> bool {
        self.faces.contains(face) && self.accepts.contains(id)
    }
}

impl BlockComponent for ConnectionRuleComponent {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_accepts_only_its_connectors_on_its_faces() {
        let rule = ConnectionRuleComponent::new(Accepts::only(&[ConnectionId::FENCE]), ConnectionFaces::NONE.with(BlockFace::East));
        assert!(rule.can_connect(BlockFace::East, &ConnectionId::FENCE));
        assert!(!rule.can_connect(BlockFace::West, &ConnectionId::FENCE));
        assert!(!rule.can_connect(BlockFace::East, &ConnectionId::THIN_FENCE));
    }

    #[test]
    fn all_accepts_every_kind_and_none_accepts_nothing() {
        assert!(Accepts::All.contains(&ConnectionId::WALL));
        assert!(Accepts::All.contains(&ConnectionId::TRIP_WIRE));
        assert!(!Accepts::None.contains(&ConnectionId::FENCE));
    }
}
