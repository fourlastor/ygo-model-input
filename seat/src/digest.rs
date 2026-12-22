//! What a seat is shown of the duel and the question it is asked, as one
//! number: another wherever anything of either is another.
//!
//! A seat tells by it that it is back at a position it was at before, and
//! draws from it the zone a card goes to.  It is asked for at every command
//! and every chain window, so every field is counted as the number it is:
//! written out in full, as it was first, it took a fifteenth of the time a
//! duel takes.  Each struct is taken apart by name, so that a field added to
//! one is not forgotten here.

use std::hash::{Hash, Hasher};

use ygo_policies::model::{CardView, ChainLink, Choice, Coin, CoinEffect, Decision, Member, Observation};

/// A hash that is the same wherever and by whatever it is built, which that
/// of the library's maps is not: a duel played again draws the same zones.
#[derive(Clone)]
pub(crate) struct Digest(u64);

impl Digest {
    fn add(&mut self, number: u64) {
        self.0 = (self.0.rotate_left(5) ^ number).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
}

impl Hasher for Digest {
    fn write(&mut self, bytes: &[u8]) {
        for chunk in bytes.chunks(8) {
            let mut whole = [0; 8];
            whole[..chunk.len()].copy_from_slice(chunk);
            self.add(u64::from_le_bytes(whole));
        }
    }

    // A number counts as what it is, however wide a machine keeps it.
    fn write_u8(&mut self, number: u8) {
        self.add(number.into());
    }

    fn write_u32(&mut self, number: u32) {
        self.add(number.into());
    }

    fn write_u64(&mut self, number: u64) {
        self.add(number);
    }

    fn write_usize(&mut self, number: usize) {
        self.add(number as u64);
    }

    fn write_isize(&mut self, number: isize) {
        self.add(number as i64 as u64);
    }

