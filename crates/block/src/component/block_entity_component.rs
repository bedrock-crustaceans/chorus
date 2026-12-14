use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug)]
pub struct BlockEntityComponent {
    pub id: CowArc<'static, str>,
    pub movable: bool,
}

impl BlockEntityComponent {
    pub const fn new(id: &'static str) -> Self {
        Self {
            id: CowArc::Static(id),
            movable: false,
        }
    }

    pub const fn movable(id: &'static str) -> Self {
        Self {
            id: CowArc::Static(id),
            movable: true,
        }
    }
}

impl BlockEntityComponent {
    pub fn base_tag(&self, x: i32, y: i32, z: i32) -> nbtx::Compound {
        let mut tag = nbtx::Compound::new();
        tag.insert("id".into(), nbtx::Value::String(self.id.as_ref().into()));
        tag.insert("x".into(), nbtx::Value::Int(x));
        tag.insert("y".into(), nbtx::Value::Int(y));
        tag.insert("z".into(), nbtx::Value::Int(z));
        tag.insert("isMovable".into(), nbtx::Value::Byte(self.movable as i8));
        tag
    }
}

impl BlockComponent for BlockEntityComponent {}
