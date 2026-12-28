//! What a player can tell of a duel beyond what lies on the table.
//!
//! An observation shows the cards where they lie.  A player also keeps in
//! mind what was done: when a card came to lie where it does and how, what
//! was activated this turn, which monster a trap holds, the words and the
//! turns on a card, whose a card is, which of its own cards the other player
//! has seen.  The engine says all of it in its messages, each thing once,
//! and an [`Account`] keeps it for a seat from the messages that seat is
//! given and nothing else.
//!
//! A card is followed by its number in the seat's projection
//! (`ygo_policies_ocgcore::projection::Card::id`), which goes with it from
//! place to place, so that what was said of it is found where it lies now.
//! The duel's own projection, with nothing hidden, numbers the cards alike:
//! an account tells of a view made of either.
//!
//! Only a network trained on it is shown it ([`Told`]): no pilot reads it,
//! and nothing here enters what a seat is offered.

use ygo_policies::cards::CardDatabase;
use ygo_policies::model::{CardRef, Decision, DecisionKind, Hint, Location, Observation};
use ygo_policies_ocgcore::message::{self, Message};
use ygo_policies_ocgcore::projection::{location_of, Card, Projection};
use ygo_policies_ocgcore::redact::{filter_update, redact};
use ygo_policies_ocgcore::wire::{card_hint, hint, location, player_hint, position, Loc, Result};

use crate::trail::Trail;
use crate::view::{self, came, declares, note, Facts, Note, Told, View};

/// A description names a card's string as the card's code before its index.
const STRING_BITS: u32 = 20;

/// The engine's own words on a card of a hand that belongs to the other player.
const NOT_ITS_OWN: u64 = 67;

fn card_of(description: u64) -> u32 {
    (description >> STRING_BITS) as u32
}

/// What was done to a card, and by it, where it lies.
#[derive(Clone, Copy, Debug, Default)]
struct Known {
    /// The turn it came to lie there, where that can be told.
    since: Option<u32>,
    /// The turn it was last Summoned, and its battle position last changed.
    summoned: Option<u32>,
    turned: Option<u32>,
    came: u8,
    /// The player it belongs to, where that was seen.
    owner: Option<u8>,
    /// Its activations in the turn of the first number: the second.
    used: (u32, u32),
}

/// An effect or a card activated this turn.
#[derive(Clone, Debug)]
struct Activation {
    card: u32,
    code: u32,
    player: u8,
    description: u64,
    negated: bool,
}

/// A link of the current chain: the cards it began at and aims at, wherever
/// they went since.
#[derive(Clone, Debug)]
struct Linked {
    card: u32,
    targets: Vec<u32>,
    /// Its place among the turn's activations, where it is one of those.
    activation: usize,
}

/// What a player chose, declared or rolled this turn.
#[derive(Clone, Debug)]
struct Said {
    kind: u8,
    player: u8,
    code: u32,
    description: u64,
    value: u64,
}

/// What a seat can tell of its duel.  A copy goes on as the account would.
#[derive(Clone, Debug, Default)]
pub struct Account {
    turn: u32,
    /// By a card's number.
    cards: Vec<Known>,
    /// A card, and the one it is equipped to or its effect holds to.
    holding: Vec<(u32, u32)>,
    /// A card, and words shown on it.
    words: Vec<(u32, u64)>,
    /// A card, what was counted or named for it, and how many or which.
    counts: Vec<(u32, u8, u64)>,
    /// A player, and words shown on them.
    players: Vec<(u8, u64)>,
    activations: Vec<Activation>,
    said: Vec<Said>,
    chain: Vec<Linked>,
    /// The link that resolves.
    resolving: Option<usize>,
    /// The cards being Summoned, in the projection's order of them.
    summoning: Vec<u32>,
    /// The card of the command the current transaction began with.
    acting: u32,
    /// What the question being asked is about, where its decision does not say.
    declares: u8,
    sum: Option<(i64, bool)>,
    /// The table as the other player sees it, from what this seat is given:
    /// which of the seat's own cards that player was shown.
    other: Projection,
}

/// The card at `at`, in a hand, a pile or a zone, or under a monster.
fn card_at(projection: &Projection, at: Loc) -> Option<&Card> {
    let lies = projection.card(at.controller, location_of(at.location & !location::OVERLAY), at.sequence)?;
    if at.location & location::OVERLAY == 0 {
        return Some(lies);
    }
    lies.materials.get(at.position as usize)
}

