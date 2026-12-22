//! A decision as the arrays the policy reads, and batches of them.
//!
//! The model's input, defined here: the trainer builds every array its
//! network reads with this, and so does whatever else seats a checkpoint.
//! `tests/vectors.rs` holds it to what it made of the decisions of
//! `vectors/` when the input last changed on purpose.  It adds printed card
//! data, reads a card printed again under another passcode as the card it
//! prints (`Features::read_as`), and scales numbers; it decides nothing
//! about what a seat may see.

use std::collections::HashMap;
use std::sync::Arc;

use crate::features::{self, combat_value, Features, CATEGORIES, NUMERIC};
use crate::view::{self, came, declares, note, Told, View};
use crate::Result;

/// Cards a seat can be shown at once.
pub const MAX_CARDS: usize = 160;
pub const MAX_HISTORY: usize = 32;
pub const MAX_ACTION_MEMBERS: usize = 64;
/// What is known of a card where it lies, beside its printed data.
pub const STATUS: usize = 13;
/// The cards a decision is about, each in a slot of its own.
pub const CONTEXT: usize = 7;
pub const SCALARS: usize = 24;
pub const ACTION_SCALARS: usize = 8;
pub const HISTORY_SCALARS: usize = 2;

/// What else a player can tell ([`Told`]) is packed only where a view holds
/// it, in arrays of its own after the others.  Such a decision gives each card
/// once: in place of the arrays of a card that its question or an answer
/// names it has the card's place, a row of the state's cards counted from 1
/// or, of one known by its code alone, a row of the `named` cards counted
/// from 1 below zero, and 0 for none.  Of each of the state's cards:
pub const FACTS: usize = 18;
pub const MAX_NOTES: usize = 32;
pub const NOTE_SCALARS: usize = 6;
pub const TOLD_SCALARS: usize = 5;
/// The effects of a card a description may name: 0 for none, then by their
/// place among the card's strings, the last for the sixteenth and any after.
pub const EFFECTS: usize = 17;
/// What tells an option or a declaration from another where no card's string
/// does: 0 for nothing, then the engine's own strings by their number, the
/// races and the attributes by their bits, and numbers.
pub const OPTIONS: usize = (1 + STRINGS + RACES + ATTRIBUTES + NUMBERS) as usize;
const STRINGS: u64 = 2048;
const RACES: u64 = 64;
const ATTRIBUTES: u64 = 32;
const NUMBERS: u64 = 128;
/// Numbers up to this one have a place of their own; those above, Life
/// Points for the most part, one for each hundred.
const SMALL_NUMBERS: u64 = 40;

/// A description names a card's effect as the card's code shifted past its
/// index among that card's effects.
const EFFECT_INDEX_BITS: u32 = 20;

fn effect_index(description: u64) -> f32 {
    ((description & ((1 << EFFECT_INDEX_BITS) - 1)).min(15) as f64 / 15.0) as f32
}

fn names_an_effect(description: u64) -> f32 {
    if description >> EFFECT_INDEX_BITS != 0 {
        1.0
    } else {
        0.0
    }
}

/// The effect a description names, of [`EFFECTS`].
fn effect(description: u64) -> i64 {
    if description >> EFFECT_INDEX_BITS == 0 {
        return 0;
    }
    1 + (description & ((1 << EFFECT_INDEX_BITS) - 1)).min(EFFECTS as u64 - 2) as i64
}

/// What `value` is as one of `declares`, or a description that names no
/// card: of [`OPTIONS`].
fn option(declared: u8, value: u64) -> i64 {
    let bit = |most: u64| u64::from(value.trailing_zeros()).min(most - 1);
    let place = match declared {
        declares::RACE => 1 + STRINGS + bit(RACES),
        declares::ATTRIBUTE => 1 + STRINGS + RACES + bit(ATTRIBUTES),
        declares::NUMBER => {
            let number = if value > SMALL_NUMBERS { SMALL_NUMBERS + value / 100 } else { value };
            1 + STRINGS + RACES + ATTRIBUTES + number.min(NUMBERS - 1)
        }
        _ if value == 0 || value >> EFFECT_INDEX_BITS != 0 => 0,
        _ => 1 + value.min(STRINGS - 1),
    };
    place as i64
}

fn flag(on: bool) -> f32 {
    if on {
        1.0
    } else {
        0.0
    }
}

/// `min(value, most) / most`, worked out in 64 bits and kept in 32, as the
/// input was first written (in Python).
fn capped(value: u64, most: u64) -> f32 {
    (value.min(most) as f64 / most as f64) as f32
}

/// The location, as a view numbers them, of a card under a monster: the one
/// the arrays tell from the others.
const UNDER: u8 = 8;

