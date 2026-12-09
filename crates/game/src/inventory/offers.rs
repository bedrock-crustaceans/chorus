use super::stack_request::SlotAddress;
use crate::item::item_stack::ItemStack;
use bevy_ecs::prelude::Component;

#[derive(Clone, Debug, PartialEq)]
pub struct OfferCost {
    pub address: SlotAddress,
    pub stack: ItemStack,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CraftOffer {
    pub output: ItemStack,
    pub consumed: Vec<OfferCost>,
    pub charged: Vec<OfferCost>,
    pub levels_required: i32,
    pub levels_spent: i32,
}

#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct CraftOffers {
    issued: u32,
    first: u32,
    offers: Vec<Option<CraftOffer>>,
}

impl CraftOffers {
    pub fn replace(&mut self, offers: Vec<Option<CraftOffer>>) {
        self.first = self.issued + 1;
        self.issued += offers.len() as u32;
        self.offers = offers;
    }

    pub fn clear(&mut self) {
        if !self.offers.is_empty() {
            self.replace(Vec::new());
        }
    }

    pub fn first_id(&self) -> u32 {
        self.first
    }

    pub fn get(&self, id: u32) -> Option<&CraftOffer> {
        let index = usize::try_from(id.checked_sub(self.first)?).ok()?;
        self.offers.get(index)?.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offer(levels: i32) -> CraftOffer {
        CraftOffer {
            output: ItemStack::air(),
            consumed: Vec::new(),
            charged: Vec::new(),
            levels_required: levels,
            levels_spent: 1,
        }
    }

    #[test]
    fn offers_are_found_by_the_id_issued_with_them() {
        let mut offers = CraftOffers::default();
        offers.replace(vec![Some(offer(1)), None, Some(offer(3))]);
        let first = offers.first_id();
        assert_eq!(offers.get(first).map(|offer| offer.levels_required), Some(1));
        assert!(offers.get(first + 1).is_none());
        assert_eq!(offers.get(first + 2).map(|offer| offer.levels_required), Some(3));
        assert!(offers.get(first + 3).is_none());
        assert!(offers.get(first.wrapping_sub(1)).is_none());
    }

    #[test]
    fn replacing_offers_retires_every_earlier_id() {
        let mut offers = CraftOffers::default();
        offers.replace(vec![Some(offer(1)), Some(offer(2))]);
        let stale = offers.first_id();
        offers.replace(vec![Some(offer(5))]);
        assert!(offers.get(stale).is_none());
        assert!(offers.get(stale + 1).is_none());
        assert_eq!(offers.get(offers.first_id()).map(|offer| offer.levels_required), Some(5));
    }

    #[test]
    fn clearing_retires_the_offers_and_is_idempotent() {
        let mut offers = CraftOffers::default();
        offers.replace(vec![Some(offer(1))]);
        let stale = offers.first_id();
        offers.clear();
        let cleared = offers.clone();
        offers.clear();
        assert_eq!(offers, cleared);
        assert!(offers.get(stale).is_none());
    }
}
