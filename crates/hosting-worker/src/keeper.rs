//! Compares what is wished with what is there, and does what is missing.
//!
//! These hold whatever the list says, because the list comes from a program that strangers can reach:
//!
//! - There are never more sites than [`Limits::most_sites`]. Backups of deleted ones count, because they take disk space.
//! - At most [`Limits::deletes_in_an_hour`] sites are deleted in an hour. The rest wait. The cards of the backups say when
//!   that was, so a restart of this program changes nothing.
//! - A site is deleted only after a backup of it, and a backup is erased only [`KEPT_FOR`] after that, by this
//!   program's own clock.
//! - **A site that isn't on the list is left as it is.** An empty list, such as from a new and empty database, stops
//!   and deletes nothing.
//!
//! **New versions** come to the sites by themselves ([`Keeper::may_upgrade`]): first to ours, then to two others at a time. When
//! one doesn't work with it, that one goes back, and no other gets it until somebody has looked or there's a newer one.
//!
//! **Every night** each site is copied for another place. One that couldn't be copied is tried again an hour later, and is
//! otherwise as before.
//!
//! Each site is worked on by itself, so that one that is slow or broken holds none of the others up. There's a fixed
//! number at a time ([`Work::at_once`]), and stopping has a lane of its own: it's what staff do when something is wrong.

use std::collections::HashMap;
use std::future::pending;
use std::rc::Rc;
use std::time::Duration;

use componentor_hosting_wire::{Report, Seen, State, Uuid, Wish, Wished, Wishes, is_name};
use futures_util::StreamExt as _;
use futures_util::future::{AbortHandle, Abortable, Aborted, FutureExt as _, LocalBoxFuture};
use futures_util::stream::FuturesUnordered;

use crate::{Driver, Found, Is, Result, Site, log};

/// How long the backup of a deleted site is kept.
pub const KEPT_FOR: Duration = Duration::from_hours(30 * 24);

const HOUR: i64 = 3600;

/// How long until a copy that failed is tried again.
const COPY_AGAIN_AFTER: i64 = HOUR;

/// How long, in seconds, until something that failed is tried again.
const AGAIN_AFTER: i64 = 60;

#[derive(Debug, Clone)]
pub struct Limits {
    /// Together with the backups of deleted ones.
    pub most_sites: usize,
    pub deletes_in_an_hour: usize,
    /// The names of the sites that get a new version before all others.
    pub first: Vec<String>,
    /// From which hour of the day, in UTC, the sites are copied for another place. Never without one.
    pub copies_at: Option<u32>,
}

/// One thing to do with a site. What a wish needs is often two of them, one after the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Work {
    Stop,
    Run,
    BringBack,
    Keep,
    Erase,
    /// Let a copy that somebody put there take the place of the site.
    Replace,
    Upgrade,
    /// Make a copy for another place.
    Copy,
}

impl Work {
    /// In this order they begin.
    const LANES: [&[Self]; 4] = [
        &[Self::Stop],
        &[Self::Run],
        &[Self::BringBack, Self::Keep, Self::Erase, Self::Replace],
        // Nobody waits for these.
        &[Self::Upgrade, Self::Copy],
    ];

    /// Those that share a number of places.
    fn lane(self) -> usize {
        Self::LANES
            .iter()
            .position(|lane| lane.contains(&self))
            .expect("each has a lane")
    }

    /// How many places its lane has. The last two read and write whole sites, which the others would feel.
    const fn at_once(self) -> usize {
        match self {
            Self::Stop | Self::Run => 4,
            Self::BringBack | Self::Keep | Self::Erase | Self::Replace | Self::Upgrade | Self::Copy => 2,
        }
    }
}

/// What is right for a site now.
enum Step {
    /// There's nothing to do.
    Is(State),
    Do(Work),
    /// Nothing can be done, and somebody should read why.
    Wrong(String),
}

#[derive(Debug)]
struct Busy {
    name: String,
    round: i64,
    work: Work,
    /// Ends it, wherever it is.
    end: AbortHandle,
}

/// A site that was worked on, and whether anything of it is left if that was asked.
type Done = (Uuid, Result<Option<bool>>);

#[derive(Debug)]
pub struct Keeper<D> {
    driver: Rc<D>,
    limits: Limits,
    /// How each site on the list is, as far as it's known. Those that are worked on aren't here.
    seen: HashMap<Uuid, Seen>,
    /// Which wish failed, and when.
    failed: HashMap<Uuid, (i64, i64)>,
    /// Which copy failed, and when. The site itself is as it was.
    not_copied: HashMap<Uuid, i64>,
    /// The newest image didn't work somewhere.
    is_held: bool,
    busy: HashMap<Uuid, Busy>,
    /// Those that wait for a place, with a number that says who came first.
    queue: HashMap<Uuid, u64>,
    next_number: u64,
    works: FuturesUnordered<LocalBoxFuture<'static, std::result::Result<Done, Aborted>>>,
}

impl<D: Driver> Keeper<D> {
    #[must_use]
    pub fn new(driver: D, limits: Limits) -> Self {
        Self {
            driver: Rc::new(driver),
            limits,
            seen: HashMap::new(),
            failed: HashMap::new(),
            not_copied: HashMap::new(),
            is_held: false,
            busy: HashMap::new(),
            queue: HashMap::new(),
            next_number: 0,
            works: FuturesUnordered::new(),
        }
    }

    /// What the control plane is told.
    #[must_use]
    pub fn report(&self, knows: Option<String>) -> Report {
        let mut sites: Vec<Seen> = self.seen.values().cloned().collect();
        sites.sort_by_key(|site| site.id);
        Report { sites, knows }
    }

