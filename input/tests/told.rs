//! What a player can tell of a duel beyond what lies on the table, as arrays.
//!
//! The view here is made by hand: an Xyz monster with a card under it, a
//! monster an effect made into another type under a trap that holds to it, a
//! face-down card, and a question a card asks in its own words.  A view that
//! tells none of it packs into the arrays it always did, which
//! `tests/vectors.rs` holds.

use ygo_model_input::features::{Features, CATEGORIES, NUMERIC};
use ygo_model_input::pack::{batch, pack, Array, Batch, Data, Packed, FACTS, NOTE_SCALARS, OPTIONS, STATUS, TOLD_SCALARS};
use ygo_model_input::view::{came, declares, note, Card, Facts, Link, Named, Note, Offered, Question, Told, View};

const XYZ: u32 = 84013237;
const MONSTER: u32 = 46986414;
const TRAP: u32 = 50078509;
const SPELL: u32 = 83764718;

/// Types, races and attributes as the card database numbers them.
const TYPE_MONSTER: i64 = 0x1;
const TYPE_SPELL: i64 = 0x2;
const TYPE_TRAP: i64 = 0x4;
const TYPE_NORMAL: i64 = 0x10;
const TYPE_EFFECT: i64 = 0x20;
const TYPE_TUNER: i64 = 0x1000;
const TYPE_CONTINUOUS: i64 = 0x20000;
const SPELLCASTER: i64 = 0x2;
const DRAGON: i64 = 0x2000;
const DARK: i64 = 0x20;
const LIGHT: i64 = 0x10;

fn features() -> Features {
    Features::from_rows([
        [i64::from(XYZ), TYPE_MONSTER | TYPE_EFFECT, 2500, 2000, 4, 0x1, LIGHT, 0],
        [i64::from(MONSTER), TYPE_MONSTER | TYPE_NORMAL, 2500, 2100, 7, SPELLCASTER, DARK, 0],
        [i64::from(TRAP), TYPE_TRAP | TYPE_CONTINUOUS, 0, 0, 0, 0, 0, 0],
        [i64::from(SPELL), TYPE_SPELL | TYPE_NORMAL, 0, 0, 0, 0, 0, 0],
    ])
}

