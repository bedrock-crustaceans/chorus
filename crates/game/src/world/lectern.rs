use crate::block::component::lectern_component::LecternComponent;
use crate::item::item_stack::ItemStack;
use crate::level::block_entity::Stored;
use crate::level::player_data::{item_from_nbt, item_to_nbt};
use crate::player::persistence::{item_stack, stored_item};
use crate::registry::block_registry::BlockRegistry;
use crate::registry::item_registry::ItemRegistry;
use bevy_ecs::prelude::{Component, Res};

const HAS_BOOK_KEY: &str = "hasBook";
const PAGE_KEY: &str = "page";
const TOTAL_PAGES_KEY: &str = "totalPages";
const BOOK_KEY: &str = "book";
const PAGES_KEY: &str = "pages";

#[derive(Component, Clone, Debug, PartialEq)]
pub struct Lectern {
    pub book: ItemStack,
    pub page: i32,
    pub total_pages: i32,
    original: Option<nbtx::Compound>,
}

pub fn page_count(book: &ItemStack) -> i32 {
    let Some(nbtx::Value::Compound(extra)) = book.data.as_ref().and_then(|data| data.extra.as_ref()) else {
        return 0;
    };
    match extra.get(PAGES_KEY.as_bytes()) {
        Some(nbtx::Value::List(pages)) => pages.len() as i32,
        _ => 0,
    }
}

impl Lectern {
    pub fn new(book: ItemStack) -> Self {
        Self {
            total_pages: page_count(&book),
            book,
            page: 0,
            original: None,
        }
    }

    pub fn has_page(&self, page: i32) -> bool {
        (0..self.total_pages).contains(&page)
    }

    pub fn turn_to(&mut self, page: i32) -> bool {
        if !self.has_page(page) || page == self.page {
            return false;
        }
        self.page = page;
        true
    }

    pub fn comparator_signal(&self) -> u8 {
        let spreads = self.total_pages >> 1;
        let fraction = if spreads <= 1 { 1.0 } else { self.page as f32 / (spreads - 1) as f32 };
        (fraction * 14.0) as u8 + 1
    }

    pub fn load(_: &LecternComponent, stored: &Stored, items: Res<ItemRegistry>) -> Option<Self> {
        if !matches!(stored.get(HAS_BOOK_KEY), Some(nbtx::Value::Byte(flag)) if *flag != 0) {
            return None;
        }
        let Some(nbtx::Value::Compound(tag)) = stored.get(BOOK_KEY) else {
            return None;
        };
        let book = item_stack(&item_from_nbt(tag)?, &items, &|tag| stored.resolve_block_tag(tag))?;
        let number = |key: &str| match stored.get(key) {
            Some(nbtx::Value::Int(value)) => *value,
            _ => 0,
        };
        Some(Self {
            book,
            page: number(PAGE_KEY),
            total_pages: number(TOTAL_PAGES_KEY),
            original: Some(tag.clone()),
        })
    }

    pub fn save(&self, tag: &mut nbtx::Compound, (items, blocks): (Res<ItemRegistry>, Res<BlockRegistry>)) {
        let saved = match &self.original {
            Some(original) => Some(original.clone()),
            None => stored_item(&self.book, &items, &blocks).map(|item| item_to_nbt(&item)),
        };
        let Some(saved) = saved else { return };
        tag.insert(HAS_BOOK_KEY.into(), nbtx::Value::Byte(1));
        tag.insert(PAGE_KEY.into(), nbtx::Value::Int(self.page));
        tag.insert(TOTAL_PAGES_KEY.into(), nbtx::Value::Int(self.total_pages));
        tag.insert(BOOK_KEY.into(), nbtx::Value::Compound(saved));
    }
}
