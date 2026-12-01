use crate::component::block_component::BlockComponent;

#[derive(Clone, Copy, Debug)]
pub struct BucketComponent {
    pub empty_item: &'static str,
    pub full_item: &'static str,
    pub fill_sound: &'static str,
    pub empty_sound: &'static str,
    pub evaporates: bool,
}

impl BlockComponent for BucketComponent {}