fn number_at(projection: &Projection, at: Loc) -> u32 {
    card_at(projection, at).map_or(0, |card| card.id)
}

/// The numbers of the cards an observation of `projection` lists, 0 for a
/// card of a Deck, then of the cards under its monsters.
fn numbers(observation: &Observation, projection: &Projection) -> Vec<u32> {
    let lies = |at: CardRef| projection.card(at.controller, at.location, at.sequence).map_or(0, |card| card.id);
    let monsters = projection.sides.iter().flat_map(|side| side.monsters.iter().flatten());
    let materials = monsters.flat_map(|monster| monster.materials.iter().map(|card| card.id));
    observation.cards.iter().map(|card| lies(card.at)).chain(materials).collect()
}

impl Account {
    fn known(&mut self, card: u32) -> &mut Known {
        &mut self.cards[card as usize]
    }

    /// The cards numbered since the last message came to lie where they do
    /// this turn, as far as is told so far.
    fn count(&mut self, projection: &Projection) {
        let since = Some(self.turn);
        let numbered = projection.numbered() as usize + 1;
        if self.cards.len() < numbered {
            self.cards.resize(numbered, Known { since, ..Known::default() });
        }
    }

    /// The activation of the link that resolves, if one does.
    fn resolves(&self) -> Option<&Activation> {
        self.activations.get(self.chain.get(self.resolving?)?.activation)
    }

    /// The card whose effect makes a player choose or declare: of the link
    /// that resolves, or of the one being activated.
    fn asking(&self) -> u32 {
        let building = || self.activations.get(self.chain.last()?.activation);
        self.resolves().or_else(building).map_or(0, |activation| activation.code)
    }

    /// Neither holds to anything any more, nor anything to it.
    fn let_go(&mut self, card: u32) {
        self.holding.retain(|(holds, held)| *holds != card && *held != card);
    }

    /// Drop what was said of cards that lie nowhere any more: in a Deck, or
    /// in a hand shuffled since.
    fn forget(&mut self, projection: &Projection) {
        let mut lies = vec![false; self.cards.len()];
        for side in &projection.sides {
            let field = side.monsters.iter().chain(&side.spells).flatten();
            for card in field.chain(&side.hand).chain(&side.grave).chain(&side.banished).chain(&side.extra) {
                lies[card.id as usize] = true;
                for under in &card.materials {
                    lies[under.id as usize] = true;
                }
            }
        }
        let lies = |card: u32| lies[card as usize];
        self.words.retain(|(card, _)| lies(*card));
        self.counts.retain(|(card, ..)| lies(*card));
        self.holding.retain(|(holds, held)| lies(*holds) && lies(*held));
    }

    /// Take in a message of the duel, as the seat is given it, once the
    /// seat's own `projection` has applied it.
    pub fn heard(&mut self, bytes: &[u8], message: &Message, projection: &Projection) -> Result<()> {
        if matches!(message, Message::UpdateData { .. } | Message::UpdateCard { .. }) {
            return self.refreshed(message, projection);
        }
        if let Some(me) = projection.seat {
            if let Some(shown) = redact(bytes, Some(1 - me))? {
                self.other.apply(&message::parse(&shown)?);
            }
        }
        self.count(projection);
        self.follow(message, projection);
        // A link that resolved is gone from the projection's chain, and so
        // is what was being Summoned from its list.
        self.chain.truncate(projection.chain.len());
        if self.summoning.len() != projection.summoning.len() {
            self.summoning.clear();
        }
        Ok(())
    }