    /// Look at every site, and begin what there's a place for. [`Keeper::one_done`] goes on with it.
    pub async fn look(&mut self, wishes: &Wishes, now: i64) -> Result<()> {
        // Nothing that was begun goes on while this looks, so what it finds stays true.
        let found: HashMap<Uuid, Found> = (self.driver.found().await?.into_iter())
            .map(|found| (found.site.id, found))
            .collect();
        self.is_held = self.driver.is_held()?;
        self.not_copied
            .retain(|id, at| found.contains_key(id) && (0..COPY_AGAIN_AFTER).contains(&(now - *at)));
        self.failed.retain(|id, (round, _)| {
            let wished = wishes.sites.iter().find(|wished| wished.id == *id);
            // A new wish, such as to delete it, is tried at once.
            wished.map_or_else(|| found.contains_key(id), |wished| wished.round == *round)
        });

        let mut seen = HashMap::new();
        let mut to_do = Vec::new();
        for wished in &wishes.sites {
            if self.busy.get(&wished.id).is_some_and(|busy| busy.work == Work::Copy) {
                match self.step(wished, &found, now) {
                    // It's a site as any other meanwhile, and nobody waits until its copy is done.
                    Step::Do(work) if work != Work::Upgrade => self.end(wished.id),
                    _ => {
                        seen.extend(self.seen.remove(&wished.id).map(|before| (wished.id, before)));
                        continue;
                    }
                }
            }
            if self.busy.contains_key(&wished.id) {
                continue;
            }
            let site = Site {
                id: wished.id,
                name: wished.name.clone(),
            };
            let is = found.get(&site.id).map(|found| &found.is);
            let state = match self.step(wished, &found, now) {
                Step::Is(state) => state,
                Step::Wrong(why) => {
                    self.fails(&site, wished.round, now, &why);
                    State::Failed
                }
                Step::Do(work) => {
                    let waits = self.waits(site.id, now);
                    if !waits {
                        to_do.push((work, wished.round, site));
                    }
                    match (work, waits) {
                        // It's a backup until it's gone, and nobody has to know how that goes.
                        (Work::Erase, _) => State::Kept,
                        (_, true) => State::Failed,
                        (_, false) => continue,
                    }
                }
            };
            let port = match is {
                Some(Is::Running(port)) => *port,
                _ => None,
            };
            let about = found.get(&wished.id).map(|found| found.about.told());
            seen.insert(
                wished.id,
                Seen {
                    about,
                    ..saw(wished, state, port)
                },
            );
        }
        if let Some(hour) = self.limits.copies_at {
            for one in found.values() {
                let id = one.site.id;
                let is_free = !self.busy.contains_key(&id) && to_do.iter().all(|(.., site)| site.id != id);
                let is_waiting = self.not_copied.contains_key(&id) || self.waits(id, now);
                if is_free && !is_waiting && is_to_copy(one, hour, now) {
                    to_do.push((Work::Copy, 0, one.site.clone()));
                }
            }
        }
        // Backups of sites that nobody knows any more.
        for one in found.values() {
            let is_wished = wishes.sites.iter().any(|wished| wished.id == one.site.id);
            let is_free = !is_wished && !self.busy.contains_key(&one.site.id) && !self.waits(one.site.id, now);
            if is_free && matches!(one.is, Is::Kept(since) if is_over(since, now)) {
                to_do.retain(|(.., site)| site.id != one.site.id);
                to_do.push((Work::Erase, 0, one.site.clone()));
            }
        }
        self.seen = seen;

        self.queue
            .retain(|id, _| to_do.iter().any(|(_, _, site)| site.id == *id));
        for (_, _, site) in &to_do {
            // Whoever failed left the queue, and comes last again.
            self.queue.entry(site.id).or_insert_with(|| {
                self.next_number += 1;
                self.next_number
            });
        }
        to_do.sort_by_key(|(work, _, site)| (work.lane(), self.queue[&site.id]));
        for (work, round, site) in to_do {
            self.begin(work, round, site, wishes, &found, now);
        }
        Ok(())
    }

    /// What is right for a site that nobody works on.
    fn step(&self, wished: &Wished, all: &HashMap<Uuid, Found>, now: i64) -> Step {
        let found = all.get(&wished.id);
        // Both end up in templates and addresses.
        if !is_name(&wished.name) {
            return Step::Wrong("its name can't be used".into());
        }
        // Also when what was known about it is lost.
        if found.is_some_and(|found| found.about.is_to_restore) {
            return Step::Do(Work::Replace);
        }
        let is = found.map(|found| &found.is);
        if let Some(Is::Unclear { runs, why }) = is {
            return match (wished.wish, runs) {
                (Wish::Runs, true) => Step::Is(State::Runs),
                (Wish::Stopped, true) => Step::Do(Work::Stop),
                (Wish::Stopped, false) => Step::Is(State::Stopped),
                (Wish::Runs, false) | (Wish::Gone, _) => Step::Wrong(why.clone()),
            };
        }
        let is_others = all.values().any(|other| {
            other.site.id != wished.id && other.site.name == wished.name && !matches!(other.is, Is::Kept(_))
        });
        let is_others = is_others || (self.busy.iter()).any(|(id, busy)| *id != wished.id && busy.name == wished.name);
        if is_others || found.is_some_and(|found| found.site.name != wished.name) {
            return Step::Wrong("its name is another site's".into());
        }
        // It's halfway between two versions, and only this knows which one it has.
        if found.is_some_and(|found| found.about.is_changing) {
            return Step::Do(Work::Upgrade);
        }
        match (wished.wish, is) {
            (_, Some(Is::Unclear { .. })) => unreachable!("it was seen to above"),
            (Wish::Runs, Some(Is::Running(_) | Is::Stopped)) if self.may_upgrade(wished, all) => {
                Step::Do(Work::Upgrade)
            }
            (Wish::Runs, Some(Is::Running(_))) => Step::Is(State::Runs),
            (Wish::Runs, Some(Is::Stopped)) => Step::Do(Work::Run),
            (Wish::Runs, Some(Is::Kept(_))) => Step::Do(Work::BringBack),
            (Wish::Runs, None) if self.there(all) >= self.limits.most_sites => Step::Is(State::Full),
            (Wish::Runs, None) => Step::Do(Work::Run),
            // Also before it's deleted, because that can have to wait.
            (Wish::Stopped | Wish::Gone, Some(Is::Running(_))) => Step::Do(Work::Stop),
            (Wish::Stopped, Some(Is::Stopped)) => Step::Is(State::Stopped),
            (Wish::Gone, Some(Is::Kept(since))) if is_over(*since, now) => Step::Do(Work::Erase),
            (Wish::Stopped | Wish::Gone, Some(Is::Kept(_))) => Step::Is(State::Kept),
            (Wish::Stopped | Wish::Gone, None) => Step::Is(State::Nothing),
            (Wish::Gone, Some(Is::Stopped)) => {
                if self.deleted_lately(all, now) < self.limits.deletes_in_an_hour {
                    return Step::Do(Work::Keep);
                }
                if self.seen.get(&wished.id).map(|seen| seen.round) != Some(wished.round) {
                    log(format_args!(
                        "{} ({}): waits, because {} sites were deleted in the last hour. Is that right?",
                        wished.name, wished.id, self.limits.deletes_in_an_hour
                    ));
                }
                Step::Is(State::Stopped)
            }
        }
    }

