//! An entry as it was, put together from the revisions of the entry and of its working copy.

use std::collections::BTreeMap;
use std::ops::Range;

use super::Version;
use super::body::{Body, Part};
use super::states::{Live, States};
use crate::access::Access;
use crate::content::{Draft, Post};
use crate::page::{Elements, turn};
use crate::ports::Storage;
use crate::record::Kind;
use crate::{Actor, Error, Id, Operation, Result, RevisionInfo, Timestamp};

/// How many changes can have come after the version that something is made from. An editor that was without a
/// connection while others wrote hears what it writes over, so this is far more than an hour of work.
pub const MOST_BEHIND: usize = 2_000;
/// The same for an AI tool, which reads the entry before it changes it.
pub const MOST_BEHIND_FOR_AI: usize = 200;

fn check_near(since: usize, version: Version, is_ai: bool) -> Result<()> {
    let most = if is_ai { MOST_BEHIND_FOR_AI } else { MOST_BEHIND };
    if since <= most {
        return Ok(());
    }
    Err(Error::ReadAgain(format!(
        "this entry has changed {since} times since version {version}, and at most {most} are looked through. Read \
         it again, and go on from the version you get"
    )))
}

/// The history of one entry.
pub(super) struct Past<'a, S> {
    storage: &'a S,
    elements: &'a Elements,
    id: Id,
    /// The kept revisions of the entry and its working copies, oldest first.
    pub infos: Vec<RevisionInfo>,
    /// The version after each of them.
    versions: Vec<Option<Version>>,
}

/// `draft` over the live entry, which may have changed since the draft was made.
pub(super) async fn rebased<S: Storage>(
    storage: &S,
    elements: &Elements,
    draft: &Draft,
    live: &Post,
    live_version: u64,
) -> Result<Body> {
    let live = Body::of_post(live, elements)?;
    let mut base = None;
    if draft.base_version != live_version
        && let Some(revision) = storage.revision(Kind::Post, draft.id, draft.base_version).await?
    {
        base = Some(Live::read(&revision.snapshot, elements)?.body);
    }
    Body::of_draft(draft, base.as_ref(), &live)
}

impl<'a, S: Storage> Past<'a, S> {
    pub async fn load(storage: &'a S, elements: &'a Elements, id: Id) -> Result<Self> {
        let mut infos = storage.history(Kind::Post, id).await?;
        infos.extend(storage.history(Kind::Draft, id).await?);
        // One changeset writes the entry before its working copy.
        infos.sort_by_key(|info| (info.hlc, info.kind));
        let mut versions = Vec::with_capacity(infos.len());
        let mut version = None;
        for info in &infos {
            match (info.kind, &mut version) {
                (Kind::Post, None) => {
                    version = Some(Version {
                        live: info.number,
                        draft: None,
                    });
                }
                (Kind::Post, Some(version)) => version.live = info.number,
                (_, Some(version)) => version.draft = (info.operation != Operation::Delete).then_some(info.number),
                (_, None) => {}
            }
            versions.push(version);
        }
        Ok(Self {
            storage,
            elements,
            id,
            infos,
            versions,
        })
    }

    /// The version after the first `count` revisions. `None` before the entry was made.
    pub fn version_after(&self, count: usize) -> Option<Version> {
        count.checked_sub(1).and_then(|last| self.versions[last])
    }

    /// The same as [`position`](Self::position), for something that reads every version since.
    pub fn position_near(&self, version: Version, access: &Access) -> Result<usize> {
        let position = self.position(version)?;
        let since = self.infos.len() - position;
        check_near(since, version, access.is_ai())?;
        Ok(position)
    }