    /// Take in a refresh of cards, decoded, once the seat's `projection` has
    /// applied it.  It finds cards no message told of, those Set together by
    /// one effect.
    pub fn refreshed(&mut self, message: &Message, projection: &Projection) -> Result<()> {
        let (player, at) = match message {
            Message::UpdateData { player, location, .. } | Message::UpdateCard { player, location, .. } => (*player, *location),
            _ => return Ok(()),
        };
        // Its own hand, of which the other player sees the cards made public.
        if at == location::HAND && projection.seat == Some(player) {
            let mut shown = message.clone();
            filter_update(&mut shown, Some(1 - player))?;
            self.other.apply(&shown);
        }
        let before = self.cards.len();
        self.count(projection);
        if self.cards.len() > before {
            let zones = 0..projection.sides.get(player as usize).map_or(0, |side| side.monsters.len().max(side.spells.len()));
            for sequence in zones {
                let Some(card) = projection.card(player, location_of(at), sequence as u32) else { continue };
                if card.id as usize >= before {
                    let came = if card.face_up() { came::OTHERWISE } else { came::SET };
                    *self.known(card.id) = Known { since: Some(self.turn), came, owner: Some(player), ..Known::default() };
                }
            }
        }
        Ok(())
    }

    fn follow(&mut self, message: &Message, projection: &Projection) {
        use Message::*;
        match message {
            Start { .. } => {
                for (player, side) in projection.sides.iter().enumerate() {
                    for card in &side.extra {
                        *self.known(card.id) = Known { owner: Some(player as u8), ..Known::default() };
                    }
                }
            }
            NewTurn { .. } => {
                self.turn = projection.turn;
                self.activations.clear();
                self.said.clear();
                self.chain.clear();
                self.forget(projection);
            }
            Draw { player, cards } => {
                if let Some(side) = projection.sides.get(*player as usize) {
                    for card in side.hand.iter().rev().take(cards.len()) {
                        self.known(card.id).owner = Some(*player);
                    }
                }
            }
            Move { from, to, .. } => {
                let card = number_at(projection, *to);
                if card != 0 && from.location != to.location {
                    self.let_go(card);
                    self.words.retain(|(on, _)| *on != card);
                    self.counts.retain(|(on, ..)| *on != card);
                    let known = *self.known(card);
                    *self.known(card) = Known {
                        since: Some(self.turn),
                        // One that is Set is said to be, next. An effect may
                        // put a card face-down too (a monster Thousand-Eyes
                        // Restrict takes, one that comes back so): it is not.
                        came: came::OTHERWISE,
                        // A card comes from its owner's Deck, and a token is
                        // the player's whose effect makes it.
                        owner: match from.location {
                            location::DECK => Some(from.controller),
                            0 => Some(self.resolves().map_or(to.controller, |link| link.player)),
                            _ => known.owner,
                        },
                        ..Known::default()
                    };
                }
            }
            Set { loc, .. } => self.known(number_at(projection, *loc)).came = came::SET,
            Summoning { loc, .. } | FlipSummoning { loc, .. } | SpecialSummoning { loc, .. } => {
                let (card, turn) = (number_at(projection, *loc), Some(self.turn));
                let known = self.known(card);
                known.summoned = turn;
                known.came = match message {
                    Summoning { .. } => came::NORMAL_SUMMONED,
                    FlipSummoning { .. } => came::FLIP_SUMMONED,
                    _ => came::SPECIAL_SUMMONED,
                };
                if known.came == came::FLIP_SUMMONED {
                    known.turned = turn;
                }
                // The first of those Summoned together begins the list again.
                if projection.summoning.len() == 1 {
                    self.summoning.clear();
                }
                self.summoning.push(card);
            }
            PosChange { controller, location, sequence, previous, current, .. } => {
                let at = Loc { controller: *controller, location: *location, sequence: u32::from(*sequence), position: 0 };
                let (card, turn) = (number_at(projection, at), Some(self.turn));
                let up = |place: u8| u32::from(place) & position::FACEUP != 0;
                let known = self.known(card);
                known.turned = turn;
                if !up(*current) && up(*previous) {
                    known.came = came::SET;
                } else if up(*current) && known.came == came::SET {
                    known.came = came::OTHERWISE;
                }
                if !up(*current) {
                    self.let_go(card);
                }
            }
            ShuffleHand { player, .. } | ShuffleExtra { player, .. } => {
                let hand = matches!(message, ShuffleHand { .. });
                if let Some(side) = projection.sides.get(*player as usize) {
                    for card in if hand { &side.hand } else { &side.extra } {
                        *self.known(card.id) = Known { owner: Some(*player), ..Known::default() };
                    }
                }
            }
            ShuffleSetCard { to, .. } => {
                for at in to {
                    let owner = Some(at.controller);
                    *self.known(number_at(projection, *at)) = Known { came: came::SET, owner, ..Known::default() };
                }
            }
            Chaining { code, loc, controller, description, .. } => {
                let card = number_at(projection, *loc);
                let turn = self.turn;
                let used = &mut self.known(card).used;
                *used = (turn, if used.0 == turn { used.1 + 1 } else { 1 });
                self.chain.push(Linked { card, targets: Vec::new(), activation: self.activations.len() });
                self.activations.push(Activation {
                    card,
                    code: *code,
                    player: *controller,
                    description: *description,
                    negated: false,
                });
            }
            BecomeTarget { cards } => {
                if projection.chain.last().is_some_and(|link| link.building) {
                    if let Some(link) = self.chain.last_mut() {
                        link.targets.extend(cards.iter().map(|at| number_at(projection, *at)));
                    }
                }
            }
            ChainSolving { link } => self.resolving = (*link as usize).checked_sub(1),
            ChainNegated { link } => {
                let found = self.chain.get((*link as usize).wrapping_sub(1)).map(|link| link.activation);
                if let Some(activation) = found.and_then(|index| self.activations.get_mut(index)) {
                    activation.negated = true;
                }
            }
            ChainSolved { .. } | ChainEnd => self.resolving = None,
            Equip { card, target } | CardTarget { card, target } => {
                let (card, target) = (number_at(projection, *card), number_at(projection, *target));
                if card != 0 && target != 0 {
                    // A card equipped anew is taken off the last one unsaid.
                    let anew = matches!(message, Equip { .. });
                    self.holding.retain(|(holds, held)| *holds != card || !(anew || *held == target));
                    self.holding.push((card, target));
                }
            }
            CancelTarget { card, target } => {
                let pair = (number_at(projection, *card), number_at(projection, *target));
                self.holding.retain(|held| *held != pair);
            }
            CardHint { loc, kind, description } => {
                let card = number_at(projection, *loc);
                if card == 0 {
                    return;
                }
                match *kind {
                    card_hint::DESC_ADD => {
                        if *description == NOT_ITS_OWN {
                            self.known(card).owner = Some(1 - loc.controller);
                        } else {
                            self.words.push((card, *description));
                        }
                    }
                    card_hint::DESC_REMOVE => {
                        if let Some(index) = self.words.iter().position(|said| *said == (card, *description)) {
                            self.words.remove(index);
                        }
                    }
                    card_hint::TURN | card_hint::CARD | card_hint::RACE | card_hint::ATTRIBUTE | card_hint::NUMBER => {
                        self.counts.retain(|(on, what, _)| (*on, *what) != (card, *kind));
                        self.counts.push((card, *kind, *description));
                    }
                    _ => {}
                }
            }
            PlayerHint { player, kind, description } => match *kind {
                player_hint::DESC_ADD => self.players.push((*player, *description)),
                player_hint::DESC_REMOVE => {
                    if let Some(index) = self.players.iter().position(|said| *said == (*player, *description)) {
                        self.players.remove(index);
                    }
                }
                _ => {}
            },
            TossDice { player, results } => {
                let code = self.asking();
                for result in results {
                    let value = u64::from(*result);
                    self.said.push(Said { kind: note::ROLLED, player: *player, code, description: 0, value });
                }
            }
            // The seat is told what the other player chose and declared; its
            // own it answered itself (`Account::answered`).
            Hint { kind, player, data } => {
                let said = match *kind {
                    hint::OPSELECTED => note::CHOSE,
                    hint::RACE => note::DECLARED_RACE,
                    hint::ATTRIB => note::DECLARED_ATTRIBUTE,
                    hint::CODE => note::DECLARED_CARD,
                    hint::NUMBER => note::DECLARED_NUMBER,
                    _ => return,
                };
                self.say(*player, said, *data);
            }
            _ if message.responder().is_some() => {
                self.declares = match message {
                    AnnounceRace { .. } => declares::RACE,
                    AnnounceAttribute { .. } => declares::ATTRIBUTE,
                    AnnounceNumber { .. } => declares::NUMBER,
                    _ => declares::NOTHING,
                };
                self.sum = match message {
                    SelectSum { exact, target, .. } => Some((*target as i64, *exact)),
                    _ => None,
                };
            }
            _ => {}
        }
    }

