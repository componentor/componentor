//! Publishing, the trash and deleting for good. Nothing here happens by itself: publishing is always a
//! step of its own (record 0005, decision 9).

use std::sync::Arc;

use super::body::{Body, Clash};
use super::edit::not_in_trash;
use super::entry::{EntryView, Loaded, State, Version, Writing};
use super::past::Past;
use super::{Content, Host, slug_from, until_written};
use crate::access::{Access, Action, Caller};
use crate::changeset::conflict;
use crate::content::{MayEdit, Post, PostStatus, post, template};
use crate::ports::Storage;
use crate::record::Kind;
use crate::{Error, Id, Result};

impl<S: Storage, H: Host> Content<'_, S, H> {
    /// Put the working copy live. `seen` is the version the caller looked at: nobody publishes changes they
    /// haven't seen.
    ///
    /// An entry without a slug gets one from its title.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, [`Error::Overtaken`] when it has changed since,
    /// [`Error::Fields`] when a required value is missing, [`Error::NeedsTitle`] when nothing gives it an address, and
    /// [`Error::AboveUnpublished`] when what it's under has none.
    pub async fn publish(&self, caller: &Caller, id: Id, seen: Version) -> Result<EntryView> {
        until_written!(self.try_publish(caller, id, seen))
    }

    async fn try_publish(&self, caller: &Caller, id: Id, seen: Version) -> Result<EntryView> {
        let (access, before) = self.load_for(caller, id, Action::Publish).await?;
        not_in_trash(&before)?;
        self.check_seen(&access, &before, seen).await?;
        let mut post = Post::clone(&before.state.post);
        let body = before.state.body.clone();
        self.without_what_is_gone(&post.post_type, body)
            .await?
            .write_into(&mut post);
        post.status = PostStatus::Publish;
        // Of two templates for the same, the one that was put on the site last counts, also when it had been there before.
        let is_put_back = post.post_type == template::TYPE && !before.state.post.status.is_live();
        if post.published_at.is_none() || is_put_back {
            post.published_at = Some(self.host.now());
        }
        if let Some(parent) = post.parent_id
            && post::load(self.storage, parent)
                .await?
                .is_some_and(|(above, _)| above.slug.is_empty())
        {
            return Err(Error::AboveUnpublished);
        }
        let makes_slug = post.slug.is_empty();
        if makes_slug {
            post.slug = slug_from(&post.title);
            if post.slug.is_empty() {
                return Err(Error::NeedsTitle);
            }
            post = post::with_a_free_slug(self.storage, &post).await?;
        }
        let body = Body::of_post(&post, &self.elements)?;
        let after = State {
            post: post.into(),
            body,
        };
        match self.change(&access, &before, after, Action::Publish).await {
            // Someone else took the slug that was free a moment ago. The next one will do.
            Err(Error::Duplicate { .. }) if makes_slug => Err(conflict(Kind::Post, id)),
            result => result,
        }
    }

    /// Take an entry off the site. It becomes a draft, and nothing in it is lost.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, and [`Error::Invalid`] when it isn't published.
    pub async fn unpublish(&self, caller: &Caller, id: Id) -> Result<EntryView> {
        until_written!(async {
            let (access, before) = self.load_for(caller, id, Action::Unpublish).await?;
            let mut after = before.state.clone();
            if !after.post.status.is_live() {
                return Err(Error::Invalid("this isn't published".into()));
            }
            Arc::make_mut(&mut after.post).status = PostStatus::Draft;
            self.change(&access, &before, after, Action::Unpublish).await
        })
    }

    /// Throw the working copy away, for everyone. What is live stays, and the history keeps what was in it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, and [`Error::Overtaken`] when it has changed since
    /// `seen`.
    pub async fn discard(&self, caller: &Caller, id: Id, seen: Version) -> Result<EntryView> {
        until_written!(async {
            let (access, before) = self.load_for(caller, id, Action::Discard).await?;
            not_in_trash(&before)?;
            self.check_seen(&access, &before, seen).await?;
            let mut after = before.state.clone();
            after.body = Body::of_post(&after.post, &self.elements)?;
            self.change(&access, &before, after, Action::Discard).await
        })
    }

    /// Move an entry to the trash. In the trash it stays as it was, with its working copy.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not.
    pub async fn trash(&self, caller: &Caller, id: Id) -> Result<EntryView> {
        until_written!(async {
            let (access, before) = self.load_for(caller, id, Action::Trash).await?;
            let mut after = before.state.clone();
            Arc::make_mut(&mut after.post).status = PostStatus::Trash;
            self.change(&access, &before, after, Action::Trash).await
        })
    }

    /// Take an entry out of the trash. It's a draft then, also when it was published before. If someone took
    /// its slug meanwhile, it gets another.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, and [`Error::Invalid`] when it isn't in the trash.
    pub async fn restore(&self, caller: &Caller, id: Id) -> Result<EntryView> {
        until_written!(async {
            let (access, before) = self.load_for(caller, id, Action::Restore).await?;
            if before.state.post.status != PostStatus::Trash {
                return Err(Error::Invalid("this isn't in the trash".into()));
            }
            let mut after = before.state.clone();
            Arc::make_mut(&mut after.post).status = PostStatus::Draft;
            match self.change(&access, &before, after, Action::Restore).await {
                // Someone else took the slug that was free a moment ago. The next one will do.
                Err(Error::Duplicate { .. }) => Err(conflict(Kind::Post, id)),
                result => result,
            }
        })
    }

    /// Delete an entry for good, with its working copy. Only from the trash, and only by people.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when the caller may not, and [`Error::Invalid`] when it isn't in the trash or
    /// others are under it.
    pub async fn delete(&self, caller: &Caller, id: Id) -> Result<()> {
        until_written!(async {
            let (access, before) = self.load_for(caller, id, Action::Delete).await?;
            if before.state.post.status != PostStatus::Trash {
                return Err(Error::Invalid("move it to the trash first".into()));
            }
            let mut builder = self.builder(access.actor(), &[&before])?;
            builder.does(id, Action::Delete.as_str());
            post::delete(self.storage, &mut builder, &MayEdit::EveryLanguage, &before.post_record).await?;
            self.storage.apply(&builder.build()).await?;
            Ok(())
        })
    }

    /// The entry, when the caller may do `action` with it.
    pub(super) async fn load_for(&self, caller: &Caller, id: Id, action: Action) -> Result<(Access, Loaded)> {
        let access = self.access(caller).await?;
        let loaded = self.load(&access, id).await?;
        access.check(action, &loaded.subject())?;
        Ok((access, loaded))
    }

    async fn change(&self, access: &Access, before: &Loaded, after: State, action: Action) -> Result<EntryView> {
        let writing = Writing {
            before,
            after,
            action: action.as_str(),
            known: false,
            supersede: false,
        };
        let written = self.write(access, writing).await?;
        self.view(access, &written).await
    }

    /// Check that the working copy still says what it said at the version `seen`.
    async fn check_seen(&self, access: &Access, now: &Loaded, seen: Version) -> Result<()> {
        if seen == now.version {
            return Ok(());
        }
        let past = Past::load(self.storage, &self.elements, now.state.post.id).await?;
        let start = past.position_near(seen, access)?;
        let base = past.version_after(start).ok_or(Error::NotFound)?;
        let base = past.states([base]).at(base).await?;
        let changes = base.body.changes(&now.state.body);
        if changes.is_empty() {
            return Ok(());
        }
        let last = past.who_changed(start).await?;
        let clashes = changes
            .into_iter()
            .map(|part| Clash {
                theirs: now.state.body.value(&part),
                yours: base.body.value(&part),
                by: last.get(&part).map(|(actor, _)| actor.clone()),
                at: last.get(&part).map(|(_, at)| *at),
                part,
            })
            .collect();
        Err(self.overtaken(&now.state.post.post_type, now.version, clashes).await?)
    }
}
