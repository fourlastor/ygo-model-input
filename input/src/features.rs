//! Printed card data as the policy reads it.
//!
//! A card's row is made from the columns of the card database (EDOPro's
//! `cards.cdb`), in a fixed order.  A card printed again under another
//! passcode, an alternate artwork or a reprint, is read as the card it
//! prints where the database's words are given ([`Features::with_printings`]).

use std::collections::{HashMap, HashSet};

/// Printings the networks of gen 1 and 2 learned as cards of their own:
/// every one a deck of their pool plays.  They are read as they are, as
/// those networks were trained; any other printing is read as its card,
/// but for tokens.
pub const LEARNED_PRINTINGS: [u32; 11] = [
    2295441,  // One for One
    27847700, // Polymerization
    32807848, // Reinforcement of the Army
    37742479, // Honest
    40044919, // Elemental HERO Stratos
    44330100, // Gorz the Emissary of Darkness
    44508096, // Stardust Dragon
    64034256, // Genex Ally Birdman
    73580472, // Black Rose Dragon
    81439174, // Foolish Burial
    83764719, // Monster Reborn
];

/// An alias nearer than this is an alternate artwork of the card it names,
/// as the pilots of `ygo-policies` read one (`Ctx::canonical`).
const ARTWORK_RANGE: i64 = 20;

/// A card's words: its `alias` in the database's `datas` table, its `name`
/// and `desc` in `texts`.  They tell a card printed again under another
/// passcode from a card only named as another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words {
    pub code: i64,
    pub alias: i64,
    pub name: String,
    pub text: String,
}

/// kind, attribute, race, level, and four set codes.
pub const CATEGORIES: usize = 8;
/// ATK, DEF, then the monster, Spell and Trap subtype flags.
pub const NUMERIC: usize = 17;

const MONSTER: i64 = 0x1;
const SPELL: i64 = 0x2;
const TRAP: i64 = 0x4;
const NORMAL: i64 = 0x10;
const EFFECT: i64 = 0x20;
const FUSION: i64 = 0x40;
const RITUAL: i64 = 0x80;
const TUNER: i64 = 0x1000;
const SYNCHRO: i64 = 0x2000;
const TOKEN: i64 = 0x4000;
const QUICK_PLAY: i64 = 0x10000;
const CONTINUOUS: i64 = 0x20000;
const EQUIP: i64 = 0x40000;
const FIELD: i64 = 0x80000;
const COUNTER: i64 = 0x100000;

/// What is printed on a card.
#[derive(Clone, Debug, PartialEq)]
pub struct Printed {
    pub categories: [i64; CATEGORIES],
    pub numeric: [f32; NUMERIC],
}

/// A card the database does not hold.
pub const UNKNOWN: Printed = Printed { categories: [0; CATEGORIES], numeric: [0.0; NUMERIC] };

/// ATK or DEF on the policy's scale: -1 for the database's negative "?",
/// and no more than 10,000.
pub fn combat_value(value: i64) -> f32 {
    if value < 0 {
        -1.0
    } else {
        ((value as f64).min(10_000.0) / 4_000.0) as f32
    }
}

/// A one-hot value of the database as a small index; 0 is unknown.
fn bit_index(value: i64, maximum: i64) -> i64 {
    if value <= 0 || value & (value - 1) != 0 {
        return 0;
    }
    let bit_length = 64 - value.leading_zeros() as i64;
    bit_length.min(maximum - 1)
}

/// The columns of [`NUMERIC`] that tell a card's kind, after its ATK and DEF.
pub(crate) const KIND_FLAGS: std::ops::Range<usize> = 2..NUMERIC;
/// The columns of [`CATEGORIES`] that tell what a card is: its kind, its
/// attribute and its race.
pub(crate) const KIND: std::ops::Range<usize> = 0..3;