fn card(code: u32, controller: u8, location: u8) -> Card {
    Card {
        controller,
        location,
        code,
        position: u8::from(location == 3),
        attack: 2500,
        defense: 2000,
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
    Named { card, code, controller: 0, location: 3, position: 1, value: 0, required: false }
}

fn string(code: u32, index: u64) -> u64 {
    (u64::from(code) << 20) | index
}

/// 0: the seat's Xyz monster. 1: the other player's Spellcaster, now a Dragon
/// and a Tuner. 2: the seat's trap that holds to it. 3: a face-down card of the
/// other player's. 4: the card under the Xyz monster.
fn view() -> View {
    let told = Told {
        cards: vec![
            Facts { turns: 0, came: came::SPECIAL_SUMMONED, summoned: true, used: 1, words: 1, ..Facts::default() },
            Facts {
                turns: 3,
                came: came::SET,
                turned: true,
                negated: true,
                kind: (TYPE_MONSTER | TYPE_EFFECT | TYPE_TUNER) as u32,
                attribute: DARK as u32,
                race: DRAGON as u64,
                ..Facts::default()
            },
            Facts { turns: 11, foreign: true, count: 2, holds: 1, ..Facts::default() },
            Facts { turns: 2, came: came::SET, ..Facts::default() },
            Facts { holds: 0, ..Facts::default() },
        ],
        links: vec![string(TRAP, 0), string(XYZ, 1)],
        notes: vec![
            note_of(note::ON_A_PLAYER, 1, SPELL, 0, string(SPELL, 2), 0),
            note_of(note::DECLARED_RACE, 1, 0, 0, 0, DRAGON as u64),
            note_of(note::DECLARED_NUMBER, 0, 0, 0, 0, 500),
            note_of(note::CHOSE, 1, 0, 0, 1160, 0),
            Note { link: 2, ..note_of(note::ACTIVATED, 0, TRAP, 4, string(TRAP, 0), 0) },
            Note { link: 1, negated: true, ..note_of(note::ACTIVATED, 0, XYZ, 3, string(XYZ, 1), 0) },
        ],
        activated: [2, 0],
        words: string(SPELL, 3),
        sum: 8,
        exact: true,
        declares: declares::NOTHING,
    };
    View {
        player: 0,
        answer: 0,
        step: 0,
        transaction: 0,
        turn: 12,
        turn_player: 0,
        phase: 3,
        life_points: [8000, 8000],
        piles: [[1, 0]; 5],
        summon_used: false,
        cards: vec![card(XYZ, 0, 3), card(MONSTER, 1, 3), card(TRAP, 0, 4), card(0, 1, 4), card(MONSTER, 0, 8)],
        chain: vec![
            Link { code: TRAP, controller: 0, source: 2, targets: vec![1] },
            Link { code: XYZ, controller: 0, source: 0, targets: vec![] },
        ],
        events: Vec::new(),
        acting: None,
        coin_toss: None,
        question: Question { kind: 4, forced: false, triggers: false, hint: 0, minimum: 1, maximum: 1, subject: 0 },
        choices: vec![
            Offered { kind: 13, card: Some(named(1, MONSTER)), members: vec![named(4, MONSTER), named(-1, SPELL)], description: 95 },
            Offered { kind: 14, card: None, members: Vec::new(), description: string(SPELL, 3) },
        ],
        label: None,
        pilot: None,
        chosen: None,
        history: Vec::new(),
        told: Some(told),
    }
}

fn note_of(kind: u8, controller: u8, code: u32, location: u8, description: u64, value: u64) -> Note {
    Note { kind, controller, code, location, description, value, link: 0, negated: false }
}

fn find<'a>(arrays: impl IntoIterator<Item = (&'a String, &'a Array)>, name: &str) -> &'a Array {
    arrays.into_iter().find(|(key, _)| *key == name).unwrap_or_else(|| panic!("no {name}")).1
}

fn of<'a>(packed: &'a Packed, name: &str) -> &'a Array {
    find(packed.arrays.iter().map(|(key, array)| (key, &**array)), name)
}

fn together<'a>(batch: &'a Batch, name: &str) -> &'a Array {
    find(batch.arrays.iter().map(|(key, array)| (key, array)), name)
}

fn integers(array: &Array) -> &[i64] {
    match &array.data {
        Data::I64(values) => values,
        _ => panic!("whole numbers"),
    }
}

fn numbers(array: &Array) -> &[f32] {
    match &array.data {
        Data::F32(values) => values,
        _ => panic!("numbers"),
    }
}

fn names(packed: &Packed) -> Vec<&str> {
    packed.arrays.iter().map(|(name, _)| name.as_str()).collect()
}

/// What every card of the arrays is made of.
const CARD: [&str; 7] = ["card", "location", "position", "controller", "categories", "numeric", "status"];