/// The numbers of an array.
#[derive(Clone, Debug, PartialEq)]
pub enum Data {
    I64(Vec<i64>),
    F32(Vec<f32>),
    /// 0 or 1 a value, as NumPy keeps a `bool`.
    Bool(Vec<u8>),
}

impl Data {
    pub fn kind(&self) -> &'static str {
        match self {
            Data::I64(_) => "int64",
            Data::F32(_) => "float32",
            Data::Bool(_) => "bool",
        }
    }

    pub fn len(&self) -> usize {
        match self {
            Data::I64(values) => values.len(),
            Data::F32(values) => values.len(),
            Data::Bool(values) => values.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn as_ptr(&self) -> *const u8 {
        match self {
            Data::I64(values) => values.as_ptr().cast(),
            Data::F32(values) => values.as_ptr().cast(),
            Data::Bool(values) => values.as_ptr(),
        }
    }

    /// As many zeros, of the same type.
    fn zeros(&self, count: usize) -> Data {
        match self {
            Data::I64(_) => Data::I64(vec![0; count]),
            Data::F32(_) => Data::F32(vec![0.0; count]),
            Data::Bool(_) => Data::Bool(vec![0; count]),
        }
    }

    /// Copy `count` values of `from`, starting at `source`, to `target` here.
    fn copy(&mut self, target: usize, from: &Data, source: usize, count: usize) {
        match (self, from) {
            (Data::I64(to), Data::I64(from)) => {
                to[target..target + count].copy_from_slice(&from[source..source + count])
            }
            (Data::F32(to), Data::F32(from)) => {
                to[target..target + count].copy_from_slice(&from[source..source + count])
            }
            (Data::Bool(to), Data::Bool(from)) => {
                to[target..target + count].copy_from_slice(&from[source..source + count])
            }
            _ => unreachable!("an array keeps its type from one decision to the next"),
        }
    }
}

/// Numbers with a shape, in row-major order.
#[derive(Clone, Debug, PartialEq)]
pub struct Array {
    pub shape: Vec<usize>,
    pub data: Data,
}

impl Array {
    fn new(shape: &[usize], data: Data) -> Arc<Array> {
        debug_assert_eq!(shape.iter().product::<usize>(), data.len());
        Arc::new(Array { shape: shape.to_vec(), data })
    }

    fn scalar(value: i64) -> Arc<Array> {
        Array::new(&[1], Data::I64(vec![value]))
    }

    /// The values of one entry along the first axes `axes`.
    fn stride(&self, axes: usize) -> usize {
        self.shape[axes..].iter().product()
    }
}

/// Rows of card arrays, filled one card at a time.
struct Cards {
    count: usize,
    card: Vec<i64>,
    location: Vec<i64>,
    position: Vec<i64>,
    controller: Vec<i64>,
    categories: Vec<i64>,
    numeric: Vec<f32>,
    status: Vec<f32>,
}

/// A card a choice, the question or the state of play names.
struct Reference {
    /// Its place among the cards of the view, or -1.
    card: i64,
    code: u32,
    controller: u8,
    location: u8,
    position: u8,
}

impl Reference {
    /// The row of the card among `cards`, the view's, where it is one of them.
    fn row(&self, cards: &[view::Card]) -> Option<usize> {
        let index = usize::try_from(self.card).ok()?;
        (cards.get(index)?.code == self.code).then_some(index)
    }
}

impl From<&view::Named> for Reference {
    fn from(named: &view::Named) -> Self {
        Reference {
            card: i64::from(named.card),
            code: named.code,
            controller: named.controller,
            location: named.location,
            position: named.position,
        }
    }
}

impl Cards {
    fn new(count: usize) -> Cards {
        Cards {
            count,
            card: vec![0; count],
            location: vec![0; count],
            position: vec![0; count],
            controller: vec![0; count],
            categories: vec![0; count * CATEGORIES],
            numeric: vec![0.0; count * NUMERIC],
            status: vec![0.0; count * STATUS],
        }
    }

    fn printed(&mut self, row: usize, code: u32, features: &Features) {
        let printed = features.printed(code);
        self.categories[row * CATEGORIES..(row + 1) * CATEGORIES].copy_from_slice(&printed.categories);
        self.numeric[row * NUMERIC..(row + 1) * NUMERIC].copy_from_slice(&printed.numeric);
    }

    /// A card of the view, where it lies and as it is now.
    fn put(&mut self, row: usize, card: &view::Card, features: &Features) {
        let code = features.read_as(card.code);
        self.card[row] = i64::from(code);
        self.location[row] = i64::from(card.location);
        self.position[row] = i64::from(card.position);
        self.controller[row] = i64::from(card.controller);
        // What happens to a card is seen even when the card is not.
        self.status[row * STATUS..(row + 1) * STATUS].copy_from_slice(&[
            flag(card.code != 0),
            capped(u64::from(card.level), 12),
            flag(card.can_attack),
            capped(u64::from(card.battles), 3),
            capped(u64::from(card.counters), 10),
            flag(card.coin == 1),
            flag(card.coin == 2),
            flag(card.selected),
            flag(card.attacking),
            flag(card.attacked),
            flag(card.event),
            flag(card.chained),
            flag(card.targeted),
        ]);
        if card.code == 0 {
            return;
        }
        self.printed(row, code, features);
        // Current ATK and DEF replace the printed ones.
        self.numeric[row * NUMERIC] = combat_value(i64::from(card.attack));
        self.numeric[row * NUMERIC + 1] = combat_value(i64::from(card.defense));
    }

    /// What a card is now, where an effect made it something else than is
    /// printed on it: whether one did.
    fn put_current(&mut self, row: usize, facts: &view::Facts) -> bool {
        if facts.kind == 0 || self.card[row] == 0 {
            return false;
        }
        let race = i64::try_from(facts.race).unwrap_or(0);
        let now = features::row(i64::from(facts.kind), 0, 0, 0, race, i64::from(facts.attribute), 0);
        let kind = &mut self.categories[row * CATEGORIES..][features::KIND];
        let flags = &mut self.numeric[row * NUMERIC..][features::KIND_FLAGS];
        let (kind_now, flags_now) = (&now.categories[features::KIND], &now.numeric[features::KIND_FLAGS]);
        let changed = kind != kind_now || flags != flags_now;
        kind.copy_from_slice(kind_now);
        flags.copy_from_slice(flags_now);
        changed
    }

    /// A named card: the card of the view when it is one of those, else what
    /// its code alone says.
    fn put_named(&mut self, row: usize, named: &Reference, cards: &[view::Card], features: &Features) {
        match named.row(cards) {
            Some(index) => self.put(row, &cards[index], features),
            None => self.put_code(row, named, features),
        }
    }

    /// A card known by its code alone.
    fn put_code(&mut self, row: usize, named: &Reference, features: &Features) {
        let code = features.read_as(named.code);
        self.card[row] = i64::from(code);
        self.location[row] = i64::from(named.location);
        self.position[row] = i64::from(named.position);
        self.controller[row] = i64::from(named.controller);
        if named.code != 0 {
            self.printed(row, code, features);
            self.status[row * STATUS] = 1.0;
        }
    }

    /// The seven arrays, each with the shape `shape` before its own columns.
    fn named(self, prefix: &'static str, shape: &[usize], into: &mut Vec<(String, Arc<Array>)>) {
        debug_assert_eq!(shape.iter().product::<usize>(), self.count);
        let with = |columns: usize| [shape, &[columns][..]].concat();
        into.push((format!("{prefix}card"), Array::new(shape, Data::I64(self.card))));
        into.push((format!("{prefix}location"), Array::new(shape, Data::I64(self.location))));
        into.push((format!("{prefix}position"), Array::new(shape, Data::I64(self.position))));
        into.push((format!("{prefix}controller"), Array::new(shape, Data::I64(self.controller))));
        into.push((format!("{prefix}categories"), Array::new(&with(CATEGORIES), Data::I64(self.categories))));
        into.push((format!("{prefix}numeric"), Array::new(&with(NUMERIC), Data::F32(self.numeric))));
        into.push((format!("{prefix}status"), Array::new(&with(STATUS), Data::F32(self.status))));
    }
}

/// The cards a view's question and answers name.
struct Named<'a> {
    cards: &'a [view::Card],
    features: &'a Features,
    /// Those that are none of the view's cards, each once, and the row of
    /// each, counted from 1.
    alone: Vec<Reference>,
    rows: HashMap<(u32, u8, u8, u8), i64>,
}

