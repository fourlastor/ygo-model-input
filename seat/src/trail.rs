//! What a seat keeps of its own play, and what a decision is to a network.
//!
//! A decision is shown with the seat's earlier answers and with the card of
//! the command it follows from.  A duel of the trainer keeps them for each
//! of its seats, and so does a seat at a table that speaks EDOPro's
//! protocol: the same code, so that a network is shown there what it was
//! shown when it was trained, and is offered the same answers.

use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};

use ygo_policies::model::{Choice, ChoiceKind, Decision, DecisionKind, Location, Member, Observation};

use crate::digest::digest;
use crate::view::{self, Past, View};
use crate::Options;

/// What a step is to a network.
pub struct Standing {
    /// The choices a network may take.
    pub open: Vec<usize>,
    /// The zone a card goes to: the pilot's choice.
    pub placement: bool,
    /// A decision to take, and to learn from.
    pub real: bool,
}

pub fn standing(decision: &Decision, options: &Options) -> Standing {
    let open = view::open_choices(decision);
    let placement = options.delegate_placement && decision.kind == DecisionKind::Place;
    let enough = if options.skip_single { open.len() > 1 } else { !open.is_empty() };
    Standing { real: !placement && enough, open, placement }
}

/// A seat's own trail through a duel.  A copy goes on as the trail would:
/// a search that goes back to a decision takes the trail back with it.
#[derive(Clone)]
pub struct Trail {
    /// The seat's own earlier answers, oldest first.
    history: VecDeque<Past>,
    /// The card of the command the current transaction began with.
    acting: Option<Member>,
    transaction: u32,
    /// The other seat answered since this one last decided.
    interrupted: bool,
    /// The positions of the turn the seat was offered commands at, with the
    /// commands it gave there (see [`Trail::offered`]).
    given: HashMap<u64, Vec<usize>>,
    /// The turn those positions are of.
    turn: u32,
    /// The position of the decision being answered, until it is answered.
    position: Option<u64>,
    /// The zones the seat has drawn (see [`Trail::zone`]).
    drawn: u32,
}

impl Default for Trail {
    fn default() -> Self {
        Trail {
            history: VecDeque::new(),
            acting: None,
            transaction: 0,
            interrupted: true,
            given: HashMap::new(),
            turn: 0,
            position: None,
            drawn: 0,
        }
    }
}

/// An activation of the effect of a monster face-up on the field whose
/// effects are negated.
fn negated(observation: &Observation, choice: &Choice) -> bool {
    choice.kind == ChoiceKind::Activate
        && choice.card.is_some_and(|member| {
            member.at.location == Location::MonsterZone
                && observation.cards.iter().any(|card| card.at == member.at && card.negated)
        })
}

impl Trail {
    /// The seat is asked a selection, whose first step is `decision`.  A
    /// command opens a transaction; what it leads to stays in it until the
    /// other seat has had something to answer.
    pub fn asked(&mut self, decision: &Decision) {
        let command = matches!(decision.kind, DecisionKind::Idle | DecisionKind::Battle | DecisionKind::Chain { .. });
        if command || self.interrupted {
            self.transaction += 1;
            self.acting = None;
        }
        self.interrupted = false;
    }

    /// The other seat answered a selection.
    pub fn interrupt(&mut self) {
        self.interrupted = true;
    }

    /// Mark a view with where it stands in the duel: `decisions` answers
    /// were given before it, and it is step `step` of its own.
    pub fn stamp(&self, shown: &mut View, observation: &Observation, step: usize, decisions: usize) {
        shown.answer = decisions;
        shown.step = step;
        shown.transaction = self.transaction;
        shown.history = self.history.iter().cloned().collect();
        shown.acting = self.acting.as_ref().map(|member| view::named_now(observation, member));
    }