#[test]
fn a_view_that_tells_more_gives_each_card_once_and_what_it_tells_after_the_rest() {
    let packed = pack(&View { told: None, ..view() }, &features()).unwrap();
    assert_eq!(names(&packed).last(), Some(&"history_length"));
    let whole = pack(&view(), &features()).unwrap();
    // A named card's place, in place of the card.
    let mut expected: Vec<String> = Vec::new();
    for name in names(&packed) {
        match ["context_", "action_member_", "action_"].iter().find(|prefix| {
            name.strip_prefix(**prefix).is_some_and(|rest| CARD.contains(&rest))
        }) {
            Some(prefix) if name.ends_with("_card") => expected.push(format!("{prefix}place")),
            Some(_) => {}
            None => expected.push(name.to_owned()),
        }
    }
    let count = expected.len();
    assert_eq!(names(&whole)[..count], expected);
    let mut after = vec!["state_fact".to_owned(), "hold_card".to_owned(), "hold_host".to_owned()];
    after.extend(CARD.map(|name| format!("named_{name}")));
    after.extend(
        [
            "named_length",
            "context_effect",
            "action_option",
            "told_scalars",
            "note_kind",
            "note_controller",
            "note_card",
            "note_location",
            "note_effect",
            "note_option",
            "note_scalars",
            "note_length",
        ]
        .map(str::to_owned),
    );
    assert_eq!(names(&whole)[count..], after);
    // Those of both are the same, but for the card an effect made something else.
    for name in names(&packed) {
        if whole.arrays.iter().any(|(key, _)| key == name) && !["state_categories", "state_numeric"].contains(&name) {
            let words = name == "context_mask"; // told of the card in whose words it is asked
            assert_eq!(of(&packed, name) == of(&whole, name), !words, "{name}");
        }
    }
}

#[test]
fn what_is_known_of_each_card_is_in_its_row() {
    let packed = pack(&view(), &features()).unwrap();
    let facts = of(&packed, "state_fact");
    assert_eq!(facts.shape, [5, FACTS]);
    let row = |index: usize| &numbers(facts)[index * FACTS..(index + 1) * FACTS];
    // The Xyz monster: Special Summoned this turn, one card under it, one effect used, words on it.
    let mut xyz = [0f32; FACTS];
    (xyz[0], xyz[4], xyz[6], xyz[9], xyz[12], xyz[16]) = (1.0, 1.0, 1.0, 0.2, 1.0 / 3.0, 1.0 / 3.0);
    assert_eq!(row(0), xyz);
    // The monster: three turns there, Set, turned this turn, negated, one card holding to it, another type now.
    let mut monster = [0f32; FACTS];
    (monster[1], monster[2], monster[7], monster[8], monster[10], monster[15]) = (0.375, 1.0, 1.0, 1.0, 1.0 / 3.0, 1.0);
    assert_eq!(row(1), monster);
    // The trap: there long, holding to the monster, the other player's, two turns counted on it.
    let mut trap = [0f32; FACTS];
    (trap[1], trap[11], trap[13], trap[17]) = (1.0, 1.0, 1.0, 0.4);
    assert_eq!(row(2), trap);
    // The trap holds to the monster, and the last card lies under the Xyz monster.
    assert_eq!(integers(of(&packed, "hold_card")), [3, 5]);
    assert_eq!(integers(of(&packed, "hold_host")), [2, 1]);
    let mut none = view();
    for facts in &mut none.told.as_mut().unwrap().cards {
        facts.holds = -1;
    }
    let packed = pack(&none, &features()).unwrap();
    assert_eq!((integers(of(&packed, "hold_card")), integers(of(&packed, "hold_host"))), (&[0][..], &[0][..]));
}

#[test]
fn a_card_an_effect_made_something_else_is_read_as_what_it_is_now() {
    let packed = pack(&view(), &features()).unwrap();
    let plain = pack(&View { told: None, ..view() }, &features()).unwrap();
    let categories = |packed: &Packed, name: &str, row: usize| integers(of(packed, name))[row * CATEGORIES..][..CATEGORIES].to_vec();
    let flags = |packed: &Packed, row: usize| numbers(of(packed, "state_numeric"))[row * NUMERIC..][..NUMERIC].to_vec();
    let (now, printed) = (categories(&packed, "state_categories", 1), categories(&plain, "state_categories", 1));
    // A Dragon in place of a Spellcaster, with the level and the names printed.
    assert_eq!((now[2], printed[2]), (14, 2));
    assert_eq!((&now[..2], &now[3..]), (&printed[..2], &printed[3..]));
    // An Effect Monster and a Tuner in place of a Normal Monster; ATK and DEF as they were.
    let (now, printed) = (flags(&packed, 1), flags(&plain, 1));
    assert_eq!((now[2], now[3], now[7]), (0.0, 1.0, 1.0));
    assert_eq!((printed[2], printed[3], printed[7]), (1.0, 0.0, 0.0));
    assert_eq!(now[..2], printed[..2]);
    // The others are as printed.
    for row in [0, 2, 3, 4] {
        assert_eq!(categories(&packed, "state_categories", row), categories(&plain, "state_categories", row));
        assert_eq!(flags(&packed, row), flags(&plain, row));
    }
}

