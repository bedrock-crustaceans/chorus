use crate::component::block_component::BlockComponent;
use atomicow::CowArc;

#[derive(Clone, Debug)]
pub struct BucketComponent {
    pub empty_item: CowArc<'static, str>,
    pub full_item: CowArc<'static, str>,
    pub fill_sound: CowArc<'static, str>,
    pub empty_sound: CowArc<'static, str>,
    pub evaporates: bool,
    pub keeps_enclosed_source: bool,
}

impl BucketComponent {
    pub const fn new(empty_item: &'static str, full_item: &'static str, fill_sound: &'static str, empty_sound: &'static str, evaporates: bool, keeps_enclosed_source: bool) -> Self {
        Self {
            empty_item: CowArc::Static(empty_item),
            full_item: CowArc::Static(full_item),
            fill_sound: CowArc::Static(fill_sound),
            empty_sound: CowArc::Static(empty_sound),
            evaporates,
            keeps_enclosed_source,
        }
    }
}

impl BlockComponent for BucketComponent {}