impl<'a> Named<'a> {
    fn new(cards: &'a [view::Card], features: &'a Features) -> Named<'a> {
        Named { cards, features, alone: Vec::new(), rows: HashMap::new() }
    }

    /// Where a card is: its row among the view's, counted from 1, or below
    /// zero its row among those known by their code alone.
    fn place(&mut self, named: Reference) -> i64 {
        if let Some(index) = named.row(self.cards) {
            return index as i64 + 1;
        }
        let next = self.alone.len() as i64 + 1;
        let row = *self.rows.entry((named.code, named.controller, named.location, named.position)).or_insert(next);
        if row == next {
            self.alone.push(named);
        }
        -row
    }

    /// The cards known by their code alone, and how many they are.
    fn packed(self, into: &mut Vec<(String, Arc<Array>)>) {
        let mut rows = Cards::new(self.alone.len().max(1));
        for (row, named) in self.alone.iter().enumerate() {
            rows.put_code(row, named, self.features);
        }
        let count = rows.count;
        rows.named("named_", &[count], into);
        into.push(("named_length".to_owned(), Array::scalar(self.alone.len() as i64)));
    }
}

/// Slots of cards the question or its answers name: each card as it lies, or
/// its place where the view holds what else a player can tell.
enum Slots {
    Cards(Cards),
    Places(Vec<i64>),
}

