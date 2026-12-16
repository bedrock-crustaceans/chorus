use crate::block::component::allows_runes_component::AllowsRunesComponent;
use crate::block::component::block_component::BlockComponent;
use crate::block::component::bookshelf_component::BookshelfComponent;
use crate::level::DimensionAccess;
use crate::level::DimensionId;
use crate::registry::block_registry::BlockRegistry;
use glam::IVec3;

const RING: [i32; 3] = [-1, 0, 1];

pub trait RuneView {
    fn allows_runes(&self, position: IVec3) -> bool;

    fn is_bookshelf(&self, position: IVec3) -> bool;
}

pub struct LevelRunes<'a> {
    pub level: &'a dyn DimensionAccess,
    pub blocks: &'a BlockRegistry,
    pub dimension: DimensionId,
}

impl LevelRunes<'_> {
    fn has_component<C: BlockComponent>(&self, position: IVec3) -> bool {
        self.level
            .get_block(self.dimension, position.into(), 0)
            .is_some_and(|block| self.blocks.component::<C>(block).is_some())
    }
}

impl RuneView for LevelRunes<'_> {
    fn allows_runes(&self, position: IVec3) -> bool {
        self.has_component::<AllowsRunesComponent>(position)
    }

    fn is_bookshelf(&self, position: IVec3) -> bool {
        self.has_component::<BookshelfComponent>(position)
    }
}

pub fn shelf_count(view: &impl RuneView, table: IVec3) -> u32 {
    let mut shelves = 0;
    for dz in RING {
        for dx in RING {
            if dx == 0 && dz == 0 || !open_column(view, table, IVec3::new(dx, 0, dz)) {
                continue;
            }
            shelves += shelves_in_column(view, table, IVec3::new(2 * dx, 0, 2 * dz));
            if dx != 0 && dz != 0 {
                shelves += shelves_in_column(view, table, IVec3::new(2 * dx, 0, dz));
                shelves += shelves_in_column(view, table, IVec3::new(dx, 0, 2 * dz));
            }
        }
    }
    shelves
}

fn open_column(view: &impl RuneView, table: IVec3, offset: IVec3) -> bool {
    [IVec3::ZERO, IVec3::Y].iter().all(|height| view.allows_runes(table + offset + *height))
}

fn shelves_in_column(view: &impl RuneView, table: IVec3, offset: IVec3) -> u32 {
    [IVec3::ZERO, IVec3::Y].iter().filter(|height| view.is_bookshelf(table + offset + **height)).count() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const TABLE: IVec3 = IVec3::new(10, 64, 10);

    struct Room {
        blocked: HashSet<IVec3>,
        shelves: HashSet<IVec3>,
    }

    impl RuneView for Room {
        fn allows_runes(&self, position: IVec3) -> bool {
            !self.blocked.contains(&position) && !self.shelves.contains(&position)
        }

        fn is_bookshelf(&self, position: IVec3) -> bool {
            self.shelves.contains(&position)
        }
    }

    fn room(shelves: impl IntoIterator<Item = IVec3>) -> Room {
        Room {
            blocked: HashSet::new(),
            shelves: shelves.into_iter().collect(),
        }
    }

    fn column(offset: IVec3) -> [IVec3; 2] {
        [TABLE + offset, TABLE + offset + IVec3::Y]
    }

    fn full_ring() -> Vec<IVec3> {
        let mut shelves = Vec::new();
        for dz in RING {
            for dx in RING {
                if dx == 0 && dz == 0 {
                    continue;
                }
                shelves.extend(column(IVec3::new(2 * dx, 0, 2 * dz)));
                if dx != 0 && dz != 0 {
                    shelves.extend(column(IVec3::new(2 * dx, 0, dz)));
                    shelves.extend(column(IVec3::new(dx, 0, 2 * dz)));
                }
            }
        }
        shelves
    }

    #[test]
    fn an_empty_room_has_no_shelves() {
        assert_eq!(shelf_count(&room([]), TABLE), 0);
    }

    #[test]
    fn a_shelf_two_blocks_away_counts_once_per_height() {
        assert_eq!(shelf_count(&room(column(IVec3::new(2, 0, 0))), TABLE), 2);
        assert_eq!(shelf_count(&room([TABLE + IVec3::new(0, 1, -2)]), TABLE), 1);
    }

    #[test]
    fn shelves_off_the_two_block_lines_do_not_count() {
        assert_eq!(shelf_count(&room(column(IVec3::new(2, 0, 3))), TABLE), 0);
        assert_eq!(shelf_count(&room(column(IVec3::new(3, 0, 0))), TABLE), 0);
        assert_eq!(shelf_count(&room(column(IVec3::new(0, 0, 3))), TABLE), 0);
    }

    #[test]
    fn corner_columns_also_count_the_two_pockets_beside_them() {
        let corner = [IVec3::new(2, 0, 2), IVec3::new(2, 0, 1), IVec3::new(1, 0, 2)];
        let shelves = corner.iter().flat_map(|offset| column(*offset));
        assert_eq!(shelf_count(&room(shelves), TABLE), 6);
    }

    #[test]
    fn a_blocked_ring_tile_cuts_off_the_shelves_behind_it() {
        let mut room = room(column(IVec3::new(2, 0, 0)));
        room.blocked.insert(TABLE + IVec3::new(1, 1, 0));
        assert_eq!(shelf_count(&room, TABLE), 0);
        room.blocked.clear();
        room.blocked.insert(TABLE + IVec3::new(1, 0, 0));
        assert_eq!(shelf_count(&room, TABLE), 0);
    }

    #[test]
    fn a_blocked_edge_tile_leaves_the_rest_of_the_ring_alone() {
        let mut shelves = column(IVec3::new(2, 0, 0)).to_vec();
        shelves.extend(column(IVec3::new(-2, 0, 0)));
        let mut room = room(shelves);
        room.blocked.insert(TABLE + IVec3::new(1, 0, 0));
        assert_eq!(shelf_count(&room, TABLE), 2);
    }

    #[test]
    fn a_shelf_standing_on_a_ring_tile_blocks_it_without_counting() {
        assert_eq!(shelf_count(&room(column(IVec3::new(1, 0, 0))), TABLE), 0);
    }

    #[test]
    fn a_full_ring_counts_every_shelf_position() {
        assert_eq!(shelf_count(&room(full_ring()), TABLE), 32);
    }
}
