use crate::actor::item::spawn_item;
use crate::actor::query::ActorView;
use crate::command::command_definition::CommandDefinition;
use crate::command::parameter::{ArgumentType, CommandParameter};
use crate::command::targets;
use crate::inventory::PlayerInventory;
use crate::item::item_entity::ItemEntity;
use crate::item::item_stack::ItemStack;
use crate::level::DimensionId;
use crate::registry::command_registry::CommandRegistry;
use crate::registry::item_registry::ItemRegistry;
use crate::server::ServerState;
use bevy_ecs::prelude::*;
use chorus_core::permission::PermissionLevel;

pub const ITEM_ENUM: &str = "Item";
const VANILLA_NAMESPACE: &str = "minecraft:";
const MAX_AMOUNT: i32 = 32767;
const MAX_DATA: i32 = 32767;

fn resolve_item(items: &ItemRegistry, name: &str) -> Option<i16> {
    let name = name.to_ascii_lowercase();
    items.get(&name).or_else(|| items.get(&format!("{VANILLA_NAMESPACE}{name}")))
}

fn enum_name(identifier: &str) -> &str {
    identifier.strip_prefix(VANILLA_NAMESPACE).unwrap_or(identifier)
}

fn stacks(stack: &ItemStack, amount: u16, max_stack: u16) -> Vec<ItemStack> {
    let max_stack = max_stack.max(1);
    (0..amount.div_ceil(max_stack))
        .map(|index| ItemStack {
            count: (amount - index * max_stack).min(max_stack),
            ..stack.clone()
        })
        .collect()
}

pub const GIVE_COMMAND: CommandDefinition = CommandDefinition::new("give", "Gives an item to a player", |context, args| {
    let selected = targets::players(context, args.string("player").unwrap_or("@s"))?;
    let item_name = args.string("itemName").unwrap_or_default();
    let items = context.resource::<ItemRegistry>();
    let id = resolve_item(items, item_name).filter(|id| *id != 0).ok_or_else(|| format!("Unknown item \"{item_name}\"."))?;
    let identifier = items.identifier(id).unwrap_or(item_name).to_owned();
    let max_stack = items.max_stack_size(id);
    let block_runtime_id = items.block_runtime_id(id).unwrap_or(0);

    let amount = args.int("amount").unwrap_or(1);
    if !(1..=MAX_AMOUNT).contains(&amount) {
        return Err(format!("The amount must be between 1 and {MAX_AMOUNT}.").into());
    }
    let data = args.int("data").unwrap_or(0);
    if !(0..=MAX_DATA).contains(&data) {
        return Err(format!("The data value must be between 0 and {MAX_DATA}.").into());
    }

    let stack = ItemStack {
        id,
        count: 1,
        meta: data as u32,
        block_runtime_id,
        data: None,
    };
    let receivers: Vec<Entity> = selected.iter().copied().filter(|entity| context.world().get::<PlayerInventory>(*entity).is_some()).collect();
    if receivers.is_empty() {
        return Err(format!("{} has no inventory.", targets::names(context, &selected)).into());
    }
    for entity in &receivers {
        give_stacks(context.world_mut(), *entity, &stack, amount as u16, max_stack);
    }

    context.reply(format!("Gave {} * {amount} to {}", enum_name(&identifier), targets::names(context, &receivers)));
    Ok(())
})
.permission(PermissionLevel::Operator)
.overloads(crate::overloads![[
    CommandParameter::new("player", ArgumentType::Target),
    CommandParameter::soft_enum("itemName", ITEM_ENUM),
    CommandParameter::new("amount", ArgumentType::Int).optional(),
    CommandParameter::new("data", ArgumentType::Int).optional(),
]]);

fn give_stacks(world: &mut World, entity: Entity, stack: &ItemStack, amount: u16, max_stack: u16) {
    let mut overflow = Vec::new();
    if let Some(mut inventory) = world.get_mut::<PlayerInventory>(entity) {
        for part in stacks(stack, amount, max_stack) {
            if !inventory.main_mut().add(part.clone(), max_stack) {
                overflow.push(part);
            }
        }
    }
    if !overflow.is_empty() {
        let feet = world.query::<ActorView>().get(world, entity).map(|actor| actor.feet()).unwrap_or_default();
        let dimension = world.get::<DimensionId>(entity).copied().unwrap_or_default();
        world.resource_scope(|world, mut state: Mut<ServerState>| {
            let mut commands = world.commands();
            for part in overflow {
                spawn_item(&mut commands, &mut state, ItemEntity::new(part), feet, dimension);
            }
        });
        world.flush();
    }
}

pub fn sync_item_enum(items: Res<ItemRegistry>, registry: Option<ResMut<CommandRegistry>>, mut synced: Local<bool>) {
    if *synced && !items.is_changed() {
        return;
    }
    let Some(mut registry) = registry else { return };
    registry.set_soft_enum(ITEM_ENUM, items.items().iter().filter(|item| item.runtime_id != 0).map(|item| enum_name(&item.identifier).to_owned()));
    *synced = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_split_into_full_stacks_and_a_remainder() {
        let stack = ItemStack { id: 1, count: 1, ..ItemStack::default() };
        let counts: Vec<u16> = stacks(&stack, 130, 64).iter().map(|part| part.count).collect();
        assert_eq!(counts, vec![64, 64, 2]);
        assert_eq!(stacks(&stack, 3, 1).len(), 3);
    }

    #[test]
    fn items_resolve_with_or_without_the_vanilla_namespace() {
        let items = ItemRegistry::vanilla();
        let diamond = items.get("minecraft:diamond");
        assert!(diamond.is_some());
        assert_eq!(resolve_item(&items, "diamond"), diamond);
        assert_eq!(resolve_item(&items, "minecraft:diamond"), diamond);
        assert_eq!(resolve_item(&items, "Diamond"), diamond);
        assert_eq!(resolve_item(&items, "not_an_item"), None);
    }

    #[test]
    fn the_item_enum_lists_vanilla_items_without_their_namespace() {
        assert_eq!(enum_name("minecraft:diamond"), "diamond");
        assert_eq!(enum_name("ec:gray_pane"), "ec:gray_pane");
    }
}
