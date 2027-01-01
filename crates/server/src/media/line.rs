//! How many files a person can have on their way to this copy of the server, and whose is next (record 0009, Decision
//! 15).
//!
//! Making the copies of a picture takes seconds, all of a processor and much memory. So one file is in the works at a
//! time, never on the threads that answer visitors, and the others wait in line. They wait on the disk and not in
//! memory.
//!
//! Nobody can keep others out, however slowly their files arrive and however many they have. The limit is each person's
//! own, a file stands in line only when all of it is here, and people take turns: whoever comes with one photo goes
//! before the second of somebody with ten.

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use componentor_core::access::{Caller, Through};
use laravel::str::Uuid;
use tokio::sync::watch;
use tokio::time::Instant;

use super::disk::{Disk, Full, Promise, Space};
use crate::changes::uuid;

/// How many files a person can have on their way, from the first byte until the picture is saved. All of them can be on
/// the disk meanwhile, each as large as a file can be.
pub const MOST_FOR_A_PERSON: usize = 10;
/// How many can be by all the AI tools of one person. They count apart, so a tool never keeps its person from uploading.
pub const MOST_FOR_TOOLS: usize = 4;
/// For how long it's remembered that a file was stopped because it took too long.
const REMEMBERED: Duration = Duration::from_hours(1);
/// After so many of them in that time, somebody can only go on when the first one is forgotten.
const MOST_STUCK: usize = 2;
/// How often somebody in line hears how many are ahead, at most.
const BETWEEN_NEWS: Duration = Duration::from_secs(1);

/// Whose uploads are counted together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Whose {
    /// A person's own.
    Person(Uuid),
    /// Those of all their AI tools.
    Tools(Uuid),
}

impl Whose {
    #[must_use]
    pub fn of(caller: &Caller) -> Self {
        match caller.through {
            Through::Dashboard | Through::Program(_) | Through::Plugin { .. } => Self::Person(uuid(caller.user)),
            Through::Ai(_) => Self::Tools(uuid(caller.user)),
        }
    }

    /// The person, whoever does it for them.
    const fn person(self) -> Uuid {
        match self {
            Self::Person(id) | Self::Tools(id) => id,
        }
    }

    const fn most(self) -> usize {
        match self {
            Self::Person(_) => MOST_FOR_A_PERSON,
            Self::Tools(_) => MOST_FOR_TOOLS,
        }
    }
}

/// The uploads on this copy of the server.
#[derive(Debug, Default)]
pub struct Uploads {
    on_their_way: Mutex<BTreeMap<Whose, usize>>,
    /// No more files are taken, because the server is about to stop.
    is_closed: AtomicBool,
    line: Mutex<Line>,
    disk: Arc<Disk>,
}

impl Uploads {
    /// A place for one more file of theirs, or for several, if they can have so many.
    pub fn place(self: &Arc<Self>, whose: Whose, files: usize) -> Option<Place> {
        let mut all = self.on_their_way.lock().unwrap_or_else(PoisonError::into_inner);
        if self.is_closed.load(Ordering::Relaxed) {
            return None;
        }
        let theirs = all.get(&whose).copied().unwrap_or_default() + files;
        if theirs > whose.most() {
            return None;
        }
        all.insert(whose, theirs);
        Some(Place(Arc::new(Taken {
            uploads: Arc::clone(self),
            whose,
            files,
        })))
    }

    /// Take no more files, if none is on its way. False when there is one.
    pub fn close(&self) -> bool {
        // As long as this is held, nobody gets a place.
        let all = self.on_their_way.lock().unwrap_or_else(PoisonError::into_inner);
        if all.is_empty() {
            self.is_closed.store(true, Ordering::Relaxed);
        }
        all.is_empty()
    }

    /// Take files again.
    pub fn open(&self) {
        self.is_closed.store(false, Ordering::Relaxed);
    }

    /// The same on a computer with another disk, for tests.
    #[doc(hidden)]
    #[must_use]
    pub fn on_a_disk_that_has(space: fn(&Path) -> Option<Space>) -> Self {
        Self {
            disk: Arc::new(Disk::that_has(space)),
            ..Self::default()
        }
    }

    /// A file of somebody took so long that it was stopped.
    #[doc(hidden)]
    pub fn got_stuck(&self, whose: Whose) {
        self.line().stuck.entry(whose).or_default().push(Instant::now());
    }