impl Slots {
    fn new(count: usize, told: bool) -> Slots {
        if told {
            Slots::Places(vec![0; count])
        } else {
            Slots::Cards(Cards::new(count))
        }
    }

    fn put(&mut self, slot: usize, card: Reference, named: &mut Named) {
        match self {
            Slots::Cards(rows) => rows.put_named(slot, &card, named.cards, named.features),
            Slots::Places(places) => places[slot] = named.place(card),
        }
    }

    /// The seven arrays of the cards, or the one of their places.
    fn named(self, prefix: &'static str, shape: &[usize], into: &mut Vec<(String, Arc<Array>)>) {
        match self {
            Slots::Cards(rows) => rows.named(prefix, shape, into),
            Slots::Places(places) => into.push((format!("{prefix}place"), Array::new(shape, Data::I64(places)))),
        }
    }
}

/// One decision: its arrays by name, in a fixed order.
#[derive(Clone, Debug, Default)]
pub struct Packed {
    pub arrays: Vec<(String, Arc<Array>)>,
}

impl Packed {
    fn at(&self, place: usize) -> &Array {
        &self.arrays[place].1
    }

    /// Whether the decision holds what else a player can tell; none where it
    /// is not whole.
    fn told(&self) -> Option<bool> {
        match self.arrays.last()?.0.as_str() {
            "history_length" => Some(false),
            "note_length" => Some(true),
            _ => None,
        }
    }
}

/// The cards the decision is about, each in its slot.
fn context(view: &View, named: &mut Named, into: &mut Vec<(String, Arc<Array>)>) {
    let cards = named.cards;
    let mut rows = Slots::new(CONTEXT, view.told.is_some());
    let mut mask = vec![0u8; CONTEXT];
    let mut put = |slot: usize, card: Option<Reference>| {
        let Some(card) = card else { return };
        if card.card < 0 && card.code == 0 {
            return;
        }
        rows.put(slot, card, named);
        mask[slot] = 1;
    };
    let flagged = |flag: fn(&view::Card) -> bool| {
        cards.iter().position(flag).map(|index| Reference {
            card: index as i64,
            code: cards[index].code,
            controller: 0,
            location: 0,
            position: 0,
        })
    };
    let link = |position: usize| {
        let entry = view.chain.len().checked_sub(position).map(|index| &view.chain[index])?;
        Some(Reference {
            card: i64::from(entry.source),
            code: entry.code,
            controller: entry.controller,
            location: 0,
            position: 0,
        })
    };
    put(0, link(1));
    put(1, link(2));
    put(2, flagged(|card| card.attacking));
    put(3, flagged(|card| card.attacked));
    put(
        4,
        view.events.first().map(|event| Reference {
            card: i64::from(event.card),
            code: event.code,
            controller: event.controller,
            location: event.location,
            position: 0,
        }),
    );
    // A question that names no card may be asked in a card's own words.
    let asking = view.told.as_ref().map_or(0, |told| (told.words >> EFFECT_INDEX_BITS) as u32);
    let subject = if view.question.subject != 0 { view.question.subject } else { asking };
    put(5, (subject != 0).then_some(Reference { card: -1, code: subject, controller: 0, location: 0, position: 0 }));
    put(6, view.acting.as_ref().map(Reference::from));
    rows.named("context_", &[CONTEXT], into);
    into.push(("context_mask".to_owned(), Array::new(&[CONTEXT], Data::Bool(mask))));
}