    /// What a network that decides for the seat is offered of `decision`:
    /// the choices of [`standing`], but for a command or an activation the
    /// seat gave at the same position earlier in the turn.  The duel came
    /// back to where it was given, so it changed nothing; offered again, a
    /// network that takes its first choice gives it again, and the duel goes
    /// round until its cap of decisions ends it.  Lyla, Lightsworn Sorceress
    /// did so under Skill Drain, which negates her effect but lets her
    /// activate it again: she turns to Defense Position only if it resolves.
    /// She did it from a command of the Main Phase, and from a chain window
    /// of it, where the seat activated her and was asked the same window
    /// again.  Passing a chain window is never what brings the seat back,
    /// and it is always offered; where every command or activation was given
    /// there already, all of them stay.
    ///
    /// Nor is a monster face-up on the field offered the activation of its
    /// effect while its effects are negated, as the engine tells of it
    /// (`CardView::negated`), but where the seat must answer: the engine
    /// lets it activate, and the effect does nothing as it resolves.
    /// Destructotron did so under Fiendish Chain, again and again, Brain
    /// Research Lab paying its cost with a Psychic Counter each time, so that
    /// no activation came back to the same position.
    pub fn offered(&mut self, observation: &Observation, decision: &Decision, options: &Options) -> Standing {
        let mut standing = standing(decision, options);
        if observation.turn != self.turn {
            self.given.clear();
            self.turn = observation.turn;
        }
        let window = matches!(decision.kind, DecisionKind::Chain { .. });
        let command = matches!(decision.kind, DecisionKind::Idle | DecisionKind::Battle);
        // A window with one answer has nothing to take away.
        if !(command || (window && standing.open.len() > 1)) {
            self.position = None;
            return standing;
        }
        let mut keep = |kept: &dyn Fn(&usize) -> bool| {
            let left: Vec<usize> = standing.open.iter().copied().filter(kept).collect();
            if !left.is_empty() && left.len() < standing.open.len() {
                standing.real = if options.skip_single { left.len() > 1 } else { !left.is_empty() };
                standing.open = left;
            }
        };
        if !matches!(decision.kind, DecisionKind::Chain { forced: true, .. }) {
            keep(&|index: &usize| !negated(observation, &decision.choices[*index]));
        }
        // Where the seat stands: what it is shown and asked, but not its own
        // earlier answers nor what happened since it last answered.
        let here = digest(observation, decision).finish();
        self.position = Some(here);
        if let Some(given) = self.given.get(&here) {
            keep(&|index: &usize| !given.contains(index) || matches!(decision.choices[*index].kind, ChoiceKind::Pass));
        }
        standing
    }

    /// An answered step: a command's card is what the rest of its
    /// transaction is about, and a command given where [`Trail::offered`]
    /// was asked is kept for its position.
    pub fn note(&mut self, decision: &Decision, choice: usize) {
        if matches!(decision.kind, DecisionKind::Idle | DecisionKind::Battle | DecisionKind::Chain { .. }) {
            self.acting = decision.choices[choice].card;
        }
        if let Some(here) = self.position.take() {
            self.given.entry(here).or_default().push(choice);
        }
    }

    /// The zones a card goes to, for a seat no pilot places the cards of: one
    /// of the answers of `decision`, each as likely as the others.  No card
    /// of the decks played cares which zone it is in, so a network is not
    /// asked; and the first free one would crowd one side of the field.
    ///
    /// It is drawn from what the seat is shown and asked, so that it differs
    /// from duel to duel and a duel played again, in the trainer or at a
    /// table, places its cards as it did.
    pub fn zone(&mut self, observation: &Observation, decision: &Decision) -> usize {
        self.drawn += 1;
        let mut drawn = digest(observation, decision);
        self.drawn.hash(&mut drawn);
        (drawn.finish() % decision.choices.len().max(1) as u64) as usize
    }

    /// Keep a real decision's answer in the seat's history, of which the
    /// last `kept` are shown.
    pub fn remember(&mut self, choice: &Choice, kept: usize) {
        self.history.push_back(view::past(choice));
        while self.history.len() > kept {
            self.history.pop_front();
        }
    }