#[test]
fn a_named_card_tells_its_place_among_the_states_or_those_named_alone() {
    let packed = pack(&view(), &features()).unwrap();
    assert_eq!(integers(of(&packed, "action_place")), [2, 0]);
    // A card of the state, and one known by its code alone.
    let members = of(&packed, "action_member_place");
    assert_eq!((members.shape.as_slice(), integers(members)), (&[2, 2][..], &[5, -1, 0, 0][..]));
    // The last two links, and the card whose words the question is asked in,
    // which lies nowhere the seat is told of: another than the answer's.
    assert_eq!(integers(of(&packed, "context_place")), [1, 3, 0, 0, 0, -2, 0]);
    assert_eq!(integers(of(&packed, "context_effect")), [2, 1, 0, 0, 0, 4, 0]);
    let alone = |name: &str| integers(of(&packed, name)).to_vec();
    assert_eq!((alone("named_length"), alone("named_card")), (vec![2], vec![i64::from(SPELL); 2]));
    assert_eq!((alone("named_location"), alone("named_position"), alone("named_controller")), (vec![3, 0], vec![1, 0], vec![0; 2]));
    // Its rows are what a view without the rest gives of the same cards.
    let plain = pack(&View { told: None, ..view() }, &features()).unwrap();
    assert_eq!(integers(of(&plain, "context_card"))[5], 0);
    assert_eq!(alone("named_categories")[..CATEGORIES], integers(of(&plain, "action_member_categories"))[CATEGORIES..2 * CATEGORIES]);
    assert_eq!(numbers(of(&packed, "named_numeric"))[..NUMERIC], numbers(of(&plain, "action_member_numeric"))[NUMERIC..2 * NUMERIC]);
    assert_eq!(numbers(of(&packed, "named_status"))[..STATUS], numbers(of(&plain, "action_member_status"))[STATUS..2 * STATUS]);
}

/// A card known by its code alone is given once however often it is named,
/// and one the seat cannot see at all has its place and no more.
#[test]
fn a_card_named_again_is_the_same_row() {
    let mut asked = view();
    asked.told.as_mut().unwrap().words = 0;
    asked.chain.clear();
    let deck = |code: u32| Named { location: 6, position: 0, ..named(-1, code) };
    let other = Named { controller: 1, ..deck(SPELL) };
    // A card said to be the state's second, of another code, is not that one.
    let unlike = Named { location: 0, position: 0, ..named(1, TRAP) };
    asked.choices = [deck(SPELL), deck(TRAP), deck(SPELL), other, deck(0), unlike, named(1, MONSTER)]
        .map(|card| Offered { kind: 13, card: Some(card), members: vec![deck(TRAP)], description: 0 })
        .to_vec();
    let packed = pack(&asked, &features()).unwrap();
    assert_eq!(integers(of(&packed, "action_place")), [-1, -2, -1, -3, -4, -5, 2]);
    assert_eq!(integers(of(&packed, "action_member_place")), [-2; 7]);
    assert_eq!(integers(of(&packed, "named_card")), [SPELL, TRAP, SPELL, 0, TRAP].map(i64::from));
    assert_eq!(integers(of(&packed, "named_location")), [6, 6, 6, 6, 0]);
    assert_eq!(integers(of(&packed, "named_controller")), [0, 0, 1, 0, 0]);
    let known: Vec<f32> = numbers(of(&packed, "named_status")).chunks(STATUS).map(|row| row[0]).collect();
    assert_eq!(known, [1.0, 1.0, 1.0, 0.0, 1.0]);
    // With none, a row of nothing.
    asked.choices.truncate(1);
    asked.choices[0] = Offered { kind: 14, card: None, members: Vec::new(), description: 0 };
    let packed = pack(&asked, &features()).unwrap();
    assert_eq!((integers(of(&packed, "named_length")), integers(of(&packed, "named_card"))), (&[0][..], &[0][..]));
}

