use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug)]
pub struct InteractableComponent {
    pub items: &'static [&'static str],
}

impl InteractableComponent {
    pub const fn always() -> Self {
        Self { items: &[] }
    }

    pub const fn with_items(items: &'static [&'static str]) -> Self {
        Self { items }
    }

    pub fn responds_to(&self, held: Option<&str>) -> bool {
        self.items.is_empty() || held.is_some_and(|held| self.items.contains(&held))
    }

    pub fn needs_item(&self) -> bool {
        !self.items.is_empty()
    }
}

impl BlockComponent for InteractableComponent {}
