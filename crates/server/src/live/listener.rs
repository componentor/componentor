//! One stream: what it has heard, whose it is, and what they may know.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use componentor_accounts::session::Ongoing;
use componentor_core::access::{Caller, Through};
use componentor_core::operations::{Content, Designs, FrontPages, Icons, Library, Menus, Types};
use componentor_core::ports::{Seq, Storage as _, StoredChange};
use componentor_core::{Error, Id};
use componentor_store_laravel::{LaravelStore, written};
use laravel::container::Inject;
use laravel::session::Session;
use serde_json::Value as Json;
use tokio::sync::broadcast::{self, error::RecvError};
use tokio::sync::watch;
use tokio::time::{Instant, sleep_until};

use super::watch::{AT_ONCE, Batch, LOOK_EVERY, Place, Watch, head};
use crate::api::ServerHost;
use crate::changes;
use crate::people::{self, Person};

/// How often a quiet stream asks whether its person is still signed in. Before each event it asks too, so nobody
/// hears anything after they have left.
const CHECK_EVERY: Duration = Duration::from_secs(10);

/// Why a stream ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// Nobody is signed in with this session any more.
    SignedOut,
    /// What the person may do has changed. It can come back at once.
    Rights,
}

/// What a listener has to say next.
#[derive(Debug, Clone, PartialEq)]
pub enum Next {
    /// It has said everything up to this position, and waits for more.
    Here(Seq),
    /// Something changed. The position, and the news as JSON.
    News(Seq, Json),
    /// Too much happened to go through one by one. Whoever listens reads what they show again.
    Again(Seq),
    /// The last thing it says.
    End(Why),
}

/// Someone who has a page of the dashboard open.
pub struct Listener {
    host: Inject<ServerHost>,
    watch: Arc<Watch>,
    session: Ongoing,
    person: Person,
    news: broadcast::Receiver<Batch>,
    written: watch::Receiver<()>,
    /// Everything up to here is said, or isn't theirs to know.
    last: Seq,
    /// Whether what happened before they came is still to be read.
    behind: bool,
    started: bool,
    checked: Instant,
    ready: VecDeque<Next>,
    _place: Place,
}

impl std::fmt::Debug for Listener {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Listener")
            .field("person", &self.person.id)
            .field("last", &self.last)
            .finish_non_exhaustive()
    }
}

/// Why someone can't listen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotNow {
    /// Nobody is signed in.
    SignedOut,
    /// They have too many streams open.
    TooMany,
}

impl Listener {
    /// Listen for whoever is signed in with `session`, to everything after `after`. Without it, from now on.
    pub async fn open(
        watch: Arc<Watch>,
        host: Inject<ServerHost>,
        session: &Session,
        after: Option<Seq>,
    ) -> laravel::Result<Result<Self, NotNow>> {
        let person = match people::signed_in(session).await? {
            Some(person) => people::find(person).await?,
            None => None,
        };
        let (Some(person), Some(session)) = (person, Ongoing::of(session).await?) else {
            return Ok(Err(NotNow::SignedOut));
        };
        let Some(place) = watch.place(person.id) else {
            return Ok(Err(NotNow::TooMany));
        };
        // First of all, so that whatever is written from here on is heard.
        let written = written();
        let news = watch.listen().await?;
        let head = head().await?;
        let mut ready = VecDeque::new();
        let last = match after {
            Some(after) if after <= head => after,
            // Someone who has seen more than there is, has seen another database, such as before a backup came back.
            Some(_) => {
                ready.push_back(Next::Again(head));
                head
            }
            None => head,
        };
        Ok(Ok(Self {
            host,
            watch,
            session,
            person,
            news,
            written,
            last,
            behind: true,
            started: false,
            checked: Instant::now(),
            ready,
            _place: place,
        }))
    }

