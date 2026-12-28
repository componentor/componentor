//! A new version has proved itself when it has run for ten minutes, and not when it has answered once (record 0012,
//! Decision 24). Until then, the third time that it ends by itself with an error is the last.
//!
//! The time is counted while it runs, and written down, so it goes on after a restart. It's the time of a clock that only
//! goes forward and that stands still while the computer sleeps, so nobody's setting of the clock counts. It begins when the
//! site listens. Being stopped or a power cut says nothing about the version, and counts for nothing.
//!
//! Neither does an end because of something [outside](super::elsewhere) the version. But a version can break its own way to
//! the database, and thinks then that the database is gone. So the starter looks whether the version before works on the
//! same settings, and asks the new one once more, because the database may have come back meanwhile. If only the older one
//! works, the site goes back, and the new one may try again a day later.

use std::time::Duration;

use laravel::str::Uuid;
use tokio::time::{Instant, sleep};

use super::programs::{Programs, State, Step, Switch, Trial, What, Why};

/// How long it must have run, in all.
pub const LONG_ENOUGH: Duration = Duration::from_mins(10);
/// How often it may end with an error before that. The last of them ends the trial.
pub const TOO_OFTEN: u32 = 3;
/// How often the time is written down. After a power cut, at most this much is counted again.
const EVERY: Duration = Duration::from_mins(1);

/// Counts for the version that runs, if it's on trial.
#[derive(Debug)]
pub struct Counting<'a> {
    programs: &'a Programs,
    /// The one that is counted for. Another one may follow while this runs.
    trial: Option<Uuid>,
    /// Since when it runs, and that isn't counted yet. Nothing before it listens.
    since: Option<Instant>,
}

impl<'a> Counting<'a> {
    pub fn begin(programs: &'a Programs) -> Self {
        let state = programs.read().ok().flatten();
        Self {
            programs,
            trial: state.and_then(|state| Some(state.trial?.id)),
            since: None,
        }
    }

    /// The site can be asked for pages now.
    pub fn listens(&mut self) {
        self.since = Some(Instant::now());
    }

    /// Write down now and then how long it has run. Never ends.
    pub async fn go_on(&mut self) -> std::convert::Infallible {
        while self.trial.is_some() {
            sleep(EVERY).await;
            self.count(|_| ());
        }
        std::future::pending().await
    }

    /// The version has ended. With an error, it says so. True when the site goes on: it's started again, or the third time,
    /// going back is written down. Not when that can't be written, because then nobody would count.
    pub fn end(mut self, error: Option<String>) -> bool {
        let mut goes_on = false;
        let is_written = self.count(|state| {
            if let Some(error) = error {
                goes_on = state.ended_with_an_error(error) || state.trial.is_some();
            }
        });
        goes_on && is_written
    }

    /// False when it can't be written, or there's no trial.
    fn count(&mut self, then: impl FnOnce(&mut State)) -> bool {
        let Some(id) = self.trial else { return false };
        let now = Instant::now();
        let ran = self.since.map_or(Duration::ZERO, |since| now - since);
        let counted = self.programs.change(|state| {
            state.ran(id, ran);
            if state.trial.as_ref().is_some_and(|trial| trial.id == id) {
                then(state);
            }
            state.trial.as_ref().is_some_and(|trial| trial.id == id)
        });
        match counted {
            Ok(goes_on) => {
                self.since = self.since.and(Some(now));
                if !goes_on {
                    self.trial = None;
                }
                true
            }
            // Such as on a full disk. It's written the next time.
            Err(error) => {
                eprintln!("`{}` can't be written: {error}", self.programs.folder().display());
                false
            }
        }
    }
}

impl State {
    /// The version on trial has run for this much longer.
    fn ran(&mut self, id: Uuid, time: Duration) {
        let Some(trial) = self.trial.as_mut().filter(|trial| trial.id == id) else {
            return;
        };
        trial.ran = trial
            .ran
            .saturating_add(u64::try_from(time.as_millis()).unwrap_or(u64::MAX));
        if Duration::from_millis(trial.ran) >= LONG_ENOUGH {
            self.trial = None;
        }
    }

    /// Counts for its trial. The last time, going back is written down, and this is true.
    pub fn ended_with_an_error(&mut self, error: String) -> bool {
        let Some(trial) = self.trial.as_mut() else {
            return false;
        };
        trial.ended += 1;
        trial.ended >= TOO_OFTEN && self.leave(Why::new(What::Unsteady, error))
    }