/// What a player can tell of each of the state's cards, the numbers of its
/// row among `rows`; and of each that lies under another or holds to it, its
/// row and the other's, counted from 1.
fn facts(cards: &[view::Card], told: &Told, changed: &[bool], into: &mut Vec<(String, Arc<Array>)>) {
    let rows = changed.len();
    let mut numbers = vec![0f32; rows * FACTS];
    let (mut holding, mut hosts) = (Vec::new(), Vec::new());
    // The cards under each, and those equipped or holding to it.
    let mut held = vec![[0u64; 2]; rows];
    let host = |facts: &view::Facts| usize::try_from(facts.holds).ok().filter(|host| *host < cards.len());
    for (row, (card, facts)) in cards.iter().zip(&told.cards).enumerate() {
        if let Some(host) = host(facts) {
            holding.push(row as i64 + 1);
            hosts.push(host as i64 + 1);
            held[host][usize::from(card.location != UNDER)] += 1;
        }
    }
    for (row, (facts, [under, attached])) in told.cards.iter().zip(&held).enumerate().take(cards.len()) {
        numbers[row * FACTS..(row + 1) * FACTS].copy_from_slice(&[
            flag(facts.turns == 0),
            capped(facts.turns.max(0) as u64, 8),
            flag(facts.came == came::SET),
            flag(facts.came == came::NORMAL_SUMMONED),
            flag(facts.came == came::SPECIAL_SUMMONED),
            flag(facts.came == came::FLIP_SUMMONED),
            flag(facts.summoned),
            flag(facts.turned),
            flag(facts.negated),
            capped(*under, 5),
            capped(*attached, 3),
            flag(host(facts).is_some()),
            capped(u64::from(facts.used), 3),
            flag(facts.foreign),
            flag(facts.seen),
            flag(changed[row]),
            capped(u64::from(facts.words), 3),
            capped(u64::from(facts.count), 5),
        ]);
    }
    into.push(("state_fact".to_owned(), Array::new(&[rows, FACTS], Data::F32(numbers))));
    for (name, mut column) in [("hold_card", holding), ("hold_host", hosts)] {
        column.resize(column.len().max(1), 0);
        into.push((name.to_owned(), Array::new(&[column.len()], Data::I64(column))));
    }
}

/// What a player keeps in mind, one row a note.
fn notes(told: &Told, features: &Features, into: &mut Vec<(String, Arc<Array>)>) {
    let kept = &told.notes[told.notes.len().saturating_sub(MAX_NOTES)..];
    let count = kept.len().max(1);
    let mut whole = [(); 6].map(|_| vec![0i64; count]);
    let mut scalars = vec![0f32; count * NOTE_SCALARS];
    for (row, told) in kept.iter().enumerate() {
        let declared = match told.kind {
            note::RACE | note::DECLARED_RACE => option(declares::RACE, told.value),
            note::ATTRIBUTE | note::DECLARED_ATTRIBUTE => option(declares::ATTRIBUTE, told.value),
            note::NUMBER | note::DECLARED_NUMBER | note::TURNS | note::ROLLED => option(declares::NUMBER, told.value),
            _ => option(declares::NOTHING, told.description),
        };
        let numbers = [
            i64::from(told.kind),
            i64::from(told.controller),
            i64::from(features.read_as(told.code)),
            i64::from(told.location),
            effect(told.description),
            declared,
        ];
        for (column, number) in whole.iter_mut().zip(numbers) {
            column[row] = number;
        }
        // Races and attributes are told by their bits, not by how large they are.
        let number = matches!(told.kind, note::NUMBER | note::DECLARED_NUMBER | note::TURNS | note::ROLLED);
        let value = if number { told.value } else { 0 };
        scalars[row * NOTE_SCALARS..(row + 1) * NOTE_SCALARS].copy_from_slice(&[
            flag(told.link != 0),
            if told.link == 0 { 0.0 } else { (1.0 / f64::from(told.link)) as f32 },
            flag(told.negated),
            capped(value, 16),
            capped(value, 8000),
            capped((kept.len() - 1 - row) as u64, MAX_NOTES as u64),
        ]);
    }
    let names = ["note_kind", "note_controller", "note_card", "note_location", "note_effect", "note_option"];
    for (name, column) in names.into_iter().zip(whole) {
        into.push((name.to_owned(), Array::new(&[count], Data::I64(column))));
    }
    into.push(("note_scalars".to_owned(), Array::new(&[count, NOTE_SCALARS], Data::F32(scalars))));
    into.push(("note_length".to_owned(), Array::scalar(kept.len() as i64)));
}

