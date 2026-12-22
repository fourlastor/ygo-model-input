//! A card printed again under another passcode is read as the card it
//! prints: its code and its printed data, wherever the arrays name it.

use ygo_model_input::features::{Features, Words, CATEGORIES, LEARNED_PRINTINGS};
use ygo_model_input::pack::{pack, Data, Packed};
use ygo_model_input::view::{Card, Named, Offered, Past, Question, View};

const MYSTIC_TOMATO: u32 = 83011277;
/// An alternate artwork of Mystic Tomato, here with a set code the card's row
/// lacks, as many artworks' rows differ from their card's.
const TOMATO_ARTWORK: u32 = 83011278;
const DARK_MAGICIAN: u32 = 46986414;
/// A reprint of Dark Magician, ten million codes away.
const MAGICIAN_REPRINT: u32 = 36996508;
const UMI: u32 = 22702055;
/// Named Umi, and a card of its own.
const LEGENDARY_OCEAN: u32 = 295517;
const RITUAL_SOLDIER: u32 = 5405694;
/// Another card of the same name, a Normal Monster.
const NORMAL_SOLDIER: u32 = 10000100;
const MONSTER_REBORN: u32 = 83764718;
/// An artwork the pool plays.
const REBORN_ARTWORK: u32 = 83764719;
const SHEEP: u32 = 73915052;
/// An artwork of the Sheep Token, which Scapegoat's script makes.
const SHEEP_ARTWORK: u32 = 73915053;
const KURIBOH: u32 = 40640057;
/// Far from Kuriboh, of its name and printed data, worded otherwise.
const KURIBOH_REWORDED: u32 = 9_100_000;
const IMPERIAL_CUSTOM: u32 = 9995766;
/// A code from Imperial Custom, under a name of its own.
const CUSTOM_RENAMED: u32 = 9995767;
const ALIEN: u32 = 9_000_000;
/// Named as a card the database does not hold.
const NAMED_ALIEN: u32 = 9_000_001;

fn rows() -> Vec<[i64; 8]> {
    let row = |code: u32, kind: i64, attack: i64, defense: i64, level: i64, race: i64, attribute: i64, setcode: i64| {
        [i64::from(code), kind, attack, defense, level, race, attribute, setcode]
    };
    vec![
        row(MYSTIC_TOMATO, 0x21, 1400, 1100, 4, 0x400, 0x20, 0),
        row(TOMATO_ARTWORK, 0x21, 1400, 1100, 4, 0x400, 0x20, 0x45),
        row(DARK_MAGICIAN, 0x11, 2500, 2100, 7, 0x2, 0x20, 0x10a2),
        row(MAGICIAN_REPRINT, 0x11, 2500, 2100, 7, 0x2, 0x20, 0x10a2),
        row(UMI, 0x80002, 0, 0, 0, 0, 0, 0),
        row(LEGENDARY_OCEAN, 0x80002, 0, 0, 0, 0, 0, 0),
        row(RITUAL_SOLDIER, 0x81, 3000, 2500, 8, 0x1, 0x1, 0),
        row(NORMAL_SOLDIER, 0x11, 3000, 2500, 8, 0x1, 0x1, 0),
        row(MONSTER_REBORN, 0x2, 0, 0, 0, 0, 0, 0),
        row(REBORN_ARTWORK, 0x2, 0, 0, 0, 0, 0, 0),
        row(SHEEP, 0x4011, 0, 0, 1, 0x4000, 0x1, 0),
        row(SHEEP_ARTWORK, 0x4011, 0, 0, 1, 0x4000, 0x1, 0),
        row(KURIBOH, 0x21, 300, 200, 1, 0x8, 0x20, 0),
        row(KURIBOH_REWORDED, 0x21, 300, 200, 1, 0x8, 0x20, 0),
        row(IMPERIAL_CUSTOM, 0x20004, 0, 0, 0, 0, 0, 0),
        row(CUSTOM_RENAMED, 0x20004, 0, 0, 0, 0, 0, 0),
        row(NAMED_ALIEN, 0x11, 1000, 1000, 4, 0x1, 0x1, 0),
    ]
}

fn words() -> Vec<Words> {
    let words = |code: u32, alias: u32, name: &str, text: &str| Words {
        code: i64::from(code),
        alias: i64::from(alias),
        name: name.to_owned(),
        text: text.to_owned(),
    };
    vec![
        words(MYSTIC_TOMATO, 0, "Mystic Tomato", "Special Summon a DARK monster."),
        words(TOMATO_ARTWORK, MYSTIC_TOMATO, "Mystic Tomato", "Special Summon a DARK monster."),
        words(DARK_MAGICIAN, 0, "Dark Magician", "The ultimate wizard."),
        words(MAGICIAN_REPRINT, DARK_MAGICIAN, "Dark Magician", "The ultimate wizard."),
        words(UMI, 0, "Umi", "All Fish gain 200 ATK."),
        words(LEGENDARY_OCEAN, UMI, "A Legendary Ocean", "This card is always treated as \"Umi\"."),
        words(RITUAL_SOLDIER, 0, "Black Luster Soldier", "You can Ritual Summon this card."),
        words(NORMAL_SOLDIER, RITUAL_SOLDIER, "Black Luster Soldier", "A legendary swordsman."),
        words(MONSTER_REBORN, 0, "Monster Reborn", "Special Summon a monster from either GY."),
        words(REBORN_ARTWORK, MONSTER_REBORN, "Monster Reborn", "Special Summon a monster from either GY."),
        words(SHEEP, 0, "Sheep Token", "Special Summoned with Scapegoat."),
        words(SHEEP_ARTWORK, SHEEP, "Sheep Token", "Special Summoned with Scapegoat."),
        words(KURIBOH, 0, "Kuriboh", "Discard this card to take no battle damage."),
        words(KURIBOH_REWORDED, KURIBOH, "Kuriboh", "A card of another effect."),
        words(IMPERIAL_CUSTOM, 0, "Imperial Custom", "A Continuous Trap."),
        words(CUSTOM_RENAMED, IMPERIAL_CUSTOM, "TBR - Imperial Custom", "A Continuous Trap."),
        words(NAMED_ALIEN, ALIEN, "Alien", "A card the database does not hold."),
    ]
}