    /// How long somebody has to wait until they can send files again, because several took too long.
    #[must_use]
    pub fn pause(&self, whose: Whose) -> Option<Duration> {
        let now = Instant::now();
        let mut line = self.line();
        line.forget(now);
        let times = line.stuck.get(&whose).filter(|times| times.len() >= MOST_STUCK)?;
        Some(REMEMBERED.saturating_sub(now.duration_since(times[times.len() - MOST_STUCK])))
    }

    fn line(&self) -> MutexGuard<'_, Line> {
        self.line.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// For one or more files, until it and all of its clones are dropped.
#[derive(Debug, Clone)]
pub struct Place(Arc<Taken>);

#[derive(Debug)]
struct Taken {
    uploads: Arc<Uploads>,
    whose: Whose,
    files: usize,
}

impl Place {
    /// Room on the disk for a file that says it has so many bytes.
    pub(super) fn promise(&self, folder: Option<PathBuf>, bytes: u64) -> Result<Promise, Full> {
        self.0.uploads.disk.promise(folder, self.0.whose.person(), bytes)
    }

    /// A file of theirs took so long that it was stopped.
    pub(super) fn got_stuck(&self) {
        self.0.uploads.got_stuck(self.0.whose);
    }

    pub(super) fn pause(&self) -> Option<Duration> {
        self.0.uploads.pause(self.0.whose)
    }

    /// Stand in line. The file is here now.
    pub(super) fn wait(&self) -> Ticket {
        let uploads = Arc::clone(&self.0.uploads);
        let (number, ahead) = uploads.line().join(self.0.whose);
        Ticket { uploads, number, ahead }
    }
}

impl Drop for Taken {
    fn drop(&mut self) {
        let mut all = self.uploads.on_their_way.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(theirs) = all.get_mut(&self.whose) {
            *theirs -= self.files;
            if *theirs == 0 {
                all.remove(&self.whose);
            }
        }
    }
}

/// When somebody had their last turn, or came. Whoever has the lowest is next.
type Since = u64;

/// Those whose files are here.
///
/// Somebody whose file took so long that it was stopped waits behind everyone else for an hour. It can be an unusual file
/// or a busy server, and then it still works out. But nobody else has to wait for that again and again.
///
/// Whoever's last turn is the longest ago is next. Somebody who comes, or comes back, stands behind everybody who
/// waited meanwhile, and before the one who has the turn right now. So with one file at a time you get as many turns as
/// somebody who sends ten at once, and not more.
#[derive(Debug, Default)]
struct Line {
    in_the_works: Option<u64>,
    /// Only those who have files here.
    waiting: BTreeMap<Whose, Theirs>,
    /// When files of somebody took so long that they were stopped, in the last hour.
    stuck: BTreeMap<Whose, Vec<Instant>>,
    /// Who had the last turn. All others who are gone can be forgotten, because theirs was before anybody who comes now.
    last: Option<Whose>,
    turns: u64,
    /// How many have come. Their numbers are the order that they came in.
    came: u64,
}

/// What somebody has in the line.
#[derive(Debug)]
struct Theirs {
    since: Since,
    /// Their files, each with who hears how many are ahead.
    files: BTreeMap<u64, watch::Sender<usize>>,
}

impl Line {
    /// When the turn that was given out last began, in halves, so that there is room for those who come meanwhile.
    const fn now(&self) -> Since {
        self.turns * 2
    }

    /// Whether the files of somebody go behind those of everyone else.
    fn is_behind(&self, whose: Whose) -> bool {
        self.stuck.contains_key(&whose)
    }

    /// Forget what is longer ago than an hour.
    fn forget(&mut self, now: Instant) {
        self.stuck.retain(|_, times| {
            times.retain(|time| now.duration_since(*time) < REMEMBERED);
            !times.is_empty()
        });
    }

    fn join(&mut self, whose: Whose) -> (u64, watch::Receiver<usize>) {
        let number = self.came;
        self.came += 1;
        let (tell, ahead) = watch::channel(usize::MAX);
        let since = if self.last == Some(whose) {
            self.now()
        } else {
            self.now().saturating_sub(1)
        };
        let theirs = self.waiting.entry(whose).or_insert_with(|| Theirs {
            since,
            files: BTreeMap::new(),
        });
        theirs.files.insert(number, tell);
        self.go_on();
        (number, ahead)
    }

    fn leave(&mut self, number: u64) {
        self.in_the_works.take_if(|working| *working == number);
        self.waiting.retain(|_, theirs| {
            theirs.files.remove(&number);
            !theirs.files.is_empty()
        });
        self.go_on();
    }