/// The arrays of one decision.
pub fn pack(view: &View, features: &Features) -> Result<Packed> {
    let cards = &view.cards[..view.cards.len().min(MAX_CARDS)];
    let told = view.told.as_ref();
    let mut named = Named::new(cards, features);
    let mut state = Cards::new(cards.len().max(1));
    let mut changed = vec![false; state.count];
    for (row, card) in cards.iter().enumerate() {
        state.put(row, card, features);
        if let Some(facts) = told.and_then(|told| told.cards.get(row)) {
            changed[row] = state.put_current(row, facts);
        }
    }

    let question = &view.question;
    let piles = &view.piles;
    let toss = view.coin_toss.unwrap_or([0, 0]);
    let pile = |count: u32, most: f64| (f64::from(count) / most) as f32;
    let scalars = vec![
        (f64::from(view.life_points[0]) / 8000.0) as f32,
        (f64::from(view.life_points[1]) / 8000.0) as f32,
        (f64::from(view.turn) / 100.0) as f32,
        (view.chain.len() as f64 / 16.0) as f32,
        pile(piles[1][1], 10.0),
        pile(piles[0][0], 60.0),
        pile(piles[0][1], 60.0),
        1.0,
        match view.turn_player {
            player if player < 0 => 0.0,
            0 => 1.0,
            _ => -1.0,
        },
        pile(piles[4][0], 15.0),
        pile(piles[4][1], 15.0),
        pile(piles[1][0], 10.0),
        pile(piles[2][0], 60.0),
        pile(piles[2][1], 60.0),
        pile(piles[3][0], 60.0),
        pile(piles[3][1], 60.0),
        flag(view.summon_used),
        capped(u64::from(question.minimum), 10),
        capped(u64::from(question.maximum), 10),
        flag(question.forced),
        flag(question.triggers),
        capped(u64::from(toss[0]), 3),
        capped(u64::from(toss[1]), 3),
        capped(view.step as u64, 10),
    ];
    debug_assert_eq!(scalars.len(), SCALARS);

    let choices = &view.choices;
    if choices.is_empty() {
        return Err("a decision offers at least one answer".into());
    }
    let count = choices.len();
    let width = choices.iter().map(|choice| choice.members.len()).max().unwrap_or(0).clamp(1, MAX_ACTION_MEMBERS);
    let mut actions = Slots::new(count, told.is_some());
    let mut action_kind = vec![0i64; count];
    let mut action_scalars = vec![0f32; count * ACTION_SCALARS];
    let mut members = Slots::new(count * width, told.is_some());
    let mut member_value = vec![0i64; count * width];
    let mut member_order = vec![0f32; count * width];
    let mut member_mask = vec![0u8; count * width];
    for (row, choice) in choices.iter().enumerate() {
        action_kind[row] = i64::from(choice.kind);
        let mut value = 0i64;
        if let Some(card) = &choice.card {
            actions.put(row, Reference::from(card), &mut named);
            value = card.value;
        }
        action_scalars[row * ACTION_SCALARS..(row + 1) * ACTION_SCALARS].copy_from_slice(&[
            flag(choice.card.is_some()),
            flag(choice.card.as_ref().is_some_and(|named| named.required)),
            ((value & 0xffff).min(16) as f64 / 16.0) as f32,
            (((value >> 16) & 0xffff).min(16) as f64 / 16.0) as f32,
            capped(choice.members.len() as u64, 8),
            effect_index(choice.description),
            names_an_effect(choice.description),
            1.0,
        ]);
        for (column, member) in choice.members.iter().take(MAX_ACTION_MEMBERS).enumerate() {
            let place = row * width + column;
            members.put(place, Reference::from(member), &mut named);
            member_value[place] = member.value;
            member_order[place] = (column as f64 / MAX_ACTION_MEMBERS as f64) as f32;
            member_mask[place] = 1;
        }
    }

    let history = &view.history[view.history.len().saturating_sub(MAX_HISTORY)..];
    let past = history.len().max(1);
    let mut history_card = vec![0i64; past];
    let mut history_location = vec![0i64; past];
    let mut history_kind = vec![0i64; past];
    let mut history_scalars = vec![0f32; past * HISTORY_SCALARS];
    for (row, answer) in history.iter().enumerate() {
        history_card[row] = i64::from(features.read_as(answer.code));
        history_location[row] = i64::from(answer.location);
        history_kind[row] = i64::from(answer.kind);
        history_scalars[row * HISTORY_SCALARS] = effect_index(answer.description);
        history_scalars[row * HISTORY_SCALARS + 1] = 1.0;
    }

    let mut arrays = Vec::with_capacity(64);
    let mut put = |name: &str, array: Arc<Array>| arrays.push((name.to_owned(), array));
    put("state_length", Array::scalar(cards.len() as i64));
    let rows = state.count;
    state.named("state_", &[rows], &mut arrays);
    context(view, &mut named, &mut arrays);
    let mut put = |name: &str, array: Arc<Array>| arrays.push((name.to_owned(), array));
    put("phase", Array::scalar(i64::from(view.phase)));
    put("decision_kind", Array::scalar(i64::from(question.kind)));
    put("decision_hint", Array::scalar(i64::from(question.hint)));
    put("scalars", Array::new(&[SCALARS], Data::F32(scalars)));
    put("action_kind", Array::new(&[count], Data::I64(action_kind)));
    actions.named("action_", &[count], &mut arrays);
    arrays.push(("action_scalars".to_owned(), Array::new(&[count, ACTION_SCALARS], Data::F32(action_scalars))));
    members.named("action_member_", &[count, width], &mut arrays);
    let mut put = |name: &str, array: Arc<Array>| arrays.push((name.to_owned(), array));
    put("action_member_value", Array::new(&[count, width], Data::I64(member_value)));
    put("action_member_order", Array::new(&[count, width], Data::F32(member_order)));
    put("action_member_mask", Array::new(&[count, width], Data::Bool(member_mask)));
    put("history_card", Array::new(&[past], Data::I64(history_card)));
    put("history_location", Array::new(&[past], Data::I64(history_location)));
    put("history_kind", Array::new(&[past], Data::I64(history_kind)));
    put("history_scalars", Array::new(&[past, HISTORY_SCALARS], Data::F32(history_scalars)));
    put("history_length", Array::scalar(history.len() as i64));

    let Some(told) = told else { return Ok(Packed { arrays }) };
    facts(cards, told, &changed, &mut arrays);
    named.packed(&mut arrays);
    let mut put = |name: &str, array: Arc<Array>| arrays.push((name.to_owned(), array));
    // The effects of the last two links, and which of its words a card asks in.
    let link = |position: usize| told.links.len().checked_sub(position).map_or(0, |index| effect(told.links[index]));
    let asked = [link(1), link(2), 0, 0, 0, effect(told.words), 0];
    put("context_effect", Array::new(&[CONTEXT], Data::I64(asked.to_vec())));
    let options = choices.iter().map(|choice| option(told.declares, choice.description)).collect();
    put("action_option", Array::new(&[count], Data::I64(options)));
    let sum = u64::try_from(told.sum).unwrap_or(0);
    let scalars = vec![
        capped(u64::from(told.activated[0]), 10),
        capped(u64::from(told.activated[1]), 10),
        capped(sum, 16),
        capped(sum, 8000),
        flag(told.exact),
    ];
    put("told_scalars", Array::new(&[TOLD_SCALARS], Data::F32(scalars)));
    notes(told, features, &mut arrays);
    Ok(Packed { arrays })
}