    /// End the trial, and write down that the site goes back. It's done as after a version that didn't work. False when there
    /// is no trial, or somebody wants another version already.
    pub fn leave(&mut self, why: Why) -> bool {
        if self.switch.is_some() {
            return false;
        }
        let Some(Trial {
            id,
            from,
            by_hand,
            undo,
            copies,
            beside,
            ..
        }) = self.trial.take()
        else {
            return false;
        };
        self.switch = Some(Switch {
            id,
            from,
            to: self.current,
            step: Step::Returning,
            tries: 0,
            by_hand,
            migrates: false,
            undo,
            changed: undo,
            // Not the copy from before the update: people have written since.
            copy_exists: !copies,
            copies,
            after_trial: true,
            failing: Vec::new(),
            why: Some(why),
            beside,
            undone_by: None,
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updates::programs::{Text, this};

    fn world(undo: bool) -> (tempfile::TempDir, Programs) {
        let site = tempfile::tempdir().unwrap();
        let programs = Programs::of(site.path());
        programs
            .change(|state| {
                state.switch = Some(Switch {
                    id: Uuid::nil(),
                    from: this(),
                    to: "90.0.0".parse().unwrap(),
                    step: Step::Trying,
                    tries: 1,
                    by_hand: false,
                    migrates: undo,
                    undo,
                    changed: undo,
                    copy_exists: false,
                    copies: true,
                    after_trial: false,
                    failing: Vec::new(),
                    why: None,
                    beside: false,
                    undone_by: None,
                });
                state.finish(true, 0);
            })
            .unwrap();
        (site, programs)
    }

    fn state(programs: &Programs) -> State {
        programs.read().unwrap().unwrap()
    }

    /// Runs for as long as the test says, by the test's own clock, and then ends.
    async fn run(programs: &Programs, time: Duration, error: Option<&str>) {
        let mut counting = Counting::begin(programs);
        counting.listens();
        tokio::select! {
            () = sleep(time) => {}
            never = counting.go_on() => match never {},
        }
        counting.end(error.map(str::to_owned));
    }

    #[tokio::test(start_paused = true)]
    async fn three_errors_are_enough_however_it_is_started_again() {
        let (_site, programs) = world(true);
        run(&programs, Duration::from_secs(5), Some("exit 101")).await;
        // Somebody stops it, which says nothing.
        run(&programs, Duration::from_secs(5), None).await;
        run(&programs, Duration::from_mins(4), Some("exit 101")).await;
        let trial = state(&programs).trial.unwrap();
        assert_eq!((trial.ended, trial.ran), (2, 250_000));
        assert_eq!(state(&programs).switch, None);
        run(&programs, Duration::from_secs(1), Some("exit 101")).await;
        let mut state = state(&programs);
        let switch = state.switch.clone().unwrap();
        assert_eq!(
            (switch.step, switch.from, switch.to),
            (Step::Returning, this(), "90.0.0".parse().unwrap())
        );
        assert_eq!(switch.why.as_ref().unwrap().what, What::Unsteady);
        // What was written since is copied first.
        assert!(switch.undo && switch.changed && !switch.copy_exists);
        state.finish(false, 1);
        assert_eq!((state.current, state.trial), (this(), None));
        assert_eq!(state.not_by_itself, [Text("90.0.0".parse().unwrap())]);
    }

    #[tokio::test(start_paused = true)]
    async fn ten_minutes_in_all_are_proof() {
        let (_site, programs) = world(false);
        for _ in 0..2 {
            run(&programs, Duration::from_secs(4 * 60 + 59), Some("exit 1")).await;
        }
        assert!(state(&programs).trial.is_some(), "two seconds are missing");
        run(&programs, Duration::from_secs(2), Some("exit 1")).await;
        // Proved, and then it ended. That is an error like any other.
        assert_eq!(state(&programs).trial, None);
        assert_eq!(state(&programs).switch, None);
        assert_eq!(state(&programs).current, "90.0.0".parse().unwrap());
    }

    /// As for a database that doesn't answer for a while.
    #[tokio::test(start_paused = true)]
    async fn a_version_that_never_listens_proves_nothing() {
        let (_site, programs) = world(false);
        let mut counting = Counting::begin(&programs);
        tokio::select! {
            () = sleep(Duration::from_mins(30)) => {}
            never = counting.go_on() => match never {},
        }
        assert!(!counting.end(None));
        let trial = state(&programs).trial.unwrap();
        assert_eq!((trial.ran, trial.ended), (0, 0));
    }

    #[test]
    fn a_version_that_something_outside_it_stopped_may_come_back_a_day_later() {
        let (_site, programs) = world(true);
        let mut state = state(&programs);
        let version = "90.0.0".parse().unwrap();
        assert!(state.leave(Why::new(What::Elsewhere, "")));
        state.finish(false, 1000);
        assert_eq!((state.current, state.not_by_itself.len()), (this(), 0));
        let day = 24 * 60 * 60;
        assert!(state.is_put_off(version, 1000) && state.is_put_off(version, 999 + day));
        // A day later, and with a clock that was a year ahead then.
        assert!(!state.is_put_off(version, 1000 + day) && !state.is_put_off(version, 1000 - 365 * day));
        assert!(!state.is_put_off(this(), 1000));
        // It works the next time, or it's its own fault after all.
        state.switch = Some(Switch::between(this(), version));
        let mut other = state.clone();
        state.finish(true, 1000 + day);
        assert_eq!(state.later, []);
        other.finish(false, 1000 + day);
        assert_eq!((other.later.len(), other.not_by_itself), (0, vec![Text(version)]));
    }

    /// Without its end, as when the power goes.
    #[tokio::test(start_paused = true)]
    async fn the_time_is_written_down_while_it_runs() {
        let (_site, programs) = world(false);
        let mut cut_off = Counting::begin(&programs);
        cut_off.listens();
        tokio::select! {
            () = sleep(Duration::from_secs(9 * 60 + 30)) => {}
            never = cut_off.go_on() => match never {},
        }
        assert_eq!(state(&programs).trial.unwrap().ran, 9 * 60_000);
        let mut counting = Counting::begin(&programs);
        counting.listens();
        tokio::select! {
            () = sleep(Duration::from_secs(61)) => {}
            never = counting.go_on() => match never {},
        }
        assert_eq!(state(&programs).trial, None);
    }

    #[tokio::test(start_paused = true)]
    async fn a_version_that_somebody_chose_meanwhile_is_not_undone() {
        let (_site, programs) = world(false);
        for _ in 0..2 {
            run(&programs, Duration::from_secs(1), Some("exit 1")).await;
        }
        let next = Switch {
            to: "91.0.0".parse().unwrap(),
            from: "90.0.0".parse().unwrap(),
            step: Step::Planned,
            ..Switch::between(this(), "90.0.0".parse().unwrap())
        };
        programs.change(|state| state.switch = Some(next.clone())).unwrap();
        run(&programs, Duration::from_secs(1), Some("exit 1")).await;
        assert_eq!(state(&programs).switch, Some(next));
    }
}