    /// Give the next one the turn if nobody has it, and tell the others how many are ahead of them now. All of it follows
    /// from the order, which is worked out once.
    fn go_on(&mut self) {
        self.forget(Instant::now());
        let mut order: BTreeSet<(bool, Since, u64, Whose)> = BTreeSet::new();
        for (whose, theirs) in &self.waiting {
            order.extend(
                theirs
                    .files
                    .keys()
                    .next()
                    .map(|first| (self.is_behind(*whose), theirs.since, *first, *whose)),
            );
        }
        if self.in_the_works.is_none()
            && let Some((is_behind, _, number, whose)) = order.pop_first()
        {
            self.turns += 1;
            let now = self.now();
            self.in_the_works = Some(number);
            self.last = Some(whose);
            if let Entry::Occupied(mut theirs) = self.waiting.entry(whose) {
                theirs.get_mut().since = now;
                if let Some(tell) = theirs.get_mut().files.remove(&number) {
                    tell.send_replace(0);
                }
                match theirs.get().files.keys().next() {
                    Some(next) => drop(order.insert((is_behind, now, *next, whose))),
                    None => drop(theirs.remove()),
                }
            }
        }
        // As if each of them had their turn now, one after the other.
        let (mut turn, mut ahead) = (self.now(), 1);
        while let Some((is_behind, _, number, whose)) = order.pop_first() {
            let Some(theirs) = self.waiting.get(&whose) else {
                continue;
            };
            let mut files = theirs.files.range(number..);
            if let Some((_, tell)) = files.next() {
                // Only those for whom it's different wake up.
                tell.send_if_modified(|before| std::mem::replace(before, ahead) != ahead);
            }
            ahead += 1;
            turn += 2;
            order.extend(files.next().map(|(next, _)| (is_behind, turn, *next, whose)));
        }
    }
}

/// A place in the line. Dropping it lets the next one go on.
#[derive(Debug)]
pub(super) struct Ticket {
    uploads: Arc<Uploads>,
    number: u64,
    /// How many are ahead. It's our turn when nobody is.
    ahead: watch::Receiver<usize>,
}

impl Ticket {
    /// Wait until it's our turn. `tell` hears how many are ahead when that changes, but not more often than people can
    /// read it.
    pub async fn turn(&mut self, mut tell: impl FnMut(usize)) -> laravel::Result<()> {
        let mut told = None;
        loop {
            let ahead = *self.ahead.borrow_and_update();
            if ahead == 0 {
                return Ok(());
            }
            if told != Some(ahead) {
                tell(ahead);
                told = Some(ahead);
            }
            tokio::select! {
                biased;
                now = self.ahead.wait_for(|ahead| *ahead == 0) => {
                    now?;
                    return Ok(());
                }
                () = tokio::time::sleep(BETWEEN_NEWS) => {}
            }
            let news = *self.ahead.borrow_and_update();
            if Some(news) == told {
                self.ahead.changed().await?;
            }
        }
    }

