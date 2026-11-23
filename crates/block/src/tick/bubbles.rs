use super::{Fluids, TickBehavior, TickContext};

#[derive(Debug)]
pub struct BubbleColumnTick {
    pub column: &'static str,
}

impl TickBehavior for BubbleColumnTick {
    fn tick(&self, context: &mut TickContext) {
        let pos = context.pos;
        let mut fluids = Fluids::new(&mut *context.world, context.dimension);
        let column = fluids.resolve(self.column);
        fluids.start_bubble_column(pos, column);
    }

    fn updates_neighbours(&self) -> bool {
        false
    }

    fn persists(&self) -> bool {
        true
    }
}
