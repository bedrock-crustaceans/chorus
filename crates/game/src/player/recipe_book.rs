use crate::network::session::Session;
use crate::protocol::BedrockProtocol;
use crate::registry::recipe_registry::RecipeRegistry;
use bedrock::protocol::v662::packets::UnlockedRecipesPacket;
use bevy_ecs::prelude::*;

const INITIALLY_UNLOCKED: u32 = 1;
const REMOVE_ALL: u32 = 4;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RecipeBook {
    #[default]
    All,
    Hidden,
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SentRecipeBook(pub RecipeBook);

fn packet(packet_type: u32, unlocked_recipes_list: Vec<String>) -> BedrockProtocol {
    BedrockProtocol::UnlockedRecipesPacket(UnlockedRecipesPacket { packet_type, unlocked_recipes_list }.into())
}

pub fn join_packet(book: RecipeBook, recipes: &RecipeRegistry) -> Option<BedrockProtocol> {
    match book {
        RecipeBook::All => Some(packet(INITIALLY_UNLOCKED, recipes.recipe_unique_ids())),
        RecipeBook::Hidden => None,
    }
}

pub fn change_packet(book: RecipeBook, recipes: &RecipeRegistry) -> BedrockProtocol {
    match book {
        RecipeBook::All => packet(INITIALLY_UNLOCKED, recipes.recipe_unique_ids()),
        RecipeBook::Hidden => packet(REMOVE_ALL, Vec::new()),
    }
}

pub fn sync_recipe_book(recipes: Res<RecipeRegistry>, mut players: Query<(&RecipeBook, &mut SentRecipeBook, &mut Session), Changed<RecipeBook>>) {
    for (book, mut sent, mut session) in &mut players {
        if sent.0 == *book {
            continue;
        }
        sent.0 = *book;
        session.send(change_packet(*book, &recipes));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::item_registry::ItemRegistry;

    fn unlocked(packet: BedrockProtocol) -> (u32, Vec<String>) {
        let BedrockProtocol::UnlockedRecipesPacket(packet) = packet else {
            panic!("expected an unlocked recipes packet")
        };
        (packet.packet_type, packet.unlocked_recipes_list)
    }

    #[test]
    fn a_visible_book_defaults_on_and_joins_with_every_recipe_unlocked() {
        let recipes = RecipeRegistry::vanilla(&ItemRegistry::vanilla());
        assert_eq!(RecipeBook::default(), RecipeBook::All);
        let (kind, ids) = unlocked(join_packet(RecipeBook::All, &recipes).expect("a visible book is sent at join"));
        assert_eq!(kind, INITIALLY_UNLOCKED);
        assert_eq!(ids.len(), recipes.recipes().len());
    }

    #[test]
    fn a_hidden_book_sends_nothing_at_join() {
        assert!(join_packet(RecipeBook::Hidden, &RecipeRegistry::vanilla(&ItemRegistry::vanilla())).is_none());
    }

    #[test]
    fn changes_never_use_the_toast_type() {
        let recipes = RecipeRegistry::vanilla(&ItemRegistry::vanilla());
        let (shown, ids) = unlocked(change_packet(RecipeBook::All, &recipes));
        assert_eq!((shown, ids.len()), (INITIALLY_UNLOCKED, recipes.recipes().len()));
        assert_eq!(unlocked(change_packet(RecipeBook::Hidden, &recipes)), (REMOVE_ALL, Vec::new()));
    }

    #[test]
    fn unlock_ids_are_the_ids_the_crafting_data_carries() {
        let items = ItemRegistry::vanilla();
        let recipes = RecipeRegistry::vanilla(&items);
        let packet = recipes.to_crafting_packet(&items);
        let sent: Vec<String> = packet
            .shaped_recipes
            .iter()
            .map(|recipe| recipe.recipe_unique_id.clone())
            .chain(packet.shapeless_recipes.iter().map(|recipe| recipe.recipe_unique_id.clone()))
            .collect();
        assert!(recipes.recipe_unique_ids().iter().all(|id| sent.contains(id)));
    }
}