/// Packed decisions padded into one batch: the tensors the model is given.
#[derive(Debug)]
pub struct Batch {
    pub arrays: Vec<(String, Array)>,
}

/// The lists whose length differs from one decision to the next: the start of
/// the names of their arrays, and one of those.
const LISTS: [(&str, &str); 6] = [
    ("state", "state_card"),
    ("action", "action_kind"),
    ("history", "history_card"),
    ("hold", "hold_card"),
    ("named", "named_card"),
    ("note", "note_kind"),
];

/// The lengths a decision tells, and what a batch calls them.
const LENGTHS: [(&str, &str); 4] = [
    ("state_length", "state_lengths"),
    ("history_length", "history_lengths"),
    ("named_length", "named_lengths"),
    ("note_length", "note_lengths"),
];

/// An array of a batch: as one of its decisions has it, and where it lies in
/// a decision without what else a player can tell and in one with it, the
/// same place in every one of either.
struct Column<'a> {
    name: &'a str,
    like: &'a Array,
    places: [Option<usize>; 2],
}

/// The decisions of a batch, and whether each holds what else a player can
/// tell.
struct Items<'a> {
    items: &'a [&'a Packed],
    told: Vec<bool>,
}

impl<'a> Items<'a> {
    /// The arrays of either kind of decision among them, those of one without
    /// what else a player can tell first.
    fn columns(&self) -> Vec<Column<'a>> {
        let mut columns: Vec<Column> = Vec::new();
        for told in [false, true] {
            let Some(first) = self.told.iter().position(|each| *each == told) else { continue };
            for (place, (name, like)) in self.items[first].arrays.iter().enumerate() {
                let column = columns.iter().position(|column| column.name == name).unwrap_or_else(|| {
                    columns.push(Column { name, like, places: [None; 2] });
                    columns.len() - 1
                });
                columns[column].places[usize::from(told)] = Some(place);
            }
        }
        columns
    }

    /// The array `column` of every decision that has it, by its row.
    fn of<'b>(&'b self, column: &'b Column) -> impl Iterator<Item = (usize, &'a Array)> + 'b {
        let rows = self.items.iter().zip(&self.told).enumerate();
        rows.filter_map(|(row, (item, told))| Some((row, item.at(column.places[usize::from(*told)]?))))
    }
}

