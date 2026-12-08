use crate::loot::enchanting::EnchantRandom;

const WORDS: [&str; 55] = [
    "the",
    "elder",
    "scrolls",
    "klaatu",
    "berata",
    "niktu",
    "xyzzy",
    "bless",
    "curse",
    "light",
    "darkness",
    "fire",
    "air",
    "earth",
    "water",
    "hot",
    "dry",
    "cold",
    "wet",
    "ignite",
    "snuff",
    "embiggen",
    "twist",
    "shorten",
    "stretch",
    "fiddle",
    "destroy",
    "imbue",
    "galvanize",
    "enchant",
    "free",
    "limited",
    "range",
    "of",
    "towards",
    "inside",
    "sphere",
    "cube",
    "self",
    "other",
    "ball",
    "mental",
    "physical",
    "grow",
    "shrink",
    "demon",
    "elemental",
    "spirit",
    "animal",
    "creature",
    "beast",
    "humanoid",
    "undead",
    "fresh",
    "stale",
];

const MIN_WORDS: u32 = 3;
const EXTRA_WORDS: u32 = 2;

pub fn random_name(random: &mut impl EnchantRandom) -> String {
    let words = MIN_WORDS + random.below(EXTRA_WORDS);
    (0..words).map(|_| format!("{} ", WORDS[random.below(WORDS.len() as u32) as usize])).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::ai::AiRng;

    #[test]
    fn a_name_is_three_or_four_words_each_followed_by_a_space() {
        let mut random = AiRng::new(7);
        for _ in 0..200 {
            let name = random_name(&mut random);
            let words: Vec<&str> = name.split_inclusive(' ').collect();
            assert!((3..=4).contains(&words.len()), "{name}");
            assert!(words.iter().all(|word| word.ends_with(' ') && WORDS.contains(&word.trim_end())), "{name}");
        }
    }

    #[test]
    fn the_same_seed_gives_the_same_name() {
        assert_eq!(random_name(&mut AiRng::new(42)), random_name(&mut AiRng::new(42)));
    }

    #[test]
    fn every_word_can_be_drawn() {
        let mut random = AiRng::new(1);
        let mut seen = std::collections::HashSet::new();
        for _ in 0..2000 {
            seen.extend(random_name(&mut random).split_whitespace().map(str::to_owned));
        }
        assert_eq!(seen.len(), WORDS.len());
    }
}
