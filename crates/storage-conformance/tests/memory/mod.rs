//! A storage in memory that is just enough for writing, comparing and marking entries.

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use componentor_core::files::FileKey;
use componentor_core::ports::{Applied, ChangeQuery, Outline, PlaceLeft, Seq, Storage, StoredChange, Unused};
use componentor_core::record::Scalar;
use componentor_core::{
    ChangeSet, Comparison, Error, Filter, Id, Kind, LanguageTag, Operation, Page, Query, Record, Result, Revision,
    RevisionInfo, Row, Saved, Target, Timestamp,
};

#[derive(Default)]
pub struct Memory(RefCell<State>, Cell<usize>, RefCell<Option<State>>, Cell<usize>);

/// All that is stored at some moment.
pub struct Moment(State);

impl Memory {
    /// The next `times` that something is written, somebody else is a moment earlier.
    pub fn be_late(&self, times: usize) {
        self.1.set(times);
    }

    /// How many questions it has had.
    pub fn asked(&self) -> usize {
        self.3.get()
    }

    fn ask(&self) {
        self.3.set(self.3.get() + 1);
    }

    pub fn now(&self) -> Moment {
        Moment(self.0.borrow().clone())
    }

    /// Go back to `was`, and until something is written. Then what is here now was a moment earlier.
    pub fn come_between(&self, was: Moment) {
        *self.2.borrow_mut() = Some(self.0.replace(was.0));
    }

    /// All is as it was then.
    pub fn go_back(&self, was: Moment) {
        *self.0.borrow_mut() = was.0;
    }

    /// What was to come between is there, also when nothing was written.
    pub fn all_is_said(&self) {
        if let Some(next) = self.2.take() {
            *self.0.borrow_mut() = next;
        }
    }

    fn of(&self, kind: Kind, id: Id) -> Vec<Rc<Revision>> {
        let all = &self.0.borrow().revisions;
        let mut found: Vec<_> = all
            .iter()
            .filter(|one| (one.kind, one.entity_id) == (kind, id))
            .cloned()
            .collect();
        found.sort_by_key(|one| one.number);
        found
    }
}

#[derive(Default, Clone)]
struct State {
    rows: BTreeMap<(&'static str, Id), Rc<Record>>,
    revisions: Vec<Rc<Revision>>,
    changes: Vec<StoredChange>,
    superseded: BTreeSet<Seq>,
}

fn column(record: &Record, name: &str) -> Scalar {
    match name {
        "id" => Scalar::Id(record.id),
        "version" => Scalar::Int(i64::try_from(record.version).unwrap()),
        "created_at" => Scalar::Timestamp(record.created_at),
        "updated_at" => Scalar::Timestamp(record.updated_at),
        _ => record.get(name).cloned().unwrap_or(Scalar::Null),
    }
}

fn value(record: &Record, target: &Target) -> Scalar {
    match target {
        Target::Column(name) => column(record, name),
        Target::Field(name) => match record.fields().and_then(|fields| fields.get(name)) {
            None | Some(serde_json::Value::Null) => Scalar::Null,
            Some(serde_json::Value::String(text)) => Scalar::Text(text.clone()),
            Some(serde_json::Value::Bool(yes)) => Scalar::Bool(*yes),
            Some(other) => other.as_i64().map_or(Scalar::Json(other.clone()), Scalar::Int),
        },
    }
}

fn order(one: &Scalar, other: &Scalar) -> Option<Ordering> {
    match (one, other) {
        (Scalar::Bool(one), Scalar::Bool(other)) => Some(one.cmp(other)),
        (Scalar::Int(one), Scalar::Int(other)) => Some(one.cmp(other)),
        (Scalar::Text(one), Scalar::Text(other)) => Some(one.cmp(other)),
        (Scalar::Id(one), Scalar::Id(other)) => Some(one.cmp(other)),
        (Scalar::Timestamp(one), Scalar::Timestamp(other)) => Some(one.cmp(other)),
        (one, other) => (one == other).then_some(Ordering::Equal),
    }
}

impl State {
    fn meets(&self, record: &Record, filter: &Filter) -> bool {
        match filter {
            Filter::Compare {
                target,
                comparison,
                value: with,
            } => {
                let is = value(record, target);
                if is == Scalar::Null {
                    return false;
                }
                let found = order(&is, with);
                match comparison {
                    Comparison::Eq => found == Some(Ordering::Equal),
                    Comparison::Ne => found != Some(Ordering::Equal),
                    Comparison::Lt => found == Some(Ordering::Less),
                    Comparison::Le => matches!(found, Some(Ordering::Less | Ordering::Equal)),
                    Comparison::Gt => found == Some(Ordering::Greater),
                    Comparison::Ge => matches!(found, Some(Ordering::Greater | Ordering::Equal)),
                }
            }
            Filter::In { target, values } => values.contains(&value(record, target)),
            Filter::IsNull(target) => value(record, target) == Scalar::Null,
            Filter::IsNotNull(target) => value(record, target) != Scalar::Null,
            Filter::Any(filters) => filters.iter().any(|filter| self.meets(record, filter)),
            Filter::HasDraft(filter) => self
                .rows
                .get(&(Kind::Draft.as_str(), record.id))
                .is_some_and(|draft| filter.as_ref().is_none_or(|filter| self.meets(draft, filter))),
            Filter::HasTerm(_) | Filter::MayContain { .. } => unimplemented!("{filter:?}"),
        }
    }