/// Pad already packed decisions into one batch.  Where some hold what else a
/// player can tell and some do not, as those of networks trained on
/// different views, the batch has the arrays of both, each 0 for the
/// decisions that have none of it.
pub fn batch(items: &[&Packed]) -> Result<Batch> {
    if items.is_empty() {
        return Err("cannot batch an empty list of decisions".into());
    }
    // An array is looked for once and then taken by its place, which is the
    // same in every decision of its kind.
    let mut firsts: [Option<&Packed>; 2] = [None; 2];
    let mut told = Vec::with_capacity(items.len());
    for item in items {
        let kind = item.told();
        let first = *firsts[usize::from(kind == Some(true))].get_or_insert(item);
        let alike = item.arrays.len() == first.arrays.len() && item.arrays.iter().zip(&first.arrays).all(|(a, b)| a.0 == b.0);
        let Some(kind) = kind.filter(|_| alike) else {
            return Err("the decisions of a batch have the same arrays, in the same order".into());
        };
        told.push(kind);
    }
    let items = Items { items, told };
    let columns = items.columns();
    let column = |name: &str| columns.iter().find(|column| column.name == name);
    let count = items.told.len();
    let longest = |name: &str, axis: usize| {
        column(name).and_then(|column| items.of(column).map(|(_, array)| array.shape[axis]).max()).unwrap_or(0)
    };
    let widths = LISTS.map(|(_, name)| longest(name, 0));
    let actions = longest("action_kind", 0);
    let members = longest("action_member_mask", 1);

    // Pad the first axis of each decision's array to `width`.
    let padded = |column: &Column, width: usize| {
        let like = column.like;
        let stride = like.stride(1);
        let mut data = like.data.zeros(count * width * stride);
        for (index, value) in items.of(column) {
            data.copy(index * width * stride, &value.data, 0, value.data.len());
        }
        Array { shape: [&[count, width][..], &like.shape[1..]].concat(), data }
    };
    // Pad the action and member axes of each decision's array.
    let padded_members = |column: &Column| {
        let like = column.like;
        let stride = like.stride(2);
        let mut data = like.data.zeros(count * actions * members * stride);
        for (index, value) in items.of(column) {
            let (rows, columns) = (value.shape[0], value.shape[1]);
            for row in 0..rows {
                data.copy(
                    ((index * actions + row) * members) * stride,
                    &value.data,
                    row * columns * stride,
                    columns * stride,
                );
            }
        }
        Array { shape: [&[count, actions, members][..], &like.shape[2..]].concat(), data }
    };
    let stacked = |column: &Column| {
        let like = column.like;
        let stride = like.data.len();
        let mut data = like.data.zeros(count * stride);
        for (index, value) in items.of(column) {
            data.copy(index * stride, &value.data, 0, stride);
        }
        Array { shape: [&[count][..], &like.shape[..]].concat(), data }
    };
    // One number a decision.
    let single = |column: &Column| {
        let mut numbers = vec![0; count];
        for (index, value) in items.of(column) {
            let Data::I64(values) = &value.data else { unreachable!("{} is a whole number", column.name) };
            numbers[index] = values[0];
        }
        Array { shape: vec![count], data: Data::I64(numbers) }
    };

    let known = |name: &str| column(name).expect("every decision has it");
    let mut mask = vec![0u8; count * actions];
    for (index, offered) in items.of(known("action_kind")) {
        mask[index * actions..index * actions + offered.shape[0]].fill(1);
    }
    let mut arrays = vec![
        ("state_lengths".to_owned(), single(known("state_length"))),
        ("history_lengths".to_owned(), single(known("history_length"))),
        ("action_mask".to_owned(), Array { shape: vec![count, actions], data: Data::Bool(mask) }),
        ("phase".to_owned(), single(known("phase"))),
        ("decision_kind".to_owned(), single(known("decision_kind"))),
        ("decision_hint".to_owned(), single(known("decision_hint"))),
        ("scalars".to_owned(), stacked(known("scalars"))),
    ];
    for column in &columns {
        let length = LENGTHS.iter().find(|(length, _)| *length == column.name);
        let name = length.map_or(column.name, |(_, name)| name);
        if arrays.iter().any(|(key, _)| key == name) {
            continue;
        }
        let array = if length.is_some() {
            single(column)
        } else if name.starts_with("context_") || name == "told_scalars" {
            stacked(column)
        } else if name.starts_with("action_member_") {
            padded_members(column)
        } else {
            let list = LISTS
                .iter()
                .position(|(list, _)| name.strip_prefix(list).is_some_and(|rest| rest.starts_with('_')))
                .ok_or_else(|| format!("{name} belongs to no list of the input"))?;
            padded(column, widths[list])
        };
        arrays.push((name.to_owned(), array));
    }
    Ok(Batch { arrays })
}