pub(crate) fn row(kind: i64, attack: i64, defense: i64, level: i64, race: i64, attribute: i64, setcode: i64) -> Printed {
    let (monster, spell, trap) = (kind & MONSTER != 0, kind & SPELL != 0, kind & TRAP != 0);
    let packed = setcode as u64;
    let set = |slot: u32| ((packed >> (16 * slot)) & 0x0fff) as i64;
    let categories = [
        if monster {
            1
        } else if spell {
            2
        } else if trap {
            3
        } else {
            0
        },
        bit_index(attribute, 16),
        bit_index(race, 64),
        (level.abs() & 0xff).min(15),
        set(0),
        set(1),
        set(2),
        set(3),
    ];
    let flag = |on: bool, bit: i64| if on && kind & bit != 0 { 1.0 } else { 0.0 };
    let numeric = [
        if monster { combat_value(attack) } else { 0.0 },
        if monster { combat_value(defense) } else { 0.0 },
        flag(monster, NORMAL),
        flag(monster, EFFECT),
        flag(monster, RITUAL),
        flag(monster, FUSION),
        flag(monster, SYNCHRO),
        flag(monster, TUNER),
        flag(spell, NORMAL),
        flag(spell, CONTINUOUS),
        flag(spell, EQUIP),
        flag(spell, FIELD),
        flag(spell, QUICK_PLAY),
        flag(spell, RITUAL),
        flag(trap, NORMAL),
        flag(trap, CONTINUOUS),
        flag(trap, COUNTER),
    ];
    Printed { categories, numeric }
}

/// Every card of the database.
pub struct Features {
    cards: HashMap<i64, Printed>,
    tokens: HashSet<i64>,
    /// The card each printing is read as.
    printings: HashMap<u32, u32>,
}

impl Features {
    /// The cards of a database, each from its row of the `datas` table:
    /// `id`, then `type`, `atk`, `def`, `level`, `race`, `attribute` and
    /// `setcode`, as the database holds them.  Every card is read as itself.
    pub fn from_rows(rows: impl IntoIterator<Item = [i64; 8]>) -> Self {
        let mut tokens = HashSet::new();
        let cards = rows
            .into_iter()
            .map(|[code, kind, attack, defense, level, race, attribute, setcode]| {
                if kind & TOKEN != 0 {
                    tokens.insert(code);
                }
                (code, row(kind, attack, defense, level, race, attribute, setcode))
            })
            .collect();
        Features { cards, tokens, printings: HashMap::new() }
    }

    /// The same cards, each printing among `words` read from now on as the
    /// card it prints: a card whose alias has its name, and lies fewer than
    /// 20 codes from it (an alternate artwork) or is printed and worded as
    /// it is (a reprint), but for [`LEARNED_PRINTINGS`] and tokens.  A token's
    /// codes are those its card's script makes, never a deck list's, and
    /// the networks of gen 1 and 2 learned those of their pool's cards as
    /// they are (Scapegoat's four Sheep Tokens, three of them artworks of
    /// the first).  A card only named as another (A Legendary Ocean, named
    /// Umi) has a name of its own and stays itself.  `words` holds at least
    /// every card with an alias and the cards they name.
    pub fn with_printings(mut self, words: impl IntoIterator<Item = Words>) -> Self {
        let words: HashMap<i64, Words> = words.into_iter().map(|card| (card.code, card)).collect();
        for card in words.values() {
            if card.alias == 0 {
                continue;
            }
            let Some(original) = words.get(&card.alias) else { continue };
            let (Ok(code), Ok(alias)) = (u32::try_from(card.code), u32::try_from(card.alias)) else { continue };
            if LEARNED_PRINTINGS.contains(&code) || self.tokens.contains(&card.code) || card.name != original.name {
                continue;
            }
            let artwork = (card.code - card.alias).abs() < ARTWORK_RANGE;
            let printed = self.cards.get(&card.code);
            let reprint = printed.is_some() && printed == self.cards.get(&card.alias) && card.text == original.text;
            if artwork || reprint {
                self.printings.insert(code, alias);
            }
        }
        self
    }

    /// The passcode the card `code` is read by: its own, or for a printing
    /// that of the card it prints.
    pub fn read_as(&self, code: u32) -> u32 {
        self.printings.get(&code).copied().unwrap_or(code)
    }

    /// What is printed on the card `code`.
    pub fn printed(&self, code: u32) -> &Printed {
        self.cards.get(&i64::from(code)).unwrap_or(&UNKNOWN)
    }
}
