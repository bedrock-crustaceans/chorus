use super::requests::{InventoryOutcome, InventoryRequest, InventoryRequested, InventoryResolved};
use super::stack_request::StackAction;
use crate::chat::PlayerTextRequest;
use crate::inventory::block_window::BlockWindow;
use crate::inventory::window::{current_window, window_behavior};
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use bevy_ecs::message::{MessageCursor, Messages};
use bevy_ecs::prelude::{Entity, EntityEvent, Local, World};
use glam::IVec3;
use tracing::debug;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CraftStation {
    InventoryGrid,
    CraftingTable { dimension: DimensionId, position: IVec3 },
}

#[derive(EntityEvent, Clone, Debug)]
pub struct CraftAttempt {
    #[event_target]
    pub entity: Entity,
    pub recipe_network_id: u32,
    pub times: u16,
    pub output: ItemStack,
    pub station: CraftStation,
    cancelled: Option<Option<String>>,
}

crate::request::attempt!(CraftAttempt);

impl CraftAttempt {
    pub fn new(entity: Entity, recipe_network_id: u32, times: u16, output: ItemStack, station: CraftStation) -> Self {
        Self {
            entity,
            recipe_network_id,
            times,
            output,
            station,
            cancelled: None,
        }
    }
}

fn recipe_crafts(request: &InventoryRequest) -> impl Iterator<Item = (u32, u16, ItemStack)> + '_ {
    let actions: &[StackAction] = match request {
        InventoryRequest::Stack { actions, .. } => actions,
        _ => &[],
    };
    actions.iter().filter_map(|action| match action {
        StackAction::CraftRecipe { recipe, times } => Some((recipe.network_id, *times, recipe.output_times(*times))),
        _ => None,
    })
}

fn crafting_station(world: &World, viewer: Entity) -> CraftStation {
    let table = current_window(world, viewer).filter(|window| window_behavior(world, *window).is_some_and(|behavior| behavior.large_grid()));
    match table.and_then(|window| world.get::<BlockWindow>(window)) {
        Some(BlockWindow(key)) => CraftStation::CraftingTable {
            dimension: key.dimension,
            position: key.position,
        },
        None => CraftStation::InventoryGrid,
    }
}

