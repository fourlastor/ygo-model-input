//! The seat of a caller: a policy whose decisions something outside takes.
//!
//! A seat of `ygo-policies` asks its [`Policy`] at every step of every
//! selection.  The policy here is the caller of a duel of the trainer: what
//! a network is not asked there is answered the same way (the deck's pilot
//! places the cards, a single answer is taken), and what it is asked is
//! shown as a [`View`], with the seat's own trail through the duel.
//!
//! Two things a duel's runner knows are read from the messages the seat is
//! fed: that a selection begins, and that the other seat was asked one,
//! which a table that speaks EDOPro's protocol tells a client with
//! `MSG_WAITING`.  Whoever feeds the seat tells its [`Progress`] of every
//! message, before the seat is fed it, and of every answer the seat gives.
//!
//! A network trained on all a player can tell of a duel ([`crate::account`])
//! is seated with a [`Progress::full`], which keeps the seat's account of
//! those messages, and with no pilot beside it ([`Caller::alone`]).

use std::sync::{Arc, Mutex, MutexGuard};

use ygo_policies::agent::Policy;
use ygo_policies::cards::CardDatabase;
use ygo_policies::model::{Decision, Observation};
use ygo_policies_ocgcore::message::{self, is_selection};
use ygo_policies_ocgcore::redact::{filter_update, redact};
use ygo_policies_ocgcore::wire::msg;
use ygo_policies_ocgcore::{Projection, Result};

use crate::account::Account;
use crate::trail::Trail;
use crate::view::{self, View};
use crate::Options;

/// What the seat's policy and whoever feeds the seat share of a duel.
#[derive(Default)]
struct Shared {
    trail: Trail,
    /// A selection has arrived and none of its steps is answered yet.
    fresh: bool,
    /// The steps answered of the selection being answered.
    step: usize,
    /// Selections the seat has answered.
    answers: usize,
    /// Decisions the caller took.
    decisions: usize,
    /// What the seat can tell of its duel, for a network that is told it.
    full: Option<Full>,
}

/// The duel as the seat is given it, with the account it keeps of it.
#[derive(Clone)]
struct Full {
    db: Arc<dyn CardDatabase>,
    projection: Projection,
    account: Account,
}

impl Full {
    fn new(db: Arc<dyn CardDatabase>) -> Self {
        Full { db, projection: Projection::new(None), account: Account::default() }
    }

    /// Take in a message as the seat does (`ygo_policies_ocgcore::Seat::feed`).
    fn hear(&mut self, message: &[u8]) -> Result<()> {
        if matches!(message.first(), Some(&msg::UPDATE_DATA | &msg::UPDATE_CARD)) {
            let mut update = message::parse(message)?;
            filter_update(&mut update, self.projection.seat)?;
            self.projection.apply(&update);
            return self.account.refreshed(&update, &self.projection);
        }
        let Some(visible) = redact(message, self.projection.seat)? else { return Ok(()) };
        let parsed = message::parse(&visible)?;
        self.projection.apply(&parsed);
        self.account.heard(&visible, &parsed, &self.projection)
    }
}

/// Where a caller's seat stands in its duel.  A clone is the same standing:
/// one is given to the seat's [`Caller`], the other kept by whoever feeds
/// the seat its messages.
#[derive(Clone, Default)]
pub struct Progress(Arc<Mutex<Shared>>);

impl Progress {
    /// The standing of a seat whose network is told all a player can tell of
    /// the duel ([`crate::account`]).  Its seat is one that keeps the cards it
    /// was shown (`ygo_policies_ocgcore::Seat::keeping`), its caller has no
    /// pilot ([`Caller::alone`]), and its table forwards what a card is now,
    /// as EDOPro's server does (`ygo_policies_ocgcore::wire::query::CURRENT`).
    pub fn full(db: Arc<dyn CardDatabase>) -> Self {
        Progress(Arc::new(Mutex::new(Shared { full: Some(Full::new(db)), ..Shared::default() })))
    }

    fn shared(&self) -> MutexGuard<'_, Shared> {
        self.0.lock().expect("the seat's trail is not poisoned")
    }

    /// A message of the duel, as the seat is fed it.
    pub fn received(&self, message: &[u8]) {
        let mut shared = self.shared();
        if let Some(full) = &mut shared.full {
            if message.first() == Some(&msg::START) {
                *full = Full::new(full.db.clone());
            }
            // A message that cannot be read stops the seat that is fed it.
            let _ = full.hear(message);
        }
        match message.first() {
            // The other seat is asked a selection, which it answers before
            // this one is asked again.
            Some(&msg::WAITING) => shared.trail.interrupt(),
            // A client is sent its own prompts only.
            Some(&id) if is_selection(id) => shared.fresh = true,
            _ => {}
        }
    }

    /// The seat answered a selection.
    pub fn answered(&self) {
        self.shared().answers += 1;
    }

    /// Decisions the caller took.
    pub fn decisions(&self) -> usize {
        self.shared().decisions
    }

    /// A new duel: nothing is kept of the one before.  The message that
    /// starts one may have been told already: the account began anew with it.
    pub fn restart(&self) {
        let mut shared = self.shared();
        *shared = Shared { full: shared.full.take(), ..Shared::default() };
    }
}

