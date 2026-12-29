//! What this person did, so that it can be undone (record 0005, decision 30).
//!
//! Each step is the page before it and after it. Undoing one takes that change back from the page as it is now, so what
//! others did since then stays. A step that somebody else has built on can't be undone, and that's what the answer says.

use componentor_core::Result;
use componentor_core::page::Page;

/// The most steps to remember. Pages share nothing between them, so this is also what the memory of a browser takes.
const MOST: usize = 200;

/// One thing that somebody did.
#[derive(Debug, Clone)]
struct Step {
    before: Page,
    after: Page,
    /// Steps with the same key after each other are one, such as the letters of a word.
    key: Option<String>,
    /// What it was about, for the script to show again.
    about: Vec<String>,
}

/// The steps, and those that were undone.
#[derive(Debug, Default)]
pub struct History {
    done: Vec<Step>,
    undone: Vec<Step>,
}

/// What became of the page when a step was taken back or done again.
#[derive(Debug, PartialEq)]
pub enum Turned {
    /// There's nothing to undo, or to do again.
    Nothing,
    /// The new page, and what the step was about.
    Page(Box<Page>, Vec<String>),
    /// Somebody else has changed the same since. The step is forgotten.
    Clashed,
}

impl History {
    /// Somebody made `before` into `after`.
    pub fn add(&mut self, before: &Page, after: &Page, key: Option<&str>, about: Vec<String>) {
        if before == after {
            return;
        }
        self.undone.clear();
        let is_more = |last: &&mut Step| key.is_some() && last.key.as_deref() == key && last.after == *before;
        if let Some(last) = self.done.last_mut().filter(is_more) {
            last.after = after.clone();
            return;
        }
        if self.done.len() == MOST {
            self.done.remove(0);
        }
        self.done.push(Step {
            before: before.clone(),
            after: after.clone(),
            key: key.map(str::to_owned),
            about,
        });
    }

    /// Take the last step back from `now`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`](componentor_core::Error::Invalid) when the page would break a rule without it.
    pub fn undo(&mut self, now: &Page) -> Result<Turned> {
        turn(&mut self.done, &mut self.undone, now, |step| {
            (&step.before, &step.after)
        })
    }

    /// Do the last step that was undone again.
    ///
    /// # Errors
    ///
    /// As [`undo`](Self::undo).
    pub fn redo(&mut self, now: &Page) -> Result<Turned> {
        turn(&mut self.undone, &mut self.done, now, |step| {
            (&step.after, &step.before)
        })
    }

    /// Whether something can be undone, and done again.
    pub const fn has(&self) -> (bool, bool) {
        (!self.done.is_empty(), !self.undone.is_empty())
    }
}

fn turn(
    from: &mut Vec<Step>,
    to: &mut Vec<Step>,
    now: &Page,
    ends: impl Fn(&Step) -> (&Page, &Page),
) -> Result<Turned> {
    let Some(mut step) = from.pop() else {
        return Ok(Turned::Nothing);
    };
    let (back, left) = ends(&step);
    let Ok(page) = now.revert(back, left)? else {
        return Ok(Turned::Clashed);
    };
    // What is typed after this is something new.
    step.key = None;
    let about = step.about.clone();
    to.push(step);
    Ok(Turned::Page(Box::new(page), about))
}