    /// How many revisions there were at `version`. When its working copy was superseded since, the nearest one
    /// before it that is kept.
    ///
    /// An entry without a working copy has the same version before one is made and after it's gone, and says the
    /// same both times. The last of them counts.
    pub fn position(&self, version: Version) -> Result<usize> {
        if let Some(last) = self.versions.iter().rposition(|other| *other == Some(version)) {
            return Ok(last + 1);
        }
        let missing = || Error::Invalid(format!("this entry has no version {version}. Read it again"));
        let is = |kind: Kind, number: u64| move |info: &RevisionInfo| info.kind == kind && info.number == number;
        let live = self
            .infos
            .iter()
            .position(is(Kind::Post, version.live))
            .ok_or_else(missing)?;
        let Some(draft) = version.draft else {
            return Ok(live + 1);
        };
        let drafts = || {
            self.infos
                .iter()
                .enumerate()
                .filter(|(_, info)| info.kind == Kind::Draft)
        };
        if !drafts().any(|(_, info)| info.number >= draft) {
            return Err(missing());
        }
        let kept = drafts()
            .filter(|(_, info)| info.number <= draft)
            .map(|(index, _)| index)
            .next_back();
        Ok(kept.map_or(live, |index| index.max(live)) + 1)
    }

    /// Reads the entry as it was at `versions`, which come from [`version_after`](Self::version_after), in the order
    /// in which they are asked for.
    pub fn states(&self, versions: impl IntoIterator<Item = Version>) -> States<'a, S> {
        States::new(self.storage, self.elements, self.id, versions)
    }

    /// The same for what is after and before each of `runs`.
    pub fn states_around(&self, runs: &[Range<usize>]) -> States<'a, S> {
        let around = runs.iter().flat_map(|run| [run.end, run.start]);
        self.states(around.filter_map(|count| self.version_after(count)))
    }

    /// The revisions that are `wanted`, newest first, in runs of those that follow each other and go `together`.
    pub fn runs(
        &self,
        wanted: impl Fn(&RevisionInfo) -> bool,
        together: impl Fn(&RevisionInfo, &RevisionInfo) -> bool,
    ) -> Vec<Range<usize>> {
        let mut runs: Vec<Range<usize>> = Vec::new();
        for (index, info) in self.infos.iter().enumerate().rev().filter(|(_, info)| wanted(info)) {
            match runs.last_mut() {
                Some(run) if run.start == index + 1 && together(info, &self.infos[run.start]) => run.start = index,
                _ => runs.push(index..index + 1),
            }
        }
        runs
    }

    /// The changes that these revisions are of, with the version after each. One change can have two revisions, and is
    /// only whole after the second.
    pub fn whole_changes(&self, revisions: Range<usize>) -> Vec<(&RevisionInfo, Version)> {
        let infos = &self.infos[..revisions.end];
        let is_whole = |index: usize| {
            let next = infos.get(index + 1);
            next.is_none_or(|next| next.operation_id != infos[index].operation_id)
        };
        let whole = revisions.filter(|index| is_whole(*index));
        whole
            .filter_map(|index| Some((&infos[index], self.versions[index]?)))
            .collect()
    }

    /// Every part that changed after the first `start` revisions, with who changed it last and when.
    pub async fn who_changed(&self, start: usize) -> Result<BTreeMap<Part, (Actor, Timestamp)>> {
        let mut last = BTreeMap::new();
        let Some(version) = self.version_after(start) else {
            return Ok(last);
        };
        let changes = self.whole_changes(start..self.infos.len());
        let after = changes.iter().map(|(_, version)| *version);
        let mut states = self.states([version].into_iter().chain(after));
        let mut state = states.at(version).await?;
        for (info, version) in changes {
            // A history can be long, and others don't wait for all of it.
            turn().await;
            let next = states.at(version).await?;
            let live = (state.post != next.post).then_some(Part::Live);
            for part in state.body.changes(&next.body).into_iter().chain(live) {
                last.insert(part, (info.actor.clone(), info.created_at));
            }
            state = next;
        }
        Ok(last)
    }
}

#[cfg(test)]
mod tests {
    use super::{MOST_BEHIND, MOST_BEHIND_FOR_AI, Version, check_near};
    use crate::Error;

    #[test]
    fn a_version_can_be_only_so_far_behind() {
        let version = Version { live: 3, draft: None };
        for (most, is_ai) in [(MOST_BEHIND, false), (MOST_BEHIND_FOR_AI, true)] {
            assert_eq!(check_near(most, version, is_ai), Ok(()));
            let Err(Error::ReadAgain(says)) = check_near(most + 1, version, is_ai) else {
                panic!("{most} is the most");
            };
            assert!(
                says.contains(&format!("changed {} times since version 3", most + 1)),
                "{says}"
            );
        }
    }
}