    /// Whether it's this site's turn to get the newest version.
    fn may_upgrade(&self, wished: &Wished, all: &HashMap<Uuid, Found>) -> bool {
        let is_older = |id: &Uuid| all.get(id).is_some_and(|found| found.about.is_older);
        if self.is_held || !is_older(&wished.id) {
            return false;
        }
        let is_first = |name: &String| self.limits.first.contains(name);
        // One of ours that is stopped has nothing to tell.
        let mut ours = all.values().filter(|found| is_first(&found.site.name));
        is_first(&wished.name)
            || ours.all(|found| {
                let (is, about) = (&found.is, &found.about);
                !(matches!(is, Is::Running(_)) && about.is_older)
                    && !about.is_changing
                    && !self.is_upgrading(found.site.id)
            })
    }

    fn is_upgrading(&self, id: Uuid) -> bool {
        self.busy.get(&id).is_some_and(|busy| busy.work == Work::Upgrade)
    }

    /// Leave it where it is. Everything can be done again after that.
    fn end(&mut self, id: Uuid) {
        if let Some(busy) = self.busy.remove(&id) {
            busy.end.abort();
        }
    }

    /// How many sites and backups there are, with those that are being made.
    fn there(&self, found: &HashMap<Uuid, Found>) -> usize {
        found.len() + self.busy.keys().filter(|id| !found.contains_key(id)).count()
    }

    /// How many were deleted in the last hour or are being deleted now.
    fn deleted_lately(&self, found: &HashMap<Uuid, Found>, now: i64) -> usize {
        let lately = |one: &&Found| matches!(one.is, Is::Kept(since) if now - since < HOUR);
        found.values().filter(lately).count() + self.busy.values().filter(|busy| busy.work == Work::Keep).count()
    }

    /// Begin it, if there's a place, and if it's still right after the others that began in this round.
    fn begin(&mut self, work: Work, round: i64, site: Site, wishes: &Wishes, found: &HashMap<Uuid, Found>, now: i64) {
        let lane = self.busy.values().filter(|busy| busy.work.lane() == work.lane());
        if lane.count() >= work.at_once() {
            return;
        }
        let wished = wishes.sites.iter().find(|wished| wished.id == site.id);
        if let Some(wished) = wished.filter(|_| work != Work::Copy) {
            match self.step(wished, found, now) {
                Step::Do(_) => {}
                Step::Is(state) => {
                    self.seen.insert(site.id, saw(wished, state, None));
                    return;
                }
                Step::Wrong(why) => {
                    self.fails(&site, round, now, &why);
                    self.seen.insert(site.id, saw(wished, State::Failed, None));
                    return;
                }
            }
        }
        let (end, ends) = AbortHandle::new_pair();
        let busy = Busy {
            name: site.name.clone(),
            round,
            work,
            end,
        };
        self.busy.insert(site.id, busy);
        self.queue.remove(&site.id);
        let driver = Rc::clone(&self.driver);
        let work = async move {
            let done = match work {
                Work::Stop => driver.stop(&site).await.map(|()| None),
                Work::Run => driver.run(&site).await.map(|()| None),
                Work::BringBack => driver.bring_back(&site).await.map(|()| None),
                Work::Keep => driver.keep(&site, now).await.map(Some),
                Work::Erase => driver.erase(&site).await.map(|()| None),
                Work::Replace => driver.replace(&site, now).await.map(|()| None),
                Work::Upgrade => driver.upgrade(&site).await.map(Some),
                Work::Copy => driver.copy(&site, now).await.map(|()| None),
            };
            (site.id, done)
        };
        self.works.push(Abortable::new(work, ends).boxed_local());
    }