    /// `player` chose or declared `value`, as a note of `kind` holds it.
    fn say(&mut self, player: u8, kind: u8, value: u64) {
        let asking = self.asking();
        let (code, description, value) = match kind {
            note::CHOSE => (if card_of(value) != 0 { card_of(value) } else { asking }, value, 0),
            note::DECLARED_CARD => (value as u32, 0, 0),
            _ => (asking, 0, value),
        };
        self.said.push(Said { kind, player, code, description, value });
    }

    /// The seat answered a step with `choice`, `projection` being the one it
    /// was asked at.  A command's card is what the rest of its transaction
    /// is about ([`Trail::note`]), and an option or a declaration is kept
    /// for the turn, as the other player's is.
    pub fn answered(&mut self, projection: &Projection, decision: &Decision, choice: usize) {
        let Some(choice) = decision.choices.get(choice) else { return };
        match decision.kind {
            DecisionKind::Idle | DecisionKind::Battle | DecisionKind::Chain { .. } => {
                let lies = |at: CardRef| projection.card(at.controller, at.location, at.sequence);
                self.acting = choice.card.and_then(|card| lies(card.at)).map_or(0, |card| card.id);
            }
            DecisionKind::Option | DecisionKind::Announce => {
                let kind = match (decision.kind, self.declares) {
                    (DecisionKind::Option, _) => note::CHOSE,
                    (_, declares::RACE) => note::DECLARED_RACE,
                    (_, declares::ATTRIBUTE) => note::DECLARED_ATTRIBUTE,
                    (_, declares::NUMBER) => note::DECLARED_NUMBER,
                    _ => note::DECLARED_CARD,
                };
                if let Some(me) = projection.seat {
                    self.say(me, kind, choice.description);
                }
            }
            _ => {}
        }
    }