#[test]
fn options_and_declarations_are_told_apart() {
    let packed = pack(&view(), &features()).unwrap();
    // The engine's string 95; a card's string, which its effect's index tells.
    assert_eq!(integers(of(&packed, "action_option")), [96, 0]);
    let declaring = |declares: u8, values: [u64; 2]| {
        let mut asked = view();
        asked.told.as_mut().unwrap().declares = declares;
        for (choice, value) in asked.choices.iter_mut().zip(values) {
            choice.description = value;
        }
        integers(of(&pack(&asked, &features()).unwrap(), "action_option")).to_vec()
    };
    let races = declaring(declares::RACE, [DRAGON as u64, 1 << 40]);
    let attributes = declaring(declares::ATTRIBUTE, [LIGHT as u64, DARK as u64]);
    let numbers = declaring(declares::NUMBER, [4, 5]);
    let hundreds = declaring(declares::NUMBER, [1000, 1100]);
    let most = declaring(declares::NUMBER, [1 << 30, 40]);
    let mut all = [races, attributes, numbers, hundreds, most].concat();
    assert!(all.iter().all(|place| (1 + 2048..OPTIONS as i64).contains(place)));
    all.sort_unstable();
    all.dedup();
    assert_eq!(all.len(), 10);
    assert_eq!(declaring(declares::NOTHING, [5000, 2047]), [2048, 2048]);
}

#[test]
fn notes_are_rows_of_their_own() {
    let packed = pack(&view(), &features()).unwrap();
    assert_eq!(integers(of(&packed, "note_length")), [6]);
    assert_eq!(integers(of(&packed, "note_kind")), [2, 10, 13, 9, 1, 1]);
    assert_eq!(integers(of(&packed, "note_controller")), [1, 1, 0, 1, 0, 0]);
    let codes = [SPELL, 0, 0, 0, TRAP, XYZ].map(i64::from);
    assert_eq!(integers(of(&packed, "note_card")), codes);
    assert_eq!(integers(of(&packed, "note_location")), [0, 0, 0, 0, 4, 3]);
    assert_eq!(integers(of(&packed, "note_effect")), [3, 0, 0, 0, 1, 2]);
    let options = integers(of(&packed, "note_option"));
    assert_eq!((options[0], options[1], options[3]), (0, 1 + 2048 + 13, 1161));
    let scalars = numbers(of(&packed, "note_scalars"));
    let row = |index: usize| &scalars[index * NOTE_SCALARS..(index + 1) * NOTE_SCALARS];
    assert_eq!(row(1), [0.0, 0.0, 0.0, 0.0, 0.0, 4.0 / 32.0]);
    assert_eq!(row(2), [0.0, 0.0, 0.0, 1.0, 0.0625, 3.0 / 32.0]);
    assert_eq!(row(4), [1.0, 0.5, 0.0, 0.0, 0.0, 1.0 / 32.0]);
    assert_eq!(row(5), [1.0, 1.0, 1.0, 0.0, 0.0, 0.0]);
    let told = of(&packed, "told_scalars");
    assert_eq!((told.shape.as_slice(), numbers(told)), (&[TOLD_SCALARS][..], &[0.2, 0.0, 0.5, 0.001, 1.0][..]));
    // Only the latest are kept, and a view with none has one row of nothing.
    let mut many = view();
    let told = many.told.as_mut().unwrap();
    told.notes = (0..40).map(|index| note_of(note::ON_A_CARD, 0, index, 4, 0, 0)).collect();
    let packed = pack(&many, &features()).unwrap();
    assert_eq!(integers(of(&packed, "note_card")), (8..40).collect::<Vec<i64>>());
    many.told.as_mut().unwrap().notes.clear();
    let packed = pack(&many, &features()).unwrap();
    assert_eq!((integers(of(&packed, "note_length")), integers(of(&packed, "note_kind"))), (&[0][..], &[0][..]));
}