    /// Go on with what was begun, until one of them is done. Then it's time to look again. It never ends when nothing was
    /// begun.
    pub async fn one_done(&mut self, now: impl Fn() -> i64) {
        let (id, done) = match self.works.next().await {
            None => return pending().await,
            // Something else is done with that site already.
            Some(Err(Aborted)) => return,
            Some(Ok(done)) => done,
        };
        let Some(Busy { name, round, work, .. }) = self.busy.remove(&id) else {
            return;
        };
        let what = match (work, done) {
            (Work::Copy, Err(trouble)) => {
                log(format_args!(
                    "{name} ({id}): COULDN'T BE COPIED FOR ANOTHER PLACE. {trouble}"
                ));
                self.not_copied.insert(id, now());
                return;
            }
            (_, Err(trouble)) => return self.fails(&Site { id, name }, round, now(), &trouble.0),
            (Work::Stop, _) => "stopped",
            (Work::Run, _) => "runs",
            (Work::BringBack, _) => "its backup is a site again",
            (Work::Keep, Ok(Some(false))) => "deleted, without a backup, because it never answered",
            (Work::Keep, _) => "deleted, with a backup",
            (Work::Erase, _) => "its backup is erased",
            (Work::Replace, _) => "a copy of it took its place",
            (Work::Upgrade, Ok(Some(false))) => {
                "HAS THE VERSION FROM BEFORE. What went wrong is above. It gets the new one when HOSTING_IMAGE is another, or \
                 somebody ran `componentor-hosting go-on`"
            }
            (Work::Upgrade, _) => "has the newest version",
            (Work::Copy, _) => "copied for another place",
        };
        self.failed.remove(&id);
        log(format_args!("{name} ({id}): {what}"));
    }

    fn fails(&mut self, site: &Site, round: i64, now: i64, why: &str) {
        if !self.waits(site.id, now) {
            log(format_args!("{} ({}): {why}", site.name, site.id));
            self.failed.insert(site.id, (round, now));
        }
    }

    /// Whether it failed a moment ago.
    fn waits(&self, site: Uuid, now: i64) -> bool {
        self.failed
            .get(&site)
            .is_some_and(|(_, at)| (0..AGAIN_AFTER).contains(&(now - at)))
    }
}

const fn saw(wished: &Wished, state: State, port: Option<u16>) -> Seen {
    Seen {
        id: wished.id,
        state,
        round: wished.round,
        port,
        about: None,
    }
}

/// Whether it was last copied before this night began. A deleted one is copied once, and never changes after that.
fn is_to_copy(one: &Found, hour: u32, now: i64) -> bool {
    let Some(copied_at) = one.about.copied_at else {
        return false;
    };
    let is_whole = !one.about.is_changing && !one.about.is_to_restore;
    let is_due = match one.is {
        Is::Running(_) | Is::Stopped => {
            let start = i64::from(hour) * HOUR;
            let began = now - (now - start).rem_euclid(24 * HOUR);
            copied_at.is_none_or(|at| at < began)
        }
        Is::Kept(_) => copied_at.is_none(),
        Is::Unclear { .. } => false,
    };
    is_whole && is_due
}

