//! How much a person and their AI tools can ask of the site in a while. Someone who is signed in is trusted with
//! the content, but not with all of the server: a tool can go wrong, and a login can be stolen.
//!
//! | Module | What it does |
//! |---|---|
//! | `amounts` | counts calls and bytes in the database, so the limits hold for all copies of the server together |
//! | `turns` | lets only a few calls of one person run at once. It guards this copy's own memory and connections, so each copy counts for itself |
//! | `room` | keeps some of the disk free, so that a full one never stops the site in the middle of something |
//! | `storage` | the site's storage, where each write counts |
//!
//! What a person does in the dashboard and what their tools do is counted apart. So a tool that has used up all it may
//! never keeps its person from writing.

mod amounts;
mod room;
mod storage;
mod turns;

use std::time::Duration;

use componentor_accounts::rate_limits::TooMany;
use componentor_core::access::{Caller, Through};

use crate::changes::uuid;
use amounts::Amount;
pub use amounts::clean_up;
pub use room::{May, Room};
pub use storage::Counted;
pub use turns::Turn;
use turns::{Key, Line};

const MINUTE: Duration = Duration::from_mins(1);
const HOUR: Duration = Duration::from_hours(1);
const MIB: u64 = 1024 * 1024;

/// Calls by a person, in all their windows. The editor saves again as soon as the last save is answered, and every
/// other window with the same entry then reads it: about 20 a second for someone who types without a pause in four
/// windows.
const CALLS: Amount = Amount::new("calls", 10_000, MINUTE.saturating_mul(5));
/// Calls by all the tools of one person. Each connection has a limit of its own as well.
const TOOL_CALLS: Amount = Amount::new("tool-calls", 1_000, MINUTE.saturating_mul(5));

/// Bytes that a person has written and that stay in the history. Two people who type in the same entry take turns,
/// so each save stays: a page of 100 KB, without a pause, is about this much. An hour, so that whoever reaches it
/// never waits long.
const WRITTEN: Amount = Amount::new("written", 2_048 * MIB, HOUR);
/// The same for all the tools of one person: 4,000 changes of a page of 50 KB a day.
const TOOL_WRITTEN: Amount = Amount::new("tool-written", 200 * MIB, HOUR.saturating_mul(24));

/// Bytes of pictures that a person has sent, whatever came of them: 400 of the largest ones. An upload may begin as long
/// as there is anything left, so this can be passed by the few files that arrive at the same time.
const UPLOADED: Amount = Amount::new("uploaded", 10 * 1_024 * MIB, HOUR.saturating_mul(24));

/// The same for all the tools of one person: 40 of the largest ones, or hundreds of usual photos.
const TOOL_UPLOADED: Amount = Amount::new("tool-uploaded", 1_024 * MIB, HOUR.saturating_mul(24));

/// Calls at once by one person in the dashboard, of those that read and those that change something. A browser sends six at
/// most over HTTP/1.1.
const AT_ONCE: Line = Line::new(8, 64);
/// Calls at once over one connection, and by all the tools of one person.
const AT_ONCE_FOR_A_CONNECTION: Line = Line::new(4, 16);
const AT_ONCE_FOR_TOOLS: Line = Line::new(8, 32);

/// Hashing passwords, for everyone together. Each needs 32 MiB and a whole core for a moment (`people::passwords`), so
/// strangers who guess can use up neither. The line is a few seconds long.
const PASSWORDS: Line = Line::new(2, 64);

/// Wait for a turn to hash a password.
pub async fn to_hash() -> Result<Turn, TooMany> {
    turns::take(Key::Passwords, PASSWORDS).await
}

/// Count a call and wait for its turn. It lasts until the answer is made.
pub async fn enter(caller: &Caller) -> laravel::Result<Result<Vec<Turn>, TooMany>> {
    let person = uuid(caller.user);
    let calls = match &caller.through {
        Through::Dashboard | Through::Program(_) | Through::Plugin { .. } => CALLS,
        Through::Ai(_) => TOOL_CALLS,
    };
    if let Err(too_many) = amounts::spend(calls, person, 1).await? {
        return Ok(Err(too_many));
    }
    let mut turns = Vec::new();
    for (key, line) in lines(caller) {
        match turns::take(key, line).await {
            Ok(turn) => turns.push(turn),
            Err(too_many) => return Ok(Err(too_many)),
        }
    }
    Ok(Ok(turns))
}

/// The same for a call that only reads. It never waits for one that writes.
pub async fn enter_to_read(caller: &Caller) -> laravel::Result<Result<Vec<Turn>, TooMany>> {
    // Each call of a tool is counted with a write before it gets here.
    if matches!(caller.through, Through::Ai(_)) {
        return enter(caller).await;
    }
    let person = uuid(caller.user);
    if let Err(too_many) = amounts::spend_afterwards(CALLS, person).await? {
        return Ok(Err(too_many));
    }
    Ok(turns::take(Key::Reader(person), AT_ONCE).await.map(|turn| vec![turn]))
}

/// Whether someone may send one more file today. How many of them there are at once is up to
/// [`Uploads`](crate::media::Uploads).
pub async fn may_send(caller: &Caller) -> laravel::Result<Result<(), TooMany>> {
    amounts::room_for(uploaded(caller), uuid(caller.user), 1).await
}

/// Count the bytes of a file that was sent, also when nothing came of it.
pub async fn received(caller: &Caller, bytes: u64) -> laravel::Result<()> {
    amounts::note(uploaded(caller), uuid(caller.user), bytes).await?;
    Ok(())
}

const fn uploaded(caller: &Caller) -> Amount {
    match &caller.through {
        Through::Dashboard | Through::Program(_) | Through::Plugin { .. } => UPLOADED,
        Through::Ai(_) => TOOL_UPLOADED,
    }
}

/// Where a call stands in line.
fn lines(caller: &Caller) -> Vec<(Key, Line)> {
    let person = uuid(caller.user);
    match &caller.through {
        Through::Dashboard | Through::Program(_) | Through::Plugin { .. } => vec![(Key::Person(person), AT_ONCE)],
        // Always in this order, so that no two wait for each other.
        Through::Ai(connection) => vec![
            (Key::Connection(connection.id.clone()), AT_ONCE_FOR_A_CONNECTION),
            (Key::Tools(person), AT_ONCE_FOR_TOOLS),
        ],
    }
}

/// Whether a call stands in one of the lines that this caller's calls stand in. For tests, which can then see that
/// a call waits without a guess about how long it takes.
#[doc(hidden)]
#[must_use]
pub fn is_anyone_waiting(caller: &Caller) -> bool {
    let reader = Key::Reader(uuid(caller.user));
    turns::waiting(&reader) > 0 || lines(caller).iter().any(|(key, _)| turns::waiting(key) > 0)
}