/// The policy of a caller's seat, with the deck's pilot asked alongside.
/// `ask` is shown each decision a network takes and answers with one of the
/// view's choices; without an answer the pilot's stands in, or the first
/// choice where the seat has no pilot.
pub struct Caller<A> {
    pilot: Option<Box<dyn Policy>>,
    options: Options,
    progress: Progress,
    ask: A,
}

impl<A: FnMut(View) -> Option<usize> + Send> Caller<A> {
    pub fn new(pilot: Box<dyn Policy>, options: Options, progress: Progress, ask: A) -> Self {
        Caller { pilot: Some(pilot), options, progress, ask }
    }

    /// The policy of a seat with no pilot beside it: that of a network told
    /// all a player can tell ([`Progress::full`]), which draws the zones its
    /// cards go to ([`Trail::zone`]) whatever `options` say of them.
    pub fn alone(options: Options, progress: Progress, ask: A) -> Self {
        let delegate_placement = options.delegate_placement || progress.shared().full.is_some();
        Caller { pilot: None, options: Options { delegate_placement, ..options }, progress, ask }
    }
}

impl<A: FnMut(View) -> Option<usize> + Send> Policy for Caller<A> {
    fn choose(&mut self, observation: &Observation, decision: &Decision) -> usize {
        let standing = self.progress.shared().trail.offered(observation, decision, &self.options);
        let label = self.pilot.as_mut().map(|pilot| pilot.choose(observation, decision).min(decision.choices.len() - 1));
        let first = standing.open.first().copied().unwrap_or(0);
        let mut choice = if standing.placement { label.unwrap_or(first) } else { first };
        // Nothing is held while the caller is asked: it may look at the
        // seat's progress, and it may take its time.
        let shown = {
            let mut shared = self.progress.shared();
            if std::mem::take(&mut shared.fresh) {
                shared.trail.asked(decision);
                shared.step = 0;
            }
            if standing.placement && shared.full.is_some() {
                choice = shared.trail.zone(observation, decision);
            }
            standing.real.then(|| {
                let (step, answers) = (shared.step, shared.answers);
                let mut shown = match &shared.full {
                    Some(Full { db, projection, account }) => {
                        account.view(observation, decision, &standing.open, &shared.trail, (step, answers), projection, &**db)
                    }
                    None => {
                        let mut shown = view::view(observation, decision, &standing.open);
                        shared.trail.stamp(&mut shown, observation, step, answers);
                        shown
                    }
                };
                shown.label = label.and_then(|label| standing.open.iter().position(|index| *index == label));
                shown.pilot = shown.label;
                shown
            })
        };
        let taken = shown.map(|shown| (self.ask)(shown).and_then(|index| standing.open.get(index).copied()));
        let mut shared = self.progress.shared();
        match taken {
            Some(Some(taken)) => {
                choice = taken;
                shared.trail.remember(&decision.choices[choice], self.options.history);
                shared.decisions += 1;
            }
            // The caller gave no answer: the pilot's stands in for it.
            Some(None) => choice = label.unwrap_or(first),
            None => {}
        }
        let Shared { trail, full, .. } = &mut *shared;
        trail.note(decision, choice);
        if let Some(Full { projection, account, .. }) = full {
            account.answered(projection, decision, choice);
        }
        shared.step += 1;
        choice
    }
}

#[cfg(test)]
mod tests {
    use ygo_policies::cards::MemoryCards;

    use super::*;
    use crate::trail::tests::{observation, placement};

    #[test]
    fn a_seat_that_draws_its_zones_is_asked_for_none() {
        let asks = |progress: Progress| {
            let (mut asked, options) = (0, Options { delegate_placement: false, ..Options::default() });
            let mut caller = Caller::alone(options, progress, |_| {
                asked += 1;
                Some(4)
            });
            let zones: Vec<usize> = (0..50).map(|life| caller.choose(&observation(3, life), &placement())).collect();
            drop(caller);
            (asked, zones)
        };
        let (asked, zones) = asks(Progress::full(Arc::new(MemoryCards::default())));
        assert_eq!(asked, 0);
        assert!((0..5).all(|zone| zones.contains(&zone)), "{zones:?}");
        // Any other network that answers alone is asked for them, where its
        // options say so.
        assert_eq!(asks(Progress::default()), (50, vec![4; 50]));
    }
}