fn is_over(since: i64, now: i64) -> bool {
    u64::try_from(now - since).is_ok_and(|age| age >= KEPT_FOR.as_secs())
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;

    use super::*;
    use crate::{About, Trouble};

    /// A pretend server. It writes down what it's asked to do.
    #[derive(Debug, Default)]
    struct Pretend {
        sites: RefCell<BTreeMap<Uuid, Found>>,
        did: RefCell<Vec<String>>,
        breaks: RefCell<Option<&'static str>>,
        /// Its folder isn't the right one.
        is_lost: bool,
        /// This takes for ever.
        hangs: RefCell<Option<&'static str>>,
        /// The newest version works nowhere.
        is_bad: Cell<bool>,
        is_held: Cell<bool>,
    }

    impl Pretend {
        async fn does(&self, what: &'static str, site: &Site, is: Option<Is>) -> Result<()> {
            self.did.borrow_mut().push(format!("{what} {}", site.name));
            if *self.hangs.borrow() == Some(what) {
                return pending().await;
            }
            if *self.breaks.borrow() == Some(what) {
                return Err(Trouble("broken".into()));
            }
            let mut sites = self.sites.borrow_mut();
            match is {
                Some(is) => {
                    let about = sites.get(&site.id).map(|found| found.about.clone()).unwrap_or_default();
                    let site = site.clone();
                    sites.insert(site.id, Found { site, is, about })
                }
                None => sites.remove(&site.id),
            };
            Ok(())
        }
    }

    impl Pretend {
        fn about(&self, id: Uuid, change: impl FnOnce(&mut About)) {
            change(&mut self.sites.borrow_mut().get_mut(&id).unwrap().about);
        }
    }

    impl Driver for Pretend {
        async fn found(&self) -> Result<Vec<Found>> {
            if self.is_lost {
                return Err(Trouble("not the folder".into()));
            }
            Ok(self.sites.borrow().values().cloned().collect())
        }
        async fn run(&self, site: &Site) -> Result<()> {
            self.does("run", site, Some(Is::Running(Some(1)))).await
        }
        async fn stop(&self, site: &Site) -> Result<()> {
            self.does("stop", site, Some(Is::Stopped)).await
        }
        async fn keep(&self, site: &Site, now: i64) -> Result<bool> {
            self.does("keep", site, Some(Is::Kept(now))).await.map(|()| true)
        }
        async fn bring_back(&self, site: &Site) -> Result<()> {
            self.does("bring back", site, Some(Is::Stopped)).await
        }
        async fn erase(&self, site: &Site) -> Result<()> {
            self.does("erase", site, None).await
        }
        fn is_held(&self) -> Result<bool> {
            Ok(self.is_held.get())
        }
        async fn upgrade(&self, site: &Site) -> Result<bool> {
            self.does("upgrade", site, Some(Is::Running(Some(1)))).await?;
            self.is_held.set(self.is_bad.get());
            self.about(site.id, |about| {
                about.is_older = self.is_bad.get();
                about.is_changing = false;
            });
            Ok(!self.is_bad.get())
        }
        async fn copy(&self, site: &Site, now: i64) -> Result<()> {
            let is = self.sites.borrow()[&site.id].is.clone();
            self.does("copy", site, Some(is)).await?;
            self.about(site.id, |about| about.copied_at = Some(Some(now)));
            Ok(())
        }
        async fn replace(&self, site: &Site, now: i64) -> Result<()> {
            self.does("replace", site, Some(Is::Kept(now))).await?;
            self.about(site.id, |about| about.is_to_restore = false);
            Ok(())
        }
    }

    const NOW: i64 = 1_800_000_000;
    const DAY: i64 = 24 * HOUR;

    fn keeper(most_sites: usize) -> Keeper<Pretend> {
        Keeper::new(
            Pretend::default(),
            Limits {
                most_sites,
                deletes_in_an_hour: 2,
                first: vec!["ours".into()],
                copies_at: None,
            },
        )
    }

    fn wish(number: u128, name: &str, wish: Wish, round: i64) -> Wished {
        Wished {
            id: Uuid::from_u128(number),
            name: name.into(),
            wish,
            round,
        }
    }

    /// Let it work, and say what it did and how the sites are.
    async fn after(keeper: &mut Keeper<Pretend>, sites: Vec<Wished>, now: i64) -> (Vec<String>, Vec<(State, i64)>) {
        keeper.driver.did.borrow_mut().clear();
        let wishes = Wishes { sites };
        keeper.look(&wishes, now).await.unwrap();
        while !keeper.works.is_empty() {
            keeper.one_done(|| now).await;
            keeper.look(&wishes, now).await.unwrap();
        }
        let states = keeper
            .report(None)
            .sites
            .iter()
            .map(|seen| (seen.state, seen.round))
            .collect();
        (keeper.driver.did.borrow().clone(), states)
    }

    #[tokio::test]
    async fn a_site_goes_through_its_whole_life_and_nothing_is_done_twice() {
        let mut keeper = keeper(5);
        for (wished, does, state) in [
            (Wish::Runs, vec!["run a"], State::Runs),
            (Wish::Stopped, vec!["stop a"], State::Stopped),
            (Wish::Runs, vec!["run a"], State::Runs),
            (Wish::Gone, vec!["stop a", "keep a"], State::Kept),
            (Wish::Runs, vec!["bring back a", "run a"], State::Runs),
            (Wish::Gone, vec!["stop a", "keep a"], State::Kept),
        ] {
            let sites = || vec![wish(1, "a", wished, 7)];
            assert_eq!(
                after(&mut keeper, sites(), NOW).await,
                (does.into_iter().map(str::to_owned).collect(), vec![(state, 7)])
            );
            assert_eq!(after(&mut keeper, sites(), NOW).await, (vec![], vec![(state, 7)]));
        }
    }

    #[tokio::test]
    async fn a_backup_is_erased_after_30_days_and_never_before() {
        let mut keeper = keeper(5);
        after(
            &mut keeper,
            vec![wish(1, "a", Wish::Runs, 1), wish(2, "b", Wish::Runs, 1)],
            NOW,
        )
        .await;
        after(
            &mut keeper,
            vec![wish(1, "a", Wish::Gone, 2), wish(2, "b", Wish::Gone, 2)],
            NOW,
        )
        .await;
        // Forgotten or not, it stays as long.
        let left = || vec![wish(1, "a", Wish::Gone, 2)];
        for now in [NOW - DAY, NOW + 1, NOW + 30 * DAY - 1] {
            assert_eq!(after(&mut keeper, left(), now).await, (vec![], vec![(State::Kept, 2)]));
        }
        let (mut did, states) = after(&mut keeper, left(), NOW + 30 * DAY).await;
        did.sort();
        assert_eq!(
            (did, states),
            (vec!["erase a".into(), "erase b".into()], vec![(State::Nothing, 2)])
        );
        assert_eq!(
            after(&mut keeper, left(), NOW + 30 * DAY).await,
            (vec![], vec![(State::Nothing, 2)])
        );
    }

    #[tokio::test]
    async fn one_that_should_come_back_is_not_erased_even_when_it_is_late() {
        let mut keeper = keeper(5);
        after(&mut keeper, vec![wish(1, "a", Wish::Runs, 1)], NOW).await;
        after(&mut keeper, vec![wish(1, "a", Wish::Gone, 2)], NOW).await;
        let (did, _) = after(&mut keeper, vec![wish(1, "a", Wish::Runs, 3)], NOW + 40 * DAY).await;
        assert_eq!(did, ["bring back a", "run a"]);
    }

    #[tokio::test]
    async fn an_empty_list_changes_nothing() {
        let mut keeper = keeper(5);
        after(
            &mut keeper,
            vec![wish(1, "a", Wish::Runs, 1), wish(2, "b", Wish::Stopped, 1)],
            NOW,
        )
        .await;
        assert_eq!(after(&mut keeper, vec![], NOW + 90 * DAY).await, (vec![], vec![]));
        assert_eq!(keeper.driver.found().await.unwrap()[0].is, Is::Running(Some(1)));
    }

    #[tokio::test]
    async fn there_are_never_more_sites_than_the_program_allows() {
        let mut keeper = keeper(2);
        let three = |first| {
            vec![
                wish(1, "a", first, 1),
                wish(2, "b", Wish::Runs, 1),
                wish(3, "c", Wish::Runs, 1),
            ]
        };
        let (did, states) = after(&mut keeper, three(Wish::Runs), NOW).await;
        assert_eq!(did, ["run a", "run b"]);
        assert_eq!(states, [(State::Runs, 1), (State::Runs, 1), (State::Full, 1)]);
        // A backup takes its place until it's erased, and so there's always room for it to come back.
        let (did, states) = after(&mut keeper, three(Wish::Gone), NOW).await;
        assert_eq!(did, ["stop a", "keep a"]);
        assert_eq!(states[2], (State::Full, 1));
        let (did, _) = after(&mut keeper, three(Wish::Runs), NOW).await;
        assert_eq!(did, ["bring back a", "run a"]);
        after(&mut keeper, three(Wish::Gone), NOW).await;
        let (did, _) = after(&mut keeper, three(Wish::Gone), NOW + 30 * DAY).await;
        assert_eq!(did, ["erase a", "run c"]);
    }

    /// Whoever took over the control plane can't delete everything at once.
    #[tokio::test]
    async fn only_so_many_are_deleted_in_an_hour_and_the_rest_are_stopped() {
        let mut keeper = keeper(5);
        let all = |wished| {
            (1..=5)
                .map(|n| wish(n, &format!("s{n}"), wished, 1))
                .collect::<Vec<_>>()
        };
        after(&mut keeper, all(Wish::Runs), NOW).await;
        let kept = |states: &[(State, i64)]| states.iter().filter(|(state, _)| *state == State::Kept).count();
        for (now, expected) in [(NOW, 2), (NOW + HOUR - 1, 2), (NOW + HOUR, 4), (NOW + 2 * HOUR, 5)] {
            // Also when it was started again.
            keeper = Keeper::new(Rc::into_inner(keeper.driver).unwrap(), keeper.limits);
            let (_, states) = after(&mut keeper, all(Wish::Gone), now).await;
            assert_eq!(kept(&states), expected);
            assert!(
                states
                    .iter()
                    .all(|(state, _)| matches!(state, State::Kept | State::Stopped))
            );
        }
    }

    #[tokio::test]
    async fn one_that_fails_is_tried_again_and_holds_nobody_up() {
        let mut keeper = keeper(5);
        keeper.driver.breaks.replace(Some("keep"));
        after(&mut keeper, vec![wish(1, "a", Wish::Runs, 1)], NOW).await;
        let both = || vec![wish(1, "a", Wish::Gone, 2), wish(2, "b", Wish::Runs, 1)];
        let (did, states) = after(&mut keeper, both(), NOW).await;
        assert_eq!(did, ["stop a", "run b", "keep a"]);
        assert_eq!(states, [(State::Failed, 2), (State::Runs, 1)]);
        keeper.driver.breaks.replace(None);
        assert_eq!(
            after(&mut keeper, both(), NOW + 59).await,
            (vec![], vec![(State::Failed, 2), (State::Runs, 1)])
        );
        assert_eq!(after(&mut keeper, both(), NOW + 60).await.1[0], (State::Kept, 2));
        // Another wish doesn't wait.
        keeper.driver.breaks.replace(Some("stop"));
        after(&mut keeper, vec![wish(2, "b", Wish::Stopped, 2)], NOW).await;
        keeper.driver.breaks.replace(None);
        assert_eq!(
            after(&mut keeper, vec![wish(2, "b", Wish::Gone, 3)], NOW).await.1,
            [(State::Kept, 3)]
        );
    }

    #[tokio::test]
    async fn a_name_that_is_wrong_or_belongs_to_another_site_is_refused() {
        let mut keeper = keeper(5);
        after(&mut keeper, vec![wish(1, "a", Wish::Runs, 1)], NOW).await;
        for bad in [
            wish(2, "a", Wish::Runs, 1),
            wish(2, "../a", Wish::Runs, 1),
            wish(2, "", Wish::Runs, 1),
            // Another name for the same site, also to delete it.
            wish(1, "b", Wish::Gone, 2),
        ] {
            let (did, states) = after(&mut keeper, vec![bad], NOW).await;
            assert_eq!((did.len(), states[0].0), (0, State::Failed));
        }
    }

    /// The rest is told how it is, now and in every round after it.
    #[tokio::test]
    async fn one_erase_that_fails_holds_nobody_up() {
        let mut keeper = keeper(5);
        after(&mut keeper, vec![wish(1, "a", Wish::Runs, 1)], NOW).await;
        after(&mut keeper, vec![wish(1, "a", Wish::Gone, 2)], NOW).await;
        keeper.driver.breaks.replace(Some("erase"));
        let sites = || vec![wish(1, "a", Wish::Gone, 2), wish(2, "b", Wish::Runs, 1)];
        let (did, states) = after(&mut keeper, sites(), NOW + 31 * DAY).await;
        assert_eq!(did, ["run b", "erase a"]);
        assert_eq!(states, [(State::Kept, 2), (State::Runs, 1)]);
        assert_eq!(after(&mut keeper, sites(), NOW + 31 * DAY).await, (vec![], states));
        // Forgotten or not, it's tried again.
        assert_eq!(after(&mut keeper, vec![], NOW + 32 * DAY).await.0, ["erase a"]);
    }

    /// One look, and what began in it.
    async fn begins(keeper: &mut Keeper<Pretend>, sites: Vec<Wished>) -> Vec<String> {
        keeper.driver.did.borrow_mut().clear();
        keeper.look(&Wishes { sites }, NOW).await.unwrap();
        // Everything that can go on does, and what hangs stays.
        while keeper.one_done(|| NOW).now_or_never().is_some() {}
        keeper.driver.did.borrow().clone()
    }

    #[tokio::test]
    async fn one_that_is_slow_holds_nobody_up_and_stops_begin_first() {
        let mut keeper = keeper(20);
        let runs = |numbers: std::ops::RangeInclusive<u128>| {
            numbers
                .map(|n| wish(n, &format!("s{n}"), Wish::Runs, 1))
                .collect::<Vec<_>>()
        };
        after(&mut keeper, runs(1..=2), NOW).await;
        keeper.driver.hangs.replace(Some("run"));
        // Four at a time.
        assert_eq!(
            begins(&mut keeper, runs(1..=9)).await,
            ["run s3", "run s4", "run s5", "run s6"]
        );
        assert_eq!(begins(&mut keeper, runs(1..=9)).await, Vec::<String>::new());
        let states: Vec<_> = keeper
            .report(None)
            .sites
            .iter()
            .map(|seen| (seen.id.as_u128(), seen.state))
            .collect();
        assert_eq!(states, [(1, State::Runs), (2, State::Runs)]);
        // All of them take their time, and two that run can still be stopped, and be backed up.
        let mut sites = runs(1..=9);
        sites[0] = wish(1, "s1", Wish::Stopped, 2);
        sites[1] = wish(2, "s2", Wish::Gone, 2);
        assert_eq!(begins(&mut keeper, sites.clone()).await, ["stop s1", "stop s2"]);
        assert_eq!(begins(&mut keeper, sites.clone()).await, ["keep s2"]);
    }

    #[tokio::test]
    async fn those_that_begin_together_are_counted_together() {
        let mut keeper = keeper(20);
        let all = |wished, round| {
            (1..=3)
                .map(|n| wish(n, &format!("s{n}"), wished, round))
                .collect::<Vec<_>>()
        };
        after(&mut keeper, all(Wish::Runs, 1), NOW).await;
        after(&mut keeper, all(Wish::Stopped, 2), NOW).await;
        keeper.limits.deletes_in_an_hour = 1;
        keeper.driver.hangs.replace(Some("keep"));
        assert_eq!(begins(&mut keeper, all(Wish::Gone, 3)).await, ["keep s1"]);
        keeper.driver.hangs.replace(Some("run"));
        // Two new ones that want the same name.
        let same = vec![wish(8, "same", Wish::Runs, 1), wish(9, "same", Wish::Runs, 1)];
        assert_eq!(begins(&mut keeper, same).await, ["run same"]);
        assert_eq!(keeper.report(None).sites[0].state, State::Failed);
    }

    /// Its folder is lost, or its card can't be read.
    #[tokio::test]
    async fn one_that_is_there_without_its_card_is_left_as_it_is() {
        for runs in [true, false] {
            let mut keeper = keeper(1);
            let one = wish(1, "a", Wish::Runs, 1);
            let is = Is::Unclear {
                runs,
                why: "lost".into(),
            };
            let site = Site {
                id: one.id,
                name: String::new(),
            };
            let about = About::default();
            keeper
                .driver
                .sites
                .borrow_mut()
                .insert(one.id, Found { site, is, about });
            let state = |wished| {
                if runs && wished == Wish::Runs {
                    State::Runs
                } else {
                    State::Failed
                }
            };
            for wished in [Wish::Runs, Wish::Gone] {
                let sites = vec![wish(1, "a", wished, 2), wish(2, "b", Wish::Runs, 1)];
                // It counts, too.
                let states = vec![(state(wished), 2), (State::Full, 1)];
                assert_eq!(after(&mut keeper, sites, NOW).await, (vec![], states));
            }
            let (did, _) = after(&mut keeper, vec![wish(1, "a", Wish::Stopped, 3)], NOW).await;
            assert_eq!(did.len(), usize::from(runs));
        }
    }

    /// The folder and its backups are away for a while. A deleted site must not be told as gone for good, and one that
    /// should come back must not begin empty with a new key.
    #[tokio::test]
    async fn without_the_right_folder_nothing_is_done_and_nothing_is_told() {
        for wished in [Wish::Gone, Wish::Runs, Wish::Stopped] {
            let lost = Pretend {
                is_lost: true,
                ..Pretend::default()
            };
            let mut keeper = Keeper::new(lost, keeper(5).limits);
            let sites = vec![wish(1, "a", wished, 3)];
            keeper.look(&Wishes { sites }, NOW).await.unwrap_err();
            assert_eq!(keeper.report(None).sites, []);
            assert!(keeper.works.is_empty() && keeper.driver.did.borrow().is_empty());
        }
    }

    #[tokio::test]
    async fn whoever_has_waited_longest_begins_first() {
        let mut keeper = keeper(20);
        let runs = |numbers: &[u128]| {
            let one = |n: &u128| wish(*n, &format!("s{n}"), Wish::Runs, 1);
            numbers.iter().map(one).collect::<Vec<_>>()
        };
        keeper.driver.breaks.replace(Some("run"));
        let all = [1, 2, 3, 4, 5, 6];
        assert_eq!(
            begins(&mut keeper, runs(&all)).await,
            ["run s1", "run s2", "run s3", "run s4"]
        );
        // After a minute the first four are tried again, but not before those that never had a place.
        keeper.driver.did.borrow_mut().clear();
        let sites = runs(&all);
        keeper.look(&Wishes { sites }, NOW + 1).await.unwrap();
        keeper.driver.hangs.replace(Some("run"));
        while keeper.one_done(|| NOW + 1).now_or_never().is_some() {}
        let sites = runs(&all);
        keeper.look(&Wishes { sites }, NOW + 60).await.unwrap();
        while keeper.one_done(|| NOW + 60).now_or_never().is_some() {}
        assert_eq!(*keeper.driver.did.borrow(), ["run s5", "run s6", "run s1", "run s2"]);
    }

    /// Five sites, one of them ours, that a newer version has come out for.
    async fn older() -> (Keeper<Pretend>, Vec<Wished>) {
        let mut keeper = keeper(9);
        let names = ["a", "b", "ours", "c", "d"];
        let sites: Vec<_> = (1..).zip(names).map(|(n, name)| wish(n, name, Wish::Runs, 1)).collect();
        after(&mut keeper, sites.clone(), NOW).await;
        for site in &sites {
            keeper.driver.about(site.id, |about| about.is_older = true);
        }
        (keeper, sites)
    }

    #[tokio::test]
    async fn a_new_version_comes_to_ours_first_and_then_to_two_at_a_time() {
        let (mut keeper, mut sites) = older().await;
        // One that is stopped gets it when it's started again.
        sites[3].wish = Wish::Stopped;
        assert_eq!(begins(&mut keeper, sites.clone()).await, ["stop c", "upgrade ours"]);
        keeper.driver.hangs.replace(Some("upgrade"));
        assert_eq!(begins(&mut keeper, sites.clone()).await, ["upgrade a", "upgrade b"]);
        assert_eq!(begins(&mut keeper, sites.clone()).await, Vec::<String>::new());
    }

    #[tokio::test]
    async fn one_that_does_not_work_with_the_new_version_holds_it_from_the_others() {
        let (mut keeper, mut sites) = older().await;
        keeper.driver.is_bad.set(true);
        let (did, states) = after(&mut keeper, sites.clone(), NOW).await;
        assert_eq!(did, ["upgrade ours"]);
        assert!(states.iter().all(|(state, _)| *state == State::Runs));
        // They can be stopped and started as before, with what they had.
        sites[0].wish = Wish::Stopped;
        assert_eq!(after(&mut keeper, sites.clone(), NOW + DAY).await.0, ["stop a"]);
        sites[0].wish = Wish::Runs;
        assert_eq!(after(&mut keeper, sites.clone(), NOW + DAY).await.0, ["run a"]);
        // What was begun is always brought to its end, also for one that should be deleted.
        keeper.driver.about(sites[1].id, |about| about.is_changing = true);
        sites[1].wish = Wish::Gone;
        assert_eq!(
            after(&mut keeper, sites.clone(), NOW + DAY).await.0,
            ["upgrade b", "stop b", "keep b"]
        );
        // The next version, or somebody who has looked.
        keeper.driver.is_bad.set(false);
        keeper.driver.is_held.set(false);
        let (did, _) = after(&mut keeper, sites, NOW + DAY).await;
        assert_eq!(did, ["upgrade ours", "upgrade a", "upgrade c", "upgrade d"]);
    }

    #[tokio::test]
    async fn every_site_is_copied_once_a_night_and_a_deleted_one_once() {
        let mut keeper = keeper(5);
        keeper.limits.copies_at = Some(2);
        let night = NOW - NOW.rem_euclid(DAY) + 2 * HOUR;
        let mut sites = vec![wish(1, "a", Wish::Runs, 1), wish(2, "b", Wish::Runs, 1)];
        after(&mut keeper, sites.clone(), night).await;
        // One that never answered has nothing to copy.
        assert_eq!(after(&mut keeper, sites.clone(), night).await.0, Vec::<String>::new());
        for site in &sites {
            keeper.driver.about(site.id, |about| about.copied_at = Some(None));
        }
        for (now, copies) in [
            (night + HOUR, 2),
            (night + DAY - 1, 0),
            (night + DAY, 2),
            (night + DAY + 1, 0),
            (night + 3 * DAY + 5 * HOUR, 2),
        ] {
            let (did, states) = after(&mut keeper, sites.clone(), now).await;
            assert_eq!(did.len(), copies, "{did:?}");
            assert_eq!(states, [(State::Runs, 1), (State::Runs, 1)]);
        }
        sites[0] = wish(1, "a", Wish::Gone, 2);
        after(&mut keeper, vec![sites[0].clone()], night + 3 * DAY + 6 * HOUR).await;
        // The driver forgets it when it deletes a site.
        keeper.driver.about(sites[0].id, |about| about.copied_at = Some(None));
        for expected in [vec!["copy a"], vec![]] {
            let (did, _) = after(&mut keeper, vec![sites[0].clone()], night + 3 * DAY + 7 * HOUR).await;
            assert_eq!(did, expected);
        }
        let (did, _) = after(&mut keeper, vec![sites[0].clone()], night + 9 * DAY).await;
        assert_eq!(did, ["copy b"], "also when it isn't on the list");
    }

    #[tokio::test]
    async fn a_copy_that_fails_or_takes_long_changes_nothing_for_the_site() {
        let mut keeper = keeper(5);
        keeper.limits.copies_at = Some(2);
        let sites = vec![wish(1, "a", Wish::Runs, 1)];
        after(&mut keeper, sites.clone(), NOW).await;
        keeper.driver.about(sites[0].id, |about| about.copied_at = Some(None));
        keeper.driver.breaks.replace(Some("copy"));
        let runs = vec![(State::Runs, 1)];
        assert_eq!(
            after(&mut keeper, sites.clone(), NOW).await,
            (vec!["copy a".into()], runs.clone())
        );
        assert_eq!(
            after(&mut keeper, sites.clone(), NOW + HOUR - 1).await,
            (vec![], runs.clone())
        );
        keeper.driver.breaks.replace(None);
        keeper.driver.hangs.replace(Some("copy"));
        keeper.driver.did.borrow_mut().clear();
        let look = async |keeper: &mut Keeper<Pretend>, sites: &[Wished]| {
            let sites = sites.to_vec();
            keeper.look(&Wishes { sites }, NOW + HOUR).await.unwrap();
            while keeper.one_done(|| NOW + HOUR).now_or_never().is_some() {}
        };
        look(&mut keeper, &sites).await;
        look(&mut keeper, &sites).await;
        assert_eq!(*keeper.driver.did.borrow(), ["copy a"]);
        assert_eq!(keeper.report(None).sites[0].state, State::Runs);
        // Whoever stops it doesn't wait for that.
        look(&mut keeper, &[wish(1, "a", Wish::Stopped, 2)]).await;
        assert_eq!(*keeper.driver.did.borrow(), ["copy a", "stop a"]);
    }

    /// Also one whose card is lost.
    #[tokio::test]
    async fn a_copy_that_was_put_there_takes_the_place_of_the_site() {
        for is in [
            Is::Running(None),
            Is::Unclear {
                runs: true,
                why: "lost".into(),
            },
        ] {
            let mut keeper = keeper(5);
            let one = wish(1, "a", Wish::Runs, 1);
            after(&mut keeper, vec![one.clone()], NOW).await;
            keeper.driver.sites.borrow_mut().get_mut(&one.id).unwrap().is = is;
            keeper.driver.about(one.id, |about| about.is_to_restore = true);
            let (did, states) = after(&mut keeper, vec![one], NOW).await;
            assert_eq!(
                (did.join(", "), states),
                ("replace a, bring back a, run a".into(), vec![(State::Runs, 1)])
            );
        }
    }
}