fn zero(array: &Array, from: usize, to: usize) -> bool {
    match &array.data {
        Data::I64(values) => values[from..to].iter().all(|value| *value == 0),
        Data::F32(values) => values[from..to].iter().all(|value| *value == 0.0),
        Data::Bool(values) => values[from..to].iter().all(|value| *value == 0),
    }
}

/// The part of a batch's array from `from` on, as long as `like` is.
fn part(array: &Array, from: usize, like: &Array) -> Array {
    let to = from + like.data.len();
    let data = match &array.data {
        Data::I64(values) => Data::I64(values[from..to].to_vec()),
        Data::F32(values) => Data::F32(values[from..to].to_vec()),
        Data::Bool(values) => Data::Bool(values[from..to].to_vec()),
    };
    Array { shape: like.shape.clone(), data }
}

/// Networks of different views play side by side: the batch of their
/// decisions gives each what its own would, and nothing in the arrays that
/// only the other's have.
#[test]
fn a_batch_takes_decisions_with_and_without_what_is_told() {
    let features = features();
    let full = pack(&view(), &features).unwrap();
    let plain = pack(&View { told: None, ..view() }, &features).unwrap();
    let mut short = View { told: None, ..view() };
    short.cards.truncate(2);
    short.choices.truncate(1);
    let short = pack(&short, &features).unwrap();
    let mixed = batch(&[&short, &full, &plain]).unwrap();
    // Those with the longest lists among them are as they are alone, and each
    // array one kind lacks holds nothing for it.
    let (alone, without) = (batch(&[&full]).unwrap(), batch(&[&plain]).unwrap());
    for (name, array) in &mixed.arrays {
        assert_eq!(array.shape[0], 3, "{name}");
        let each = array.data.len() / 3;
        for (row, own) in [(1, &alone), (2, &without)] {
            match own.arrays.iter().find(|(key, _)| key == name) {
                Some((_, own)) => assert_eq!(&part(array, row * each, own), own, "{name} of decision {row}"),
                None => assert!(zero(array, row * each, (row + 1) * each), "{name}: nothing for decision {row}"),
            }
        }
    }
    let all: Vec<&str> = mixed.arrays.iter().map(|(name, _)| name.as_str()).collect();
    for (name, _) in alone.arrays.iter().chain(&without.arrays) {
        assert_eq!(all.iter().filter(|key| *key == name).count(), 1, "{name}");
    }
    assert_eq!(all[..without.arrays.len()], without.arrays.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>());
    // The short one's rows are followed by zeros.
    assert_eq!(integers(together(&mixed, "state_lengths")), [2, 5, 5]);
    assert_eq!(integers(together(&mixed, "named_lengths")), [0, 2, 0]);
    assert_eq!(integers(together(&mixed, "note_lengths")), [0, 6, 0]);
    // Only decisions of one kind: only their arrays.
    assert!(alone.arrays.iter().all(|(name, _)| name != "action_card" && name != "context_status"));
    assert!(without.arrays.iter().all(|(name, _)| !name.starts_with("named_") && !name.ends_with("_place")));
    // A decision with some of its arrays only is refused, first or not.
    for whole in [&full, &plain] {
        let mut broken = whole.clone();
        broken.arrays.pop();
        assert!(batch(&[whole, &broken]).is_err());
        assert!(batch(&[&broken, whole]).is_err());
        assert!(batch(&[&broken]).is_err());
        let mut turned = whole.clone();
        turned.arrays.swap(0, 1);
        assert!(batch(&[whole, &turned]).is_err());
    }
}