    /// A decision as a network that is told all a player can tell is shown
    /// it: the view of `observation`, made of `projection`, the seat's own or
    /// the duel's with nothing hidden, with the cards under the monsters
    /// after the others, and what the account keeps.  `step` and `answers`
    /// are [`Trail::stamp`]'s.
    #[allow(clippy::too_many_arguments)]
    pub fn view(
        &self,
        observation: &Observation,
        decision: &Decision,
        open: &[usize],
        trail: &Trail,
        (step, answers): (usize, usize),
        projection: &Projection,
        db: &dyn CardDatabase,
    ) -> View {
        let mut shown = view::view_with(observation, &projection.materials(db), decision, open);
        trail.stamp(&mut shown, observation, step, answers);
        self.tell(&mut shown, observation, decision, projection);
        shown
    }

    fn tell(&self, shown: &mut View, observation: &Observation, decision: &Decision, projection: &Projection) {
        let me = observation.me;
        let numbers = numbers(observation, projection);
        debug_assert_eq!(numbers.len(), shown.cards.len());
        let row = |card: u32| numbers.iter().position(|number| *number == card && card != 0);
        let place = |card: u32| row(card).map_or(-1, |index| index as i32);
        self.mark(shown, &numbers);

        let relative = |player: u8| u8::from(player != me);
        let mut cards: Vec<Facts> = numbers.iter().map(|number| self.facts(*number, observation.turn)).collect();
        for (facts, card) in cards.iter_mut().zip(&observation.cards) {
            let at = card.at;
            facts.negated = card.negated;
            facts.foreign = self.cards_of(projection, at).is_some_and(|owner| owner != at.controller);
            let on_field = matches!(at.location, Location::MonsterZone | Location::SpellTrapZone);
            let Some(lies) = projection.card(at.controller, at.location, at.sequence) else { continue };
            // What a card is now is seen where it is seen.
            if on_field && card.position.face_up && card.code.is_some() {
                facts.kind = lies.kind.unwrap_or(0);
                facts.attribute = lies.attribute.unwrap_or(0);
                facts.race = lies.race.unwrap_or(0);
            }
        }
        // The cards under each monster, in the order they are listed.
        let mut under = observation.cards.len();
        for (controller, side) in projection.sides.iter().enumerate() {
            for (sequence, monster) in side.monsters.iter().enumerate() {
                let Some(monster) = monster else { continue };
                let at = CardRef { controller: controller as u8, location: Location::MonsterZone, sequence: sequence as u32 };
                let host = observation.cards.iter().position(|card| card.at == at).map_or(-1, |index| index as i32);
                for card in &monster.materials {
                    cards[under].holds = host;
                    let owner = self.cards.get(card.id as usize).and_then(|known| known.owner);
                    cards[under].foreign = owner.is_some_and(|owner| owner != at.controller);
                    under += 1;
                }
            }
        }
        for (holds, held) in &self.holding {
            if let (Some(index), target) = (row(*holds), place(*held)) {
                if target >= 0 {
                    cards[index].holds = target;
                }
            }
        }
        for index in self.seen(observation) {
            cards[index].seen = true;
        }

        // A view lists no card of the other player's Extra Deck, where one
        // that went back to it was seen to go.
        let extra = |card: u32| projection.sides.iter().any(|side| side.extra.iter().any(|held| held.id == card));
        let lies = |card: u32| match row(card) {
            Some(index) => shown.cards[index].location,
            None if card != 0 && extra(card) => view::location(Location::Extra),
            None => 0,
        };
        // A card kept of a shuffled hand is shown on any of the hand's cards:
        // the words on one do not say which it is.
        let named = |index: usize| {
            let unplaced = observation.cards.get(index).is_some_and(|card| {
                let at = card.at;
                let lies = projection.card(at.controller, at.location, at.sequence);
                at.location == Location::Hand && lies.is_some_and(|lies| lies.told().is_none())
            });
            if unplaced { 0 } else { shown.cards[index].code }
        };
        let mut notes = Vec::new();
        for (player, description) in &self.players {
            notes.push(Note {
                kind: note::ON_A_PLAYER,
                controller: relative(*player),
                code: card_of(*description),
                location: 0,
                description: *description,
                value: 0,
                link: 0,
                negated: false,
            });
        }
        for (card, description) in &self.words {
            let Some(index) = row(*card) else { continue };
            cards[index].words += 1;
            notes.push(Note {
                kind: note::ON_A_CARD,
                controller: shown.cards[index].controller,
                code: if card_of(*description) != 0 { card_of(*description) } else { named(index) },
                location: shown.cards[index].location,
                description: *description,
                value: 0,
                link: 0,
                negated: false,
            });
        }
        for (card, what, value) in &self.counts {
            let Some(index) = row(*card) else { continue };
            let kind = match *what {
                card_hint::TURN => note::TURNS,
                card_hint::CARD => note::CARD,
                card_hint::RACE => note::RACE,
                card_hint::ATTRIBUTE => note::ATTRIBUTE,
                _ => note::NUMBER,
            };
            if kind == note::TURNS {
                cards[index].count = u32::try_from(*value).unwrap_or(u32::MAX);
            }
            let names = kind == note::CARD;
            notes.push(Note {
                kind,
                controller: shown.cards[index].controller,
                code: if names { *value as u32 } else { named(index) },
                location: shown.cards[index].location,
                description: 0,
                value: if names { 0 } else { *value },
                link: 0,
                negated: false,
            });
        }
        for said in &self.said {
            notes.push(Note {
                kind: said.kind,
                controller: relative(said.player),
                code: said.code,
                location: 0,
                description: said.description,
                value: said.value,
                link: 0,
                negated: false,
            });
        }
        let mut activated = [0; 2];
        for (index, activation) in self.activations.iter().enumerate() {
            activated[usize::from(relative(activation.player))] += 1;
            let link = self.chain.iter().position(|link| link.activation == index);
            notes.push(Note {
                kind: note::ACTIVATED,
                controller: relative(activation.player),
                code: activation.code,
                location: lies(activation.card),
                description: activation.description,
                value: 0,
                link: link.map_or(0, |link| (self.chain.len() - link) as u32),
                negated: activation.negated,
            });
        }

        let links = self.chain.iter().map(|link| self.activations.get(link.activation).map_or(0, |found| found.description));
        let (sum, exact) = self.sum.filter(|_| decision.kind == DecisionKind::SelectSum).unwrap_or((0, false));
        let announces = decision.kind == DecisionKind::Announce;
        shown.told = Some(Told {
            links: links.collect(),
            notes,
            activated,
            words: words(decision),
            sum,
            exact,
            declares: if announces { self.declares } else { declares::NOTHING },
            cards,
        });
    }