    fn find(&self, query: &Query) -> Vec<Record> {
        assert!(query.after.is_none(), "no pages here");
        let kind = query.kind.as_str();
        let mut found: Vec<Record> = self
            .rows
            .iter()
            .filter(|((of, _), record)| *of == kind && query.filters.iter().all(|filter| self.meets(record, filter)))
            .map(|(_, record)| Record::clone(record))
            .collect();
        let keys = query.full_order();
        found.sort_by(|one, other| {
            keys.iter().fold(Ordering::Equal, |so_far, key| {
                so_far.then_with(|| {
                    let found = order(&column(one, &key.column), &column(other, &key.column)).unwrap();
                    if key.descending { found.reverse() } else { found }
                })
            })
        });
        found
    }

    fn apply(&mut self, changes: &ChangeSet) -> Result<Applied> {
        for write in &changes.writes {
            let key = (write.record.kind.as_str(), write.record.id);
            if self.rows.get(&key).map(|row| row.version) != write.expected_version {
                return Err(Error::Conflict {
                    kind: key.0,
                    id: key.1.to_string(),
                });
            }
            if write.operation == Operation::Delete {
                self.rows.remove(&key);
            } else {
                self.rows.insert(key, Rc::new(write.record.clone()));
            }
        }
        self.revisions.extend(changes.revisions.iter().cloned().map(Rc::new));
        self.revisions.retain(|one| {
            let gone =
                |(kind, id, number): &(Kind, Id, u64)| (*kind, *id, *number) == (one.kind, one.entity_id, one.number);
            !changes.superseded.iter().any(gone)
        });
        let mut sittings = BTreeMap::new();
        for change in &self.changes {
            let row = (change.event.kind, change.event.entity_id, change.event.revision);
            if changes.superseded.contains(&row) {
                self.superseded.insert(change.seq);
                sittings.insert((row.0.as_str(), row.1), change.sitting);
            }
        }
        let mut seqs = Vec::new();
        for event in &changes.events {
            let seq = Seq(i64::try_from(self.changes.len()).unwrap() + 1);
            self.changes.push(StoredChange {
                seq,
                sitting: *sittings
                    .get(&(event.kind.as_str(), event.entity_id))
                    .unwrap_or(&event.operation_id),
                event: event.clone(),
            });
            seqs.push(seq);
        }
        for guard in &changes.guards {
            let mut found: Vec<_> = self
                .find(&guard.query)
                .iter()
                .map(|row| (row.id, row.version))
                .collect();
            found.sort_unstable();
            let holds = found.len() == guard.rows.len()
                && found
                    .iter()
                    .zip(&guard.rows)
                    .all(|((id, version), (expected, at))| id == expected && at.is_none_or(|at| at == *version));
            if !holds {
                return Err(guard.refused.clone());
            }
        }
        Ok(Applied { seqs })
    }
}

impl Storage for Memory {
    async fn load(&self, kind: Kind, id: Id) -> Result<Option<Record>> {
        self.ask();
        Ok(self
            .0
            .borrow()
            .rows
            .get(&(kind.as_str(), id))
            .map(|row| Record::clone(row)))
    }

    async fn query(&self, query: &Query) -> Result<Page> {
        self.ask();
        let mut records = self.0.borrow().find(query);
        assert!(records.len() <= query.limit as usize, "no pages here");
        records.truncate(query.limit as usize);
        Ok(Page { records, next: None })
    }