    /// The bits are mixed, so that a few of them can be used alone.
    fn finish(&self) -> u64 {
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        mixed ^ (mixed >> 31)
    }
}

/// What a seat is shown, and what it is asked.
pub(crate) fn digest(observation: &Observation, decision: &Decision) -> Digest {
    let mut into = Digest(0xcbf2_9ce4_8422_2325);
    shown(observation, &mut into);
    asked(decision, &mut into);
    into
}

fn shown(observation: &Observation, into: &mut Digest) {
    let Observation {
        me,
        turn,
        turn_player,
        phase,
        life_points,
        cards,
        pile_sizes,
        chain,
        battle_attacker,
        battle_target,
        event_cards,
        summon_used,
        chain_known,
        can_attack_known,
        coin_toss,
    } = observation;
    (me, turn, turn_player, life_points, summon_used, chain_known, can_attack_known).hash(into);
    (pile_sizes, battle_attacker, battle_target, event_cards).hash(into);
    // What has no number of its own, and is short.
    format!("{phase:?} {coin_toss:?}").hash(into);
    cards.len().hash(into);
    for card in cards {
        let CardView { at, code, position, attack, defense, level, can_attack, battles, counters, coin_effect, negated } =
            card;
        let coin = coin_effect.map(|CoinEffect { code, result }| (code, result == Coin::Heads));
        (at, code, position, attack, defense, level, can_attack, battles, counters, coin, negated).hash(into);
    }
    chain.len().hash(into);
    for link in chain {
        let ChainLink { code, controller, source, targets } = link;
        (code, controller, source, targets).hash(into);
    }
}

fn asked(decision: &Decision, into: &mut Digest) {
    let Decision { kind, hint, minimum, maximum, selected, subject, choices } = decision;
    format!("{kind:?} {hint:?}").hash(into);
    (minimum, maximum, selected, subject).hash(into);
    let named = |member: &Member, into: &mut Digest| {
        let Member { at, code, value, required } = member;
        (at, code, value, required).hash(into);
    };
    choices.len().hash(into);
    for choice in choices {
        let Choice { kind, card, members, description, place } = choice;
        (kind, description, place, card.is_some(), members.len()).hash(into);
        for member in card.iter().chain(members) {
            named(member, into);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use ygo_policies::model::{CardRef, ChoiceKind, CoinToss, DecisionKind, Hint, Location, Phase, Position};

    use super::*;

    fn at(sequence: u32) -> CardRef {
        CardRef { controller: 0, location: Location::MonsterZone, sequence }
    }

    fn member(sequence: u32) -> Member {
        Member { at: at(sequence), code: Some(70095154), value: 4, required: false }
    }

    fn position() -> (Observation, Decision) {
        let card = |sequence| CardView {
            at: at(sequence),
            code: Some(70095154),
            position: Position::FACE_UP_ATTACK,
            attack: 1200,
            defense: 1000,
            level: 4,
            can_attack: true,
            battles: 0,
            counters: 0,
            coin_effect: Some(CoinEffect { code: 5, result: Coin::Heads }),
            negated: false,
        };
        let link = ChainLink { code: 5, controller: 1, source: at(0), targets: vec![at(1)] };
        let observation = Observation {
            me: 0,
            turn: 3,
            turn_player: Some(0),
            phase: Some(Phase::Main1),
            life_points: [8000, 7000],
            cards: vec![card(0), card(1)],
            pile_sizes: vec![(0, Location::Deck, 30), (1, Location::Deck, 29)],
            chain: vec![link.clone()],
            battle_attacker: Some(at(0)),
            battle_target: Some(at(1)),
            event_cards: vec![(at(0), Some(5))],
            summon_used: false,
            chain_known: true,
            can_attack_known: true,
            coin_toss: Some(CoinToss { player: 0, results: vec![Coin::Heads], source: Some(link) }),
        };
        let choice = |kind| Choice { kind, card: Some(member(0)), members: vec![member(1)], description: 95, place: Some(at(2)) };
        let decision = Decision {
            kind: DecisionKind::Chain { forced: false, triggers: false },
            hint: Hint::None,
            minimum: 1,
            maximum: 2,
            selected: vec![at(1)],
            subject: Some(5),
            choices: vec![choice(ChoiceKind::Activate), choice(ChoiceKind::Pass)],
        };
        (observation, decision)
    }

    #[test]
    fn anything_shown_or_asked_that_is_another_makes_another_number() {
        type Change = fn(&mut Observation, &mut Decision);
        let changes: Vec<Change> = vec![
            |_, _| {},
            |o, _| o.me = 1,
            |o, _| o.turn = 4,
            |o, _| o.turn_player = Some(1),
            |o, _| o.turn_player = None,
            |o, _| o.phase = Some(Phase::Main2),
            |o, _| o.phase = None,
            |o, _| o.life_points = [7000, 8000],
            |o, _| o.pile_sizes[0].2 = 29,
            |o, _| o.pile_sizes[1].1 = Location::Extra,
            |o, _| o.battle_attacker = None,
            |o, _| o.battle_target = None,
            |o, _| o.event_cards[0].1 = None,
            |o, _| o.event_cards.clear(),
            |o, _| o.summon_used = true,
            |o, _| o.chain_known = false,
            |o, _| o.can_attack_known = false,
            |o, _| o.coin_toss = None,
            |o, _| o.coin_toss.as_mut().unwrap().player = 1,
            |o, _| o.coin_toss.as_mut().unwrap().results[0] = Coin::Tails,
            |o, _| o.cards.swap(0, 1),
            |o, _| o.cards.truncate(1),
            |o, _| o.cards[1].at = at(3),
            |o, _| o.cards[1].at.controller = 1,
            |o, _| o.cards[1].at.location = Location::Graveyard,
            |o, _| o.cards[1].code = None,
            |o, _| o.cards[1].code = Some(6),
            |o, _| o.cards[1].position = Position::FACE_UP_DEFENSE,
            |o, _| o.cards[1].position = Position::FACE_DOWN_DEFENSE,
            |o, _| o.cards[1].attack = 1100,
            |o, _| o.cards[1].attack = -1200,
            |o, _| o.cards[1].defense = 1200,
            |o, _| o.cards[1].level = 5,
            |o, _| o.cards[1].can_attack = false,
            |o, _| o.cards[1].battles = 1,
            |o, _| o.cards[1].counters = 1,
            |o, _| o.cards[1].coin_effect = None,
            |o, _| o.cards[1].coin_effect = Some(CoinEffect { code: 5, result: Coin::Tails }),
            |o, _| o.cards[1].coin_effect = Some(CoinEffect { code: 6, result: Coin::Heads }),
            |o, _| o.cards[1].negated = true,
            |o, _| o.chain.clear(),
            |o, _| o.chain[0].code = 6,
            |o, _| o.chain[0].controller = 0,
            |o, _| o.chain[0].source = at(1),
            |o, _| o.chain[0].targets = vec![at(0)],
            |o, _| o.chain[0].targets.clear(),
            |_, d| d.kind = DecisionKind::Chain { forced: true, triggers: false },
            |_, d| d.kind = DecisionKind::Chain { forced: false, triggers: true },
            |_, d| d.kind = DecisionKind::Idle,
            |_, d| d.hint = Hint::Destroy,
            |_, d| d.minimum = 2,
            |_, d| d.maximum = 1,
            |_, d| d.selected.clear(),
            |_, d| d.subject = None,
            |_, d| d.choices.swap(0, 1),
            |_, d| d.choices.truncate(1),
            |_, d| d.choices[1].kind = ChoiceKind::Toggle,
            |_, d| d.choices[1].card = None,
            |_, d| d.choices[1].members.clear(),
            // The card an answer names is no member of it.
            |_, d| {
                let card = d.choices[1].card.take().unwrap();
                d.choices[1].members.insert(0, card);
            },
            |_, d| d.choices[1].description = 96,
            |_, d| d.choices[1].place = None,
            |_, d| d.choices[1].card = Some(member(1)),
            |_, d| d.choices[1].card.as_mut().unwrap().code = None,
            |_, d| d.choices[1].card.as_mut().unwrap().value = -4,
            |_, d| d.choices[1].card.as_mut().unwrap().required = true,
        ];
        let numbers: HashSet<u64> = changes
            .iter()
            .map(|change| {
                let (mut observation, mut decision) = position();
                change(&mut observation, &mut decision);
                digest(&observation, &decision).finish()
            })
            .collect();
        assert_eq!(numbers.len(), changes.len());
    }

    /// The number itself is held: were it another, a duel played again would
    /// place its cards in other zones.
    #[test]
    fn the_number_is_the_same_everywhere() {
        let (observation, decision) = position();
        assert_eq!(digest(&observation, &decision).finish(), 4_512_703_721_489_919_608);
    }
}