    fn cards_of(&self, projection: &Projection, at: CardRef) -> Option<u8> {
        let card = projection.card(at.controller, at.location, at.sequence)?;
        self.cards.get(card.id as usize)?.owner
    }

    /// What was done to the card of a number, and by it.
    fn facts(&self, card: u32, turn: u32) -> Facts {
        let Some(known) = self.cards.get(card as usize).filter(|_| card != 0) else { return Facts::default() };
        Facts {
            turns: known.since.map_or(-1, |since| turn.saturating_sub(since) as i32),
            came: known.came,
            summoned: known.summoned == Some(turn),
            turned: known.turned == Some(turn),
            used: if known.used.0 == turn { known.used.1 } else { 0 },
            ..Facts::default()
        }
    }

    /// Mark the cards of the chain, of the Summon and of the command where
    /// they lie now.  The view finds them at the places they were named at,
    /// which a card leaves as it is paid, and another then has.
    fn mark(&self, shown: &mut View, numbers: &[u32]) {
        let place = |card: u32| {
            let found = numbers.iter().position(|number| *number == card && card != 0);
            found.map_or(-1, |index| index as i32)
        };
        if self.chain.len() == shown.chain.len() {
            for card in &mut shown.cards {
                (card.chained, card.targeted) = (false, false);
            }
            for (link, kept) in shown.chain.iter_mut().zip(&self.chain) {
                link.source = place(kept.card);
                link.targets = kept.targets.iter().map(|card| place(*card)).collect();
                if let Some(card) = shown.cards.get_mut(link.source as usize) {
                    card.chained = true;
                }
                for target in &link.targets {
                    if let Some(card) = shown.cards.get_mut(*target as usize) {
                        card.targeted = true;
                    }
                }
            }
        }
        if self.summoning.len() == shown.events.len() {
            for card in &mut shown.cards {
                card.event = false;
            }
            for (event, card) in shown.events.iter_mut().zip(&self.summoning) {
                event.card = place(*card);
                if let Some(card) = shown.cards.get_mut(event.card as usize) {
                    card.event = true;
                    (event.controller, event.location) = (card.controller, card.location);
                }
            }
        }
        if let Some(acting) = shown.acting.as_mut().filter(|_| self.acting != 0) {
            // The card itself where it lies now, or its name alone.
            let found = place(self.acting);
            acting.card = -1;
            if let Some(lies) = shown.cards.get(found as usize) {
                acting.card = if lies.code == acting.code { found } else { -1 };
                (acting.controller, acting.location, acting.position) = (lies.controller, lies.location, lies.position);
            }
        }
    }