fn features() -> Features {
    Features::from_rows(rows()).with_printings(words())
}

#[test]
fn a_printing_is_read_as_the_card_it_prints() {
    let features = features();
    for (code, read) in [
        (TOMATO_ARTWORK, MYSTIC_TOMATO),
        (MAGICIAN_REPRINT, DARK_MAGICIAN),
        (MYSTIC_TOMATO, MYSTIC_TOMATO),
        (LEGENDARY_OCEAN, LEGENDARY_OCEAN),
        (NORMAL_SOLDIER, NORMAL_SOLDIER),
        (REBORN_ARTWORK, REBORN_ARTWORK),
        (SHEEP_ARTWORK, SHEEP_ARTWORK),
        (KURIBOH_REWORDED, KURIBOH_REWORDED),
        (CUSTOM_RENAMED, CUSTOM_RENAMED),
        (NAMED_ALIEN, NAMED_ALIEN),
        (0, 0),
    ] {
        assert_eq!(features.read_as(code), read, "{code}");
    }
    assert!(LEARNED_PRINTINGS.contains(&REBORN_ARTWORK));
}

#[test]
fn without_the_words_every_card_is_read_as_itself() {
    let features = Features::from_rows(rows());
    for [code, ..] in rows() {
        let code = code as u32;
        assert_eq!(features.read_as(code), code);
    }
}

fn card(code: u32, location: u8) -> Card {
    Card {
        controller: 0,
        location,
        code,
        position: 1,
        attack: 1400,
        defense: 1100,
        level: 4,
        can_attack: false,
        battles: 0,
        counters: 0,
        coin: 0,
        selected: false,
        attacking: false,
        attacked: false,
        event: false,
        chained: false,
        targeted: false,
    }
}

fn named(card: i32, code: u32) -> Named {
    Named { card, code, controller: 0, location: 2, position: 0, value: 0, required: false }
}

/// The Tomato's artwork in hand and Dark Magician's reprint on the field;
/// the artwork's Summon offered, the reprint a member of a selection out of
/// the view's cards, and the artwork once played.
fn view() -> View {
    View {
        player: 0,
        answer: 0,
        step: 0,
        transaction: 0,
        turn: 1,
        turn_player: 0,
        phase: 1,
        life_points: [8000, 8000],
        piles: [[1, 0]; 5],
        summon_used: false,
        cards: vec![card(TOMATO_ARTWORK, 2), card(MAGICIAN_REPRINT, 4)],
        chain: Vec::new(),
        events: Vec::new(),
        acting: None,
        coin_toss: None,
        question: Question { kind: 1, forced: false, triggers: false, hint: 0, minimum: 1, maximum: 1, subject: 0 },
        choices: vec![Offered {
            kind: 1,
            card: Some(named(0, TOMATO_ARTWORK)),
            members: vec![named(-1, MAGICIAN_REPRINT)],
            description: 0,
        }],
        label: None,
        pilot: None,
        chosen: None,
        history: vec![Past { kind: 1, code: TOMATO_ARTWORK, location: 2, description: 0 }],
        told: None,
    }
}

fn integers(packed: &Packed, name: &str) -> Vec<i64> {
    let (_, array) = packed.arrays.iter().find(|(key, _)| key == name).expect(name);
    match &array.data {
        Data::I64(values) => values.clone(),
        _ => panic!("{name} holds whole numbers"),
    }
}

#[test]
fn the_arrays_name_a_printing_as_the_card_it_prints() {
    let packed = pack(&view(), &features()).unwrap();
    let (tomato, magician) = (i64::from(MYSTIC_TOMATO), i64::from(DARK_MAGICIAN));
    assert_eq!(integers(&packed, "state_card"), [tomato, magician]);
    assert_eq!(integers(&packed, "action_card"), [tomato]);
    assert_eq!(integers(&packed, "action_member_card"), [magician]);
    assert_eq!(integers(&packed, "history_card"), [tomato]);
    // The printed data is the card's, not the artwork's row with its set code.
    let categories = integers(&packed, "state_categories");
    assert_eq!(categories[..CATEGORIES], Features::from_rows(rows()).printed(MYSTIC_TOMATO).categories);

    let unread = pack(&view(), &Features::from_rows(rows())).unwrap();
    assert_eq!(integers(&unread, "state_card"), [i64::from(TOMATO_ARTWORK), i64::from(MAGICIAN_REPRINT)]);
    assert_ne!(integers(&unread, "state_categories")[..CATEGORIES], categories[..CATEGORIES]);
}
