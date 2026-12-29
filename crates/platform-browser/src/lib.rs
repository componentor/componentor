//! Componentor's core in a browser. For now it has what the builder needs: the same renderer and the same edits as on
//! the server (record 0005, decision 15). The rest of decisions 11, 12 and 14 of record 0001 comes later.
//!
//! There's nothing between this and the script: no generated code, and four functions. The script asks [`room`] for a
//! place to put its question, writes it there as JSON in UTF-8, calls [`act`], and reads the answer at [`answer`], which
//! is [`length`] bytes long. The answer stays there until the next question. What can be asked is in [`builder`].

pub mod builder;
mod history;
mod merge;
mod random;

use std::cell::RefCell;

use builder::Builder;

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

#[derive(Default)]
struct State {
    question: Vec<u8>,
    answer: Vec<u8>,
    builder: Builder,
}

/// A place for a question that is `length` bytes long.
#[unsafe(no_mangle)]
pub extern "C" fn room(length: usize) -> *mut u8 {
    STATE.with_borrow_mut(|state| {
        state.question.clear();
        state.question.resize(length, 0);
        state.question.as_mut_ptr()
    })
}

/// Do what the question asks.
#[unsafe(no_mangle)]
pub extern "C" fn act() {
    STATE.with_borrow_mut(|state| {
        let question = std::mem::take(&mut state.question);
        state.answer = state.builder.answer(&question).to_string().into_bytes();
    });
}

/// Where the answer is.
#[unsafe(no_mangle)]
pub extern "C" fn answer() -> *const u8 {
    STATE.with_borrow(|state| state.answer.as_ptr())
}

/// How long the answer is.
#[unsafe(no_mangle)]
pub extern "C" fn length() -> usize {
    STATE.with_borrow(|state| state.answer.len())
}
