#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DimensionInfo {
    pub id: i32,
    pub min_y: i32,
    pub height: i32,
    pub ultrawarm: bool,
}

impl DimensionInfo {
    pub const fn new(id: i32, min_y: i32, height: i32) -> Self {
        Self { id, min_y, height, ultrawarm: false }
    }

    pub const fn ultrawarm(mut self, ultrawarm: bool) -> Self {
        self.ultrawarm = ultrawarm;
        self
    }

    pub const fn max_y(&self) -> i32 {
        self.min_y + self.height - 1
    }
}