pub fn review_crafts(world: &mut World, mut cursor: Local<MessageCursor<InventoryRequested>>) {
    let pending: Vec<InventoryRequested> = cursor.read(world.resource::<Messages<InventoryRequested>>()).cloned().collect();
    let mut kept = Vec::with_capacity(pending.len());
    let mut vetoed = Vec::new();
    for request in pending {
        let station = crafting_station(world, request.entity);
        let mut refusal = None;
        for (recipe_network_id, times, output) in recipe_crafts(&request.request) {
            let mut attempt = CraftAttempt::new(request.entity, recipe_network_id, times, output, station);
            world.trigger_ref(&mut attempt);
            if let Some(reason) = attempt.cancelled {
                debug!(
                    "craft of recipe {} vetoed: player={:?} station={:?} request={}",
                    recipe_network_id, request.entity, station, request.tag
                );
                refusal = Some(reason);
                break;
            }
        }
        match refusal {
            Some(reason) => vetoed.push((request, reason)),
            None => kept.push(request),
        }
    }
    if vetoed.is_empty() {
        return;
    }
    let mut messages = world.resource_mut::<Messages<InventoryRequested>>();
    messages.drain().for_each(drop);
    messages.write_batch(kept);
    *cursor = messages.get_cursor_current();
    for (request, reason) in vetoed {
        world.write_message(InventoryResolved {
            entity: request.entity,
            tag: request.tag,
            outcome: InventoryOutcome::Rejected,
            slots: Vec::new(),
        });
        if let Some(text) = reason {
            world.write_message(PlayerTextRequest { entity: request.entity, text });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::components::transform::Transform;
    use crate::inventory::slots::PlayerInventory;
    use crate::inventory::stack_request::{Container, SlotAddress, SlotRef};
    use crate::inventory::systems::handle_inventory_requests;
    use crate::inventory::window::WindowBehaviors;
    use crate::inventory::window::test_support::LargeGridWindow;
    use crate::inventory::window::{Window, WindowOf};
    use crate::inventory::{InventoryActivity, RequestTag};
    use crate::item::item_registry::ItemRegistry;
    use crate::item::recipe::{self, Ingredient, Recipe, RecipeShape};
    use crate::level::{DefaultLevel, Level};
    use crate::player::chunk_view::ChunkView;
    use crate::player::gamemode::Gamemode;
    use crate::player::interaction::InteractionRules;
    use crate::registry::block_registry::BlockRegistry;
    use crate::registry::recipe_registry::RecipeRegistry;
    use crate::world::block_entity::ActiveBlockEntities;
    use crate::world::block_entity::BlockEntityKey;
    use bedrock::protocol::v662::enums::ContainerID;
    use bevy_ecs::observer::On;
    use bevy_ecs::prelude::{ResMut, Resource};
    use bevy_ecs::system::RunSystemOnce;
    use chorus_vanilla_data::{VanillaBlocks, window_kind};
    use glam::Vec3;
    use std::sync::Arc;

    const RECIPE: u32 = 77;
    const TABLE: IVec3 = IVec3::new(2, 64, 2);

    #[derive(Resource, Default)]
    struct Seen(Vec<(u32, u16, CraftStation)>);

    struct Harness {
        world: World,
        player: Entity,
        input: i16,
        output: i16,
    }

    fn harness() -> Harness {
        let mut world = World::new();
        world.run_system_once(ItemRegistry::init).unwrap();
        world.run_system_once(RecipeRegistry::init).unwrap();
        world.run_system_once(BlockRegistry::init).unwrap();
        let level = world.spawn(Level::in_memory("craft_attempts", 0)).id();
        world.insert_resource(DefaultLevel(level));
        world.init_resource::<ActiveBlockEntities>();
        world.init_resource::<WindowBehaviors>();
        world.init_resource::<InteractionRules>();
        world.init_resource::<Seen>();
        world.init_resource::<Messages<InventoryRequested>>();
        world.init_resource::<Messages<InventoryResolved>>();
        world.init_resource::<Messages<InventoryActivity>>();
        world.init_resource::<Messages<PlayerTextRequest>>();
        let items = world.resource::<ItemRegistry>();
        let (input, output) = (items.get("minecraft:stone").unwrap(), items.get("minecraft:dirt").unwrap());
        let player = world
            .spawn((PlayerInventory::default(), Gamemode::Survival, ChunkView::default(), Transform::at(Vec3::new(0.5, 65.6, 0.5))))
            .id();
        world.add_observer(|attempt: On<CraftAttempt>, mut seen: ResMut<Seen>| {
            seen.0.push((attempt.recipe_network_id, attempt.times, attempt.station));
        });
        Harness { world, player, input, output }
    }

    impl Harness {
        fn at_table(&mut self) {
            self.world.resource_mut::<WindowBehaviors>().register(window_kind::CRAFTING_TABLE, Arc::new(LargeGridWindow));
            self.world.spawn((
                Window {
                    kind: window_kind::CRAFTING_TABLE,
                    id: ContainerID(1),
                },
                WindowOf(self.player),
                BlockWindow(BlockEntityKey::new(DimensionId(0), TABLE)),
            ));
        }

        fn craft(&mut self) -> InventoryOutcome {
            let recipe = Recipe {
                network_id: RECIPE,
                shape: RecipeShape::Shapeless {
                    ingredients: vec![Ingredient::Item { id: self.input, aux: None }],
                },
                output: ItemStack {
                    id: self.output,
                    count: 4,
                    ..ItemStack::default()
                },
                priority: 0,
            };
            let slot = self.grid_slot();
            let (grid, main) = {
                let mut inventory = self.world.get_mut::<PlayerInventory>(self.player).unwrap();
                inventory.ui_mut().set(
                    slot,
                    ItemStack {
                        id: self.input,
                        count: 1,
                        ..ItemStack::default()
                    },
                );
                let grid = SlotRef {
                    address: SlotAddress::new(Container::Ui, slot),
                    stack_id: inventory.ui().stack_id(slot),
                };
                let main = SlotRef {
                    address: SlotAddress::new(Container::Main, 0),
                    stack_id: inventory.main().stack_id(0),
                };
                (grid, main)
            };
            let created = SlotRef {
                address: SlotAddress::new(Container::CreatedOutput, 0),
                stack_id: 0,
            };
            let tag: RequestTag = 9;
            self.world.write_message(InventoryRequested {
                entity: self.player,
                tag,
                request: InventoryRequest::Stack {
                    request_id: -1,
                    actions: vec![
                        StackAction::CraftRecipe { recipe, times: 1 },
                        StackAction::Consume { amount: 1, source: grid },
                        StackAction::Take {
                            amount: 4,
                            source: created,
                            destination: main,
                        },
                    ],
                },
            });
            self.world.run_system_once(review_crafts).unwrap();
            self.world.run_system_once(handle_inventory_requests).unwrap();
            let results: Vec<_> = self.world.resource_mut::<Messages<InventoryResolved>>().drain().collect();
            assert_eq!(results.len(), 1);
            assert_eq!(results[0].tag, tag);
            results.into_iter().next().unwrap().outcome
        }

        fn stacks(&self) -> (ItemStack, ItemStack) {
            let inventory = self.world.get::<PlayerInventory>(self.player).unwrap();
            (inventory.ui().get(self.grid_slot()).cloned().unwrap_or_default(), inventory.main().get(0).cloned().unwrap_or_default())
        }

        fn grid_slot(&self) -> usize {
            recipe::client_slot(0, current_window(&self.world, self.player).is_some())
        }

        fn seen(&self) -> Vec<(u32, u16, CraftStation)> {
            self.world.resource::<Seen>().0.clone()
        }
    }

    fn veto(mut attempt: On<CraftAttempt>) {
        attempt.cancel_with("no crafting");
    }

    #[test]
    fn an_unvetoed_grid_craft_applies() {
        let mut harness = harness();
        assert!(matches!(harness.craft(), InventoryOutcome::Applied(_)));
        let (grid, main) = harness.stacks();
        assert!(grid.is_empty());
        assert_eq!((main.id, main.count), (harness.output, 4));
        assert_eq!(harness.seen(), vec![(RECIPE, 1, CraftStation::InventoryGrid)]);
    }

    #[test]
    fn a_vetoed_grid_craft_rejects_the_request_and_keeps_the_inventory() {
        let mut harness = harness();
        harness.world.add_observer(veto);
        assert!(matches!(harness.craft(), InventoryOutcome::Rejected));
        let (grid, main) = harness.stacks();
        assert_eq!((grid.id, grid.count), (harness.input, 1));
        assert!(main.is_empty());
        assert_eq!(harness.seen(), vec![(RECIPE, 1, CraftStation::InventoryGrid)]);
        assert_eq!(harness.world.resource::<Messages<PlayerTextRequest>>().len(), 1);
    }

    #[test]
    fn an_unvetoed_table_craft_applies() {
        let mut harness = harness();
        harness.at_table();
        assert!(matches!(harness.craft(), InventoryOutcome::Applied(_)));
        assert_eq!(harness.stacks().1.count, 4);
        assert_eq!(
            harness.seen(),
            vec![(
                RECIPE,
                1,
                CraftStation::CraftingTable {
                    dimension: DimensionId(0),
                    position: TABLE
                }
            )]
        );
    }

    #[test]
    fn a_vetoed_table_craft_rejects_the_request() {
        let mut harness = harness();
        harness.at_table();
        harness.world.add_observer(veto);
        assert!(matches!(harness.craft(), InventoryOutcome::Rejected));
        let (grid, main) = harness.stacks();
        assert_eq!(grid.count, 1);
        assert!(main.is_empty());
        assert!(matches!(harness.seen()[..], [(RECIPE, 1, CraftStation::CraftingTable { .. })]));
    }

    #[test]
    fn requests_without_a_recipe_craft_are_not_reviewed() {
        let mut harness = harness();
        harness.world.add_observer(veto);
        harness.world.write_message(InventoryRequested {
            entity: harness.player,
            tag: 3,
            request: InventoryRequest::SelectSlot { slot: 2 },
        });
        harness.world.run_system_once(review_crafts).unwrap();
        harness.world.run_system_once(handle_inventory_requests).unwrap();
        let results: Vec<_> = harness.world.resource_mut::<Messages<InventoryResolved>>().drain().collect();
        assert!(matches!(
            results[..],
            [InventoryResolved {
                outcome: InventoryOutcome::Applied(_),
                ..
            }]
        ));
        assert!(harness.seen().is_empty());
    }
}
