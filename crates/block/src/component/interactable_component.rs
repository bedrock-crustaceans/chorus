use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug)]
pub struct InteractableComponent {
    pub items: CowArc<'static, [CowArc<'static, str>]>,
    pub yields_to: Option<CowArc<'static, str>>,
}

impl InteractableComponent {
    pub const fn always() -> Self {
        Self {
            items: CowArc::Static(&[]),
            yields_to: None,
        }
    }

    pub const fn with_items(items: &'static [CowArc<'static, str>]) -> Self {
        Self {
            items: CowArc::Static(items),
            yields_to: None,
        }
    }

    pub const fn yielding_to(item_tag: &'static str) -> Self {
        Self {
            items: CowArc::Static(&[]),
            yields_to: Some(CowArc::Static(item_tag)),
        }
    }

    pub fn responds_to(&self, held: Option<&str>) -> bool {
        self.items.is_empty() || held.is_some_and(|held| self.items.iter().any(|item| item.as_ref() == held))
    }

    pub fn needs_item(&self) -> bool {
        !self.items.is_empty()
    }
}

impl BlockComponent for InteractableComponent {}