    async fn rows(&self, query: &Query, columns: &[&str]) -> Result<Vec<Row>> {
        self.ask();
        let mut records = self.0.borrow().find(query);
        records.truncate(query.limit as usize);
        let row = |record: &Record| Row {
            id: record.id,
            values: columns
                .iter()
                .map(|name| ((*name).to_owned(), column(record, name)))
                .collect(),
        };
        Ok(records.iter().map(row).collect())
    }

    async fn apply(&self, changes: &ChangeSet) -> Result<Applied> {
        if self.1.get() > 0 {
            self.1.set(self.1.get() - 1);
            return Err(Error::Conflict {
                kind: "change log",
                id: "head".into(),
            });
        }
        if let Some(next) = self.2.take() {
            *self.0.borrow_mut() = next;
        }
        let mut next = self.0.borrow().clone();
        let applied = next.apply(changes)?;
        *self.0.borrow_mut() = next;
        Ok(applied)
    }

    async fn newest_of_each(&self, _: &Query, _: u32, _: Option<Id>) -> Result<Vec<Outline>> {
        unimplemented!()
    }

    async fn last_save(&self, _: Id) -> Result<Option<Saved>> {
        unimplemented!()
    }

    async fn places_left(&self, _: &str, _: &LanguageTag, _: &[String]) -> Result<Vec<PlaceLeft>> {
        unimplemented!()
    }

    async fn published_parts(&self, _: u32) -> Result<Vec<Id>> {
        unimplemented!()
    }

    async fn changes_after(&self, _: Seq, _: u32) -> Result<Vec<StoredChange>> {
        unimplemented!()
    }

    async fn revisions(&self, kind: Kind, id: Id) -> Result<Vec<Revision>> {
        Ok(self.of(kind, id).iter().map(|one| Revision::clone(one)).collect())
    }

    async fn history(&self, kind: Kind, id: Id) -> Result<Vec<RevisionInfo>> {
        let info = |one: &Rc<Revision>| RevisionInfo {
            kind: one.kind,
            number: one.number,
            operation: one.operation,
            actor: one.actor.clone(),
            action: one.action.clone(),
            operation_id: one.operation_id,
            hlc: one.hlc,
            created_at: one.created_at,
        };
        Ok(self.of(kind, id).iter().map(info).collect())
    }

    async fn revision(&self, kind: Kind, id: Id, number: u64) -> Result<Option<Revision>> {
        Ok(self
            .of(kind, id)
            .iter()
            .find(|one| one.number == number)
            .map(|one| Revision::clone(one)))
    }

    async fn revisions_numbered(&self, kind: Kind, id: Id, numbers: &[u64]) -> Result<Vec<Revision>> {
        let found = self.of(kind, id);
        let found = found.iter().filter(|one| numbers.contains(&one.number));
        Ok(found.map(|one| Revision::clone(one)).collect())
    }

    async fn changes(&self, query: &ChangeQuery) -> Result<Vec<StoredChange>> {
        let state = self.0.borrow();
        let mut found: Vec<_> = state
            .changes
            .iter()
            .filter(|one| query.operation_id.is_none_or(|id| one.event.operation_id == id))
            .filter(|one| query.actor.as_ref().is_none_or(|actor| one.event.actor == *actor))
            .filter(|one| !query.standing || !state.superseded.contains(&one.seq))
            .filter(|one| query.after.is_none_or(|after| one.seq > after))
            .filter(|one| query.before.is_none_or(|before| one.seq < before))
            .cloned()
            .collect();
        if query.newest_first {
            found.reverse();
        }
        found.truncate(query.limit as usize);
        Ok(found)
    }

    async fn set_aside(&self, _: &FileKey, _: Timestamp) -> Result<()> {
        unimplemented!()
    }

    async fn unused_files(&self, _: Unused<'_>, _: u32) -> Result<Vec<FileKey>> {
        unimplemented!()
    }

    async fn forget_files(&self, _: &FileKey) -> Result<()> {
        unimplemented!()
    }

    async fn count(&self, query: &Query) -> Result<u64> {
        Ok(self.0.borrow().find(query).len() as u64)
    }

    async fn space_used(&self) -> Result<u64> {
        Ok(0)
    }
}

/// Run something that never waits for anything but its turn.
pub fn run<T>(doing: impl Future<Output = T>) -> T {
    let mut doing = std::pin::pin!(doing);
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    loop {
        if let std::task::Poll::Ready(done) = doing.as_mut().poll(&mut context) {
            return done;
        }
    }
}