    /// Keep of the trail only what the other player could tell of it: the
    /// commands they saw given, each of a card they saw.  Which card was Set
    /// or chosen, what was declined and at which windows the seat was asked at
    /// all are its own to know, and so are the positions it stood at.  For a
    /// duel played on from what the other player knows.
    pub fn keep_what_was_seen(&mut self) {
        use ChoiceKind::*;
        let seen = [NormalSummon, SpecialSummon, ChangePosition, Activate, Attack, EnterBattle, EnterMain2, EndTurn].map(view::choice_kind);
        self.history.retain(|past| seen.contains(&past.kind));
        self.given.clear();
        self.position = None;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use ygo_policies::model::{CardRef, CardView, Choice, ChoiceKind, Decision, DecisionKind, Hint, Observation, Position};

    use super::*;

    pub(crate) fn observation(turn: u32, life: i32) -> Observation {
        Observation {
            me: 0,
            turn,
            turn_player: Some(0),
            phase: None,
            life_points: [life, 8000],
            cards: vec![],
            pile_sizes: vec![],
            chain: vec![],
            battle_attacker: None,
            battle_target: None,
            event_cards: vec![],
            summon_used: false,
            chain_known: true,
            can_attack_known: true,
            coin_toss: None,
        }
    }

    /// A Main Phase: activate, set or end the turn.
    fn main_phase() -> Decision {
        let choice = |kind| Choice { kind, card: None, members: vec![], description: 0, place: None };
        Decision {
            kind: DecisionKind::Idle,
            hint: Hint::None,
            minimum: 0,
            maximum: 0,
            selected: vec![],
            subject: None,
            choices: vec![choice(ChoiceKind::Activate), choice(ChoiceKind::SetSpellTrap), choice(ChoiceKind::EndTurn)],
        }
    }

    #[test]
    fn the_other_player_saw_the_commands_and_nothing_of_a_card_set() {
        let options = Options::default();
        let mut trail = Trail::default();
        let here = observation(3, 8000);
        let decision = main_phase();
        let pass = Choice { kind: ChoiceKind::Pass, ..decision.choices[0].clone() };
        for choice in [&decision.choices[0], &decision.choices[1], &pass, &decision.choices[2]] {
            trail.remember(choice, options.history);
        }
        trail.offered(&here, &decision, &options);
        trail.note(&decision, 0);
        trail.keep_what_was_seen();
        let kinds: Vec<u8> = trail.history.iter().map(|past| past.kind).collect();
        assert_eq!(kinds, [ChoiceKind::Activate, ChoiceKind::EndTurn].map(view::choice_kind));
        // Nor is it kept from a command by what it did before.
        assert_eq!(trail.offered(&here, &decision, &options).open, vec![0, 1, 2]);
    }

    #[test]
    fn an_answer_that_changed_nothing_is_not_offered_again_this_turn() {
        let options = Options::default();
        let mut trail = Trail::default();
        let decision = main_phase();
        let here = observation(3, 8000);
        assert_eq!(trail.offered(&here, &decision, &options).open, vec![0, 1, 2]);
        trail.note(&decision, 0);
        // Back where it activated: the activation is not offered there.
        let again = trail.offered(&here, &decision, &options);
        assert_eq!(again.open, vec![1, 2]);
        assert!(again.real);
        trail.note(&decision, 1);
        // Two answers given there: the third alone, taken as a single answer is.
        let last = trail.offered(&here, &decision, &options);
        assert_eq!(last.open, vec![2]);
        assert!(!last.real);
        trail.note(&decision, 2);
        // Every answer given there already: all of them stay.
        assert_eq!(trail.offered(&here, &decision, &options).open, vec![0, 1, 2]);
    }

    #[test]
    fn elsewhere_or_in_another_turn_everything_is_offered() {
        let options = Options::default();
        let mut trail = Trail::default();
        let decision = main_phase();
        trail.offered(&observation(3, 8000), &decision, &options);
        trail.note(&decision, 0);
        // The activation changed the life points: another position.
        assert_eq!(trail.offered(&observation(3, 7000), &decision, &options).open, vec![0, 1, 2]);
        trail.note(&decision, 0);
        // The next turn begins with nothing given.
        assert_eq!(trail.offered(&observation(4, 7000), &decision, &options).open, vec![0, 1, 2]);
        trail.note(&decision, 0);
        assert_eq!(trail.offered(&observation(4, 7000), &decision, &options).open, vec![1, 2]);
    }

    #[test]
    fn what_the_seat_was_told_since_does_not_make_another_position() {
        let options = Options::default();
        let mut trail = Trail::default();
        let decision = main_phase();
        let here = observation(3, 8000);
        trail.offered(&here, &decision, &options);
        trail.remember(&decision.choices[0], options.history);
        trail.note(&decision, 0);
        // Its own earlier answers are longer by one: the same position.
        assert_eq!(trail.offered(&here, &decision, &options).open, vec![1, 2]);
    }

    /// A chain window: activate one of two cards, or pass.
    fn chain_window(forced: bool) -> Decision {
        let choice = |kind| Choice { kind, card: None, members: vec![], description: 0, place: None };
        let mut choices = vec![choice(ChoiceKind::Activate), choice(ChoiceKind::Activate)];
        if !forced {
            choices.push(choice(ChoiceKind::Pass));
        }
        Decision { kind: DecisionKind::Chain { forced, triggers: false }, choices, ..main_phase() }
    }

    #[test]
    fn an_activation_at_a_chain_window_that_changed_nothing_is_not_offered_there_again() {
        let options = Options::default();
        let mut trail = Trail::default();
        let window = chain_window(false);
        let here = observation(3, 8000);
        assert_eq!(trail.offered(&here, &window, &options).open, vec![0, 1, 2]);
        trail.note(&window, 0);
        // Back at the same window: the activation is not offered there.
        assert_eq!(trail.offered(&here, &window, &options).open, vec![1, 2]);
        trail.note(&window, 1);
        // Both activations given there: passing alone, taken as a single answer is.
        let last = trail.offered(&here, &window, &options);
        assert_eq!(last.open, vec![2]);
        assert!(!last.real);
        // Passing never brings the seat back: it stays, however often it was given.
        trail.note(&window, 2);
        assert_eq!(trail.offered(&here, &window, &options).open, vec![2]);
        // Where the activation changed something, everything is offered.
        assert_eq!(trail.offered(&observation(3, 7000), &window, &options).open, vec![0, 1, 2]);
    }

    #[test]
    fn a_window_that_must_be_answered_keeps_its_activations() {
        let options = Options::default();
        let mut trail = Trail::default();
        let window = chain_window(true);
        let here = observation(3, 8000);
        trail.offered(&here, &window, &options);
        trail.note(&window, 0);
        assert_eq!(trail.offered(&here, &window, &options).open, vec![1]);
        trail.note(&window, 1);
        // Every activation given there already: all of them stay.
        assert_eq!(trail.offered(&here, &window, &options).open, vec![0, 1]);
    }

    /// A monster of the seat's face-up in the Monster Zone, its effects
    /// negated or not, and a choice that activates its effect.
    fn monster(sequence: u32, negated: bool) -> (CardView, Choice) {
        let at = CardRef { controller: 0, location: Location::MonsterZone, sequence };
        let card = CardView {
            at,
            code: Some(70095154),
            position: Position { face_up: true, attack: true },
            attack: 1200,
            defense: 1000,
            level: 4,
            can_attack: true,
            battles: 0,
            counters: 0,
            coin_effect: None,
            negated,
        };
        let member = Member { at, code: card.code, value: 0, required: false };
        let choice = Choice { kind: ChoiceKind::Activate, card: Some(member), members: vec![], description: 0, place: None };
        (card, choice)
    }

    #[test]
    fn a_monster_whose_effects_are_negated_is_not_offered_to_activate_them() {
        let options = Options::default();
        let mut trail = Trail::default();
        let (negated, its) = monster(0, true);
        let (free, other) = monster(1, false);
        let mut here = observation(3, 8000);
        here.cards = vec![negated, free];
        // A Main Phase: the other monster's activation and ending the turn.
        let end = Choice { kind: ChoiceKind::EndTurn, card: None, members: vec![], description: 0, place: None };
        let decision = Decision { choices: vec![its.clone(), other.clone(), end], ..main_phase() };
        let standing = trail.offered(&here, &decision, &options);
        assert_eq!(standing.open, vec![1, 2]);
        assert!(standing.real);
        // A chain window: passing alone, taken as a single answer is.
        let pass = Choice { kind: ChoiceKind::Pass, card: None, members: vec![], description: 0, place: None };
        let window = Decision { choices: vec![its.clone(), pass], ..chain_window(false) };
        let standing = trail.offered(&here, &window, &options);
        assert_eq!(standing.open, vec![1]);
        assert!(!standing.real);
        // A window that must be answered keeps it.
        let forced = Decision { choices: vec![its.clone(), other], ..chain_window(true) };
        assert_eq!(trail.offered(&here, &forced, &options).open, vec![0, 1]);
        // Its effects no longer negated, it is offered again.
        here.cards[0].negated = false;
        assert_eq!(trail.offered(&here, &decision, &options).open, vec![0, 1, 2]);
    }

    /// A card to place, in any of five zones.
    pub(crate) fn placement() -> Decision {
        let choice = Choice { kind: ChoiceKind::Place, card: None, members: vec![], description: 0, place: None };
        Decision { kind: DecisionKind::Place, choices: vec![choice; 5], ..main_phase() }
    }

    #[test]
    fn a_seat_draws_its_zones_alike_and_the_same_again() {
        let decision = placement();
        let draw = |duels: std::ops::Range<i32>| {
            let mut drawn = Vec::new();
            for life in duels {
                let mut trail = Trail::default();
                let here = observation(3, life);
                drawn.extend((0..4).map(|_| trail.zone(&here, &decision)));
            }
            drawn
        };
        let drawn = draw(0..25_000);
        assert_eq!(drawn[..1_000], draw(0..250));
        // Each of the five about as often, and the next after each as well.
        for zone in 0..5 {
            let times = drawn.iter().filter(|other| **other == zone).count();
            assert!((19_500..20_500).contains(&times), "zone {zone}: {times} of 100,000");
            let followed = drawn.windows(2).filter(|pair| pair[0] == zone && pair[1] == zone).count();
            assert!((3_750..4_250).contains(&followed), "zone {zone} twice: {followed} of 20,000");
        }
    }

    #[test]
    fn a_step_answered_without_offered_keeps_nothing() {
        let options = Options::default();
        let mut trail = Trail::default();
        let decision = main_phase();
        let here = observation(3, 8000);
        // A pilot's step: noted, never offered.
        trail.note(&decision, 0);
        assert_eq!(trail.offered(&here, &decision, &options).open, vec![0, 1, 2]);
    }
}