    /// The places in `observation` of the seat's own cards that the other
    /// player does not see where they lie, but was shown and can still tell
    /// apart: what that player keeps of them (`Projection::observation_kept`).
    fn seen(&self, observation: &Observation) -> Vec<usize> {
        let me = observation.me;
        let mut found = Vec::new();
        let mut unseen = Vec::new();
        for (index, card) in observation.cards.iter().enumerate() {
            let at = card.at;
            let hidden = match at.location {
                Location::Hand | Location::Extra => true,
                Location::MonsterZone | Location::SpellTrapZone | Location::Banished => !card.position.face_up,
                _ => false,
            };
            if at.controller != me || !hidden {
                continue;
            }
            match self.other.card(at.controller, at.location, at.sequence).and_then(Card::told) {
                Some(_) => found.push(index),
                None if at.location == Location::Hand => unseen.push((index, card.code)),
                None => {}
            }
        }
        // Known to be in the hand, at no place of it: one card of the name.
        let kept = self.other.sides.get(me as usize).map_or(&[][..], |side| &side.kept);
        for code in kept {
            if let Some(place) = unseen.iter().position(|(_, own)| *own == Some(*code)) {
                found.push(unseen.remove(place).0);
            }
        }
        found
    }
}

/// The words a card asks `decision` in: the string of a yes or a no, of what
/// a selection is for, or the card whose options are offered.
fn words(decision: &Decision) -> u64 {
    let described = decision.choices.first().map_or(0, |choice| choice.description);
    let words = match (decision.kind, decision.hint) {
        (DecisionKind::YesNo, _) => described,
        (DecisionKind::Option, _) => u64::from(card_of(described)) << STRING_BITS,
        (_, Hint::Other(code)) => code,
        _ => 0,
    };
    if card_of(words) != 0 {
        words
    } else {
        0
    }
}
