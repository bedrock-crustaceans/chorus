use std::sync::Arc;

use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug)]
pub struct TagsComponent {
    pub tags: CowArc<'static, [CowArc<'static, str>]>,
}

impl BlockComponent for TagsComponent {}

impl TagsComponent {
    pub const fn new(tags: &'static [CowArc<'static, str>]) -> Self {
        Self { tags: CowArc::Static(tags) }
    }

    pub fn owned(tags: impl IntoIterator<Item = impl AsRef<str>>) -> Self {
        Self {
            tags: CowArc::Owned(tags.into_iter().map(|tag| CowArc::Owned(Arc::from(tag.as_ref()))).collect::<Vec<_>>().into()),
        }
    }

    pub fn has(&self, tag: &str) -> bool {
        self.tags.iter().any(|own| own.as_ref() == tag)
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.tags.iter().map(|tag| tag.as_ref())
    }
}