    /// What to say next. Waits until there is something.
    pub async fn next(&mut self) -> laravel::Result<Next> {
        loop {
            if let Some(next) = self.ready.pop_front() {
                return Ok(next);
            }
            if self.behind {
                self.catch_up().await?;
                continue;
            }
            if !self.started {
                self.started = true;
                return Ok(Next::Here(self.last));
            }
            let look = Instant::now() + LOOK_EVERY;
            let check = self.checked + CHECK_EVERY;
            tokio::select! {
                batch = self.news.recv() => match batch {
                    Ok(batch) => self.hear(&batch).await?,
                    Err(RecvError::Lagged(_)) => self.behind = true,
                    // The watch has its own sender for as long as this holds on to it.
                    Err(RecvError::Closed) => return Ok(Next::End(Why::Rights)),
                },
                _ = self.written.changed() => self.watch.look(Instant::now()).await?,
                () = sleep_until(look.min(check)) => {
                    if check <= Instant::now() && let Some(why) = self.is_over().await? {
                        return Ok(Next::End(why));
                    }
                    self.watch.look(look - LOOK_EVERY).await?;
                }
            }
        }
    }

    /// Read what happened since the last thing they heard.
    async fn catch_up(&mut self) -> laravel::Result<()> {
        let changes = LaravelStore::new().changes_after(self.last, AT_ONCE).await?;
        self.behind = false;
        if changes.len() < AT_ONCE as usize {
            return self.hear(&changes).await;
        }
        self.last = head().await?;
        let next = match self.is_over().await? {
            Some(why) => Next::End(why),
            None => Next::Again(self.last),
        };
        self.ready.push_back(next);
        Ok(())
    }

    /// Take in what follows in the log.
    async fn hear(&mut self, changes: &[StoredChange]) -> laravel::Result<()> {
        // A batch can begin before what was read when catching up.
        let new = changes.partition_point(|change| change.seq <= self.last);
        let new = &changes[new..];
        let Some(last) = new.last() else { return Ok(()) };
        if let Some(why) = self.is_over().await? {
            self.ready.push_back(Next::End(why));
            return Ok(());
        }
        let caller = Caller {
            user: changes::id(self.person.id),
            through: Through::Dashboard,
        };
        let storage = LaravelStore::new();
        let mut news: Vec<(Seq, Json)> = match Content::new(&storage, &*self.host).news(&caller, new).await {
            Ok(news) => news.iter().map(|one| (one.seq, one.to_json())).collect(),
            // They were taken off the site a moment ago.
            Err(Error::Refused(_) | Error::NotAllowed(_)) => {
                self.ready.push_back(Next::End(Why::SignedOut));
                return Ok(());
            }
            Err(error) => return Err(error.into()),
        };
        let pictures = Library::new(&storage, &*self.host).news(&caller, new).await?;
        news.extend(pictures.iter().map(|one| (one.seq, one.to_json())));
        let menus = Menus::new(&storage, &*self.host).news(&caller, new).await?;
        news.extend(menus.iter().map(|one| (one.seq, one.to_json())));
        let types = Types::new(&storage, &*self.host).news(&caller, new).await?;
        news.extend(types.iter().map(|one| (one.seq, one.to_json())));
        let designs = Designs::new(&storage, &*self.host).news(&caller, new).await?;
        news.extend(designs.iter().map(|one| (one.seq, one.to_json())));
        let fronts = FrontPages::new(&storage, &*self.host).news(&caller, new).await?;
        news.extend(fronts.iter().map(|one| (one.seq, one.to_json())));
        let icons = Icons::new(&storage, &*self.host).news(&caller, new).await?;
        news.extend(icons.iter().map(|one| (one.seq, one.to_json())));
        news.sort_by_key(|(seq, _)| *seq);
        self.last = last.seq;
        for (seq, json) in news {
            self.ready.push_back(Next::News(seq, with_name(json).await?));
        }
        Ok(())
    }

    /// Whether the session has ended, or the person may do something else than when they came.
    async fn is_over(&mut self) -> laravel::Result<Option<Why>> {
        self.checked = Instant::now();
        let person = people::find(self.person.id).await?;
        let Some(person) = person.filter(|person| person.round == self.person.round) else {
            return Ok(Some(Why::SignedOut));
        };
        if self.session.is_over().await? {
            return Ok(Some(Why::SignedOut));
        }
        Ok((!person.access.is_as_before(&self.person.access)).then_some(Why::Rights))
    }
}

/// The news, with the name of the person in it.
async fn with_name(mut json: Json) -> laravel::Result<Json> {
    let user = json["by"]["user"].as_str().and_then(|user| user.parse::<Id>().ok());
    if let Some(user) = user {
        json["by"]["name"] = people::name_of(changes::uuid(user)).await?.into();
    }
    Ok(json)
}