    /// Do the work, now that it's our turn. It goes on when whoever asked has gone, and so does its turn.
    pub async fn work<T: Send + 'static>(self, work: impl Future<Output = T> + Send + 'static) -> laravel::Result<T> {
        let work = laravel::task::spawn(async move {
            let _ticket = self;
            work.await
        });
        Ok(work.await?)
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.uploads.line().leave(self.number);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Duration;

    use laravel::str::Uuid;
    use laravel::testing::prelude::*;

    use super::{Line, MOST_FOR_A_PERSON, MOST_FOR_TOOLS, Place, Ticket, Uploads, Whose};

    fn person(number: u8) -> Whose {
        Whose::Person(Uuid::from_bytes([number; 16]))
    }

    #[test]
    fn everyone_has_places_of_their_own() {
        let uploads = Arc::new(Uploads::default());
        let place = |number| uploads.place(person(number), 1);
        let hers: Vec<_> = (0..MOST_FOR_A_PERSON).map(|_| place(1).unwrap()).collect();
        assert!(place(1).is_none(), "she has as many as one can have");
        let tools = || uploads.place(Whose::Tools(Uuid::from_bytes([1; 16])), 1);
        let theirs: Vec<_> = (0..MOST_FOR_TOOLS).map(|_| tools().unwrap()).collect();
        assert!(tools().is_none(), "her tools have some of their own, and no more");
        // However many others there are, there is always room for one more person.
        let others: Vec<_> = (2..100)
            .flat_map(|other| (0..MOST_FOR_A_PERSON).map(move |_| other))
            .map(|other| place(other).unwrap())
            .collect();
        drop((hers, theirs, others));
        assert!(uploads.on_their_way.lock().unwrap().is_empty());
    }

    #[test]
    fn the_files_of_a_form_have_their_places_until_the_last_is_done() {
        let uploads = Arc::new(Uploads::default());
        let form = uploads.place(person(1), 4).unwrap();
        let file = form.clone();
        drop(form);
        assert!(uploads.place(person(1), MOST_FOR_A_PERSON - 3).is_none());
        assert!(uploads.place(person(1), MOST_FOR_A_PERSON - 4).is_some());
        drop(file);
        assert!(uploads.place(person(1), MOST_FOR_A_PERSON).is_some());
    }

    #[laravel::test(app = crate::testing::create)]
    async fn people_take_turns(_app: Application) {
        let uploads = Arc::new(Uploads::default());
        let [hers, his, theirs] = [1, 2, 3].map(|number| uploads.place(person(number), 1).unwrap());
        let mut first = hers.wait();
        first.turn(|_| unreachable!("nobody is ahead")).await.unwrap();
        // She has three more, and then the others come with one or two.
        let waiting = [&hers, &hers, &hers, &his, &his, &theirs].map(|place| place.wait());
        let ahead = waiting.each_ref().map(|ticket| *ticket.ahead.borrow());
        assert_eq!(ahead, [3, 5, 6, 1, 4, 2]);
        drop(first);
        let order = Arc::new(std::sync::Mutex::new(Vec::new()));
        let all = waiting.into_iter().enumerate().map(|(who, mut ticket)| {
            let order = Arc::clone(&order);
            async move {
                ticket.turn(|_| {}).await.unwrap();
                order.lock().unwrap().push(who);
            }
        });
        futures_util::future::join_all(all).await;
        assert_eq!(*order.lock().unwrap(), [3, 5, 0, 4, 1, 2]);
        assert!(uploads.line().waiting.is_empty());
    }

    /// The turns that people get. `one_by_one` of them send a file as soon as the one before it is done, and one person has
    /// sent `many` at once.
    fn turns(one_by_one: u8, many: usize) -> Vec<u8> {
        let mut line = Line::default();
        // Numbers are given out one by one.
        let mut all = Vec::new();
        let join = |line: &mut Line, all: &mut Vec<u8>, who| {
            let (number, _) = line.join(person(who));
            assert_eq!(number, all.len() as u64);
            all.push(who);
        };
        for _ in 0..many {
            join(&mut line, &mut all, 0);
        }
        for who in 1..=one_by_one {
            join(&mut line, &mut all, who);
        }
        let mut turns = Vec::new();
        while turns.len() < 40 {
            let Some(number) = line.in_the_works else { break };
            line.leave(number);
            let who = all[usize::try_from(number).unwrap()];
            turns.push(who);
            if who != 0 {
                join(&mut line, &mut all, who);
            }
        }
        turns
    }

    #[tokio::test(start_paused = true)]
    async fn whoever_has_files_that_get_stuck_waits_behind_the_others() {
        let uploads = Arc::new(Uploads::default());
        let [hers, his, theirs] = [1, 2, 3].map(|number| uploads.place(person(number), 1).unwrap());
        let first = hers.wait();
        let waiting = [&hers, &hers, &his, &his, &theirs].map(Place::wait);
        let ahead = |waiting: &[Ticket]| waiting.iter().map(|ticket| *ticket.ahead.borrow()).collect::<Vec<_>>();
        assert_eq!(ahead(&waiting), [3, 5, 1, 4, 2]);
        hers.got_stuck();
        assert_eq!(uploads.pause(person(1)), None, "once can happen to anybody");
        drop(first);
        assert_eq!(ahead(&waiting), [3, 4, 0, 2, 1], "all others go first now");

        tokio::time::advance(Duration::from_mins(20)).await;
        hers.got_stuck();
        assert_eq!(uploads.pause(person(1)), Some(Duration::from_mins(40)));
        assert_eq!(uploads.pause(person(2)), None);
        tokio::time::advance(Duration::from_mins(41)).await;
        assert_eq!(uploads.pause(person(1)), None);
        assert!(uploads.line().is_behind(person(1)));
        tokio::time::advance(Duration::from_mins(20)).await;
        drop(waiting);
        assert!(uploads.line().stuck.is_empty());
    }

    /// Who sends one file after the other has none in line now and then. That isn't a reason to go first each time.
    #[test]
    fn coming_back_gives_nobody_more_turns() {
        let turns = turns(3, 10);
        let hers: Vec<_> = (0..)
            .zip(&turns)
            .filter(|(_, who)| **who == 0)
            .map(|(turn, _)| turn)
            .collect();
        assert_eq!(hers.len(), 10, "{turns:?}");
        assert!(hers.windows(2).all(|two| two[1] - two[0] <= 4), "{turns:?}");
    }

    /// New people come all the time, each with one photo. Whoever has several still gets on.
    #[test]
    fn new_people_do_not_keep_anybody_waiting_for_ever() {
        let mut line = Line::default();
        let (first, _) = line.join(person(0));
        let (second, _) = line.join(person(0));
        let mut before = 0;
        for new in 1..100 {
            line.join(person(new));
            let working = line.in_the_works.unwrap();
            if working == second {
                break;
            }
            before += usize::from(working != first);
            // Two more come during each turn.
            line.join(person(new + 100));
            line.leave(working);
        }
        assert!(before <= 3, "{before}");
        assert!(line.in_the_works == Some(second));
    }

    #[test]
    fn a_long_line_takes_no_time() {
        let mut line = Line::default();
        let since = std::time::Instant::now();
        let mut all: Vec<_> = (0..50)
            .flat_map(|_| 1..=50)
            .take(1_000)
            .map(|who| line.join(person(who)))
            .collect();
        while let Some(number) = line.in_the_works {
            line.leave(number);
        }
        assert!(all.iter_mut().all(|(_, ahead)| *ahead.borrow_and_update() == 0));
        assert!(line.waiting.is_empty());
        // Without a debugger's checks it's a tenth of a second.
        assert!(
            since.elapsed() < std::time::Duration::from_secs(20),
            "{:?}",
            since.elapsed()
        );
    }

    #[laravel::test(app = crate::testing::create)]
    async fn only_one_picture_is_in_the_works(_app: Application) {
        let uploads = Arc::new(Uploads::default());
        let place = uploads.place(person(1), 1).unwrap();
        let working = Arc::new(AtomicUsize::new(0));
        let order = Arc::new(AtomicUsize::new(0));
        // Someone stands in front until all have heard where they are, however fast the work is.
        let front = place.wait();
        let all = (0..20).map(|number| {
            let (mut ticket, working, order) = (place.wait(), Arc::clone(&working), Arc::clone(&order));
            async move {
                let mut heard = Vec::new();
                ticket.turn(|ahead| heard.push(ahead)).await.unwrap();
                assert!(heard.is_sorted_by(|one, next| one > next), "{heard:?}");
                assert_eq!(heard.first(), Some(&(number + 1)));
                let work = ticket.work(async move {
                    assert_eq!(working.fetch_add(1, Ordering::SeqCst), 0, "two at once");
                    assert_eq!(order.fetch_add(1, Ordering::SeqCst), number, "nobody passes anybody");
                    std::thread::yield_now();
                    working.fetch_sub(1, Ordering::SeqCst);
                });
                work.await.unwrap();
            }
        });
        tokio::join!(futures_util::future::join_all(all), async { drop(front) });

        // Whoever asked goes away while it's in the works. The next one still waits for it.
        let (go_on, wait) = tokio::sync::oneshot::channel::<()>();
        let mut go_on = Some(go_on);
        let (started, begun) = tokio::sync::oneshot::channel();
        let finished = Arc::new(AtomicUsize::new(0));
        let (first, before) = (Arc::clone(&finished), Arc::clone(&finished));
        let (ticket, mut next, gives_up) = (place.wait(), place.wait(), place.wait());
        let asked = laravel::task::spawn(ticket.work(async move {
            started.send(()).unwrap();
            wait.await.unwrap();
            first.store(1, Ordering::SeqCst);
        }));
        begun.await.unwrap();
        asked.abort();
        assert!(asked.await.unwrap_err().is_cancelled());
        let mut last = place.wait();
        let mut heard = Vec::new();
        drop(gives_up);
        let next = async {
            next.turn(|_| go_on.take().unwrap().send(()).unwrap()).await.unwrap();
            next.work(async move { before.load(Ordering::SeqCst) }).await.unwrap()
        };
        let is_last = async {
            last.turn(|ahead| heard.push(ahead)).await.unwrap();
        };
        // The last one asks first, so that it hears where it is before the next one goes on.
        let ((), before) = tokio::join!(is_last, next);
        assert_eq!(before, 1);
        assert_eq!(heard.first(), Some(&2), "whoever gave up isn't in the line");

        // One that breaks gives its turn back.
        drop(last);
        assert!(place.wait().work(async { panic!("broken") }).await.is_err());
        let mut last = place.wait();
        last.turn(|_| unreachable!("nobody is ahead")).await.unwrap();
    }
}
