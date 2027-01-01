//! From one set of plugins to the next (record 0018, Decisions 32 to 37).
//!
//! 1. Whoever changes something writes the next set down beside the current one. Its number is one higher, so only one of
//!    several can.
//! 2. They start what is new in it, and call it with its own examples. The other copies of the site see the set, say that
//!    they're there, and do the same.
//! 3. When all of them are ready, or after 30 seconds, it becomes the current one in one transaction, with what it changes
//!    and a line in the Event log.
//! 4. Every copy takes it from there in one step. What nobody needs any more ends after the longest call.
//!
//! When something fails before the third, nothing has changed, and the page says why.
//!
//! **Turning off never waits for a trial.** It ends the one that is under way, on every copy, which can be tried again.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::{Duration, Instant};

use componentor_accounts::audit::{self, Action, By};
use componentor_accounts::people::TRIES;
use componentor_accounts::session::now;
use componentor_core::Error;
use componentor_core::access::roles::{ACTIVATE_PLUGINS, INSTALL_PLUGINS};
use componentor_core::access::users::Standing;
use componentor_plugin_host::health::Paused;
use componentor_plugin_package::Permission;
use componentor_releases::PublicKey;
use componentor_store_laravel::LaravelStore;
use laravel::db::{self, col, values};
use laravel::str::{Uuid, uuid7};
use laravel::time::Timestamp;

use super::given;
use super::hooks::actions::keep_places;
use super::set::{Care, Set, paused_to_text};
use super::store::{self, Content, Entry, Installed, SetRow, Version};
use super::tools;
use super::{Plugins, Why, ours, settings, tables, times, types};
use crate::changes::id;

/// Somebody who prepares a set and is gone doesn't hold up the others for longer. It's more than preparing ever takes.
const FORGOTTEN_AFTER: Duration = Duration::from_mins(3);
/// How long somebody waits for another change to end.
const PATIENCE: Duration = Duration::from_secs(20);
/// How often a trial looks whether somebody has given up on it.
const LOOKS: Duration = Duration::from_millis(300);

/// What somebody wants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wish {
    /// Use a version that is here, with everything that it asks for. `trusts_key` says that they were warned about who made
    /// it.
    Install {
        version: Uuid,
        trusts_key: bool,
    },
    /// Turn it on, let it go on after a pause, or bring it back.
    On(String),
    /// Go along with the program to the version of ours that it has inside. Only the site itself does this, and only for
    /// what nobody has to approve.
    Follow {
        version: Uuid,
    },
    Off(String),
    /// Go back to the version before.
    Back(String),
    Remove(String),
    /// Don't trust the key with this fingerprint any more. Every plugin that is signed with it is turned off with that
    /// (Decision 44).
    Withdraw(String),
    /// Only the site itself does this.
    Pause {
        version: Uuid,
        why: String,
    },
}

impl Wish {
    /// Whether it changes which program runs or what it may do. Then it takes more than turning one on and off.
    #[must_use]
    pub const fn installs(&self) -> bool {
        matches!(
            self,
            Self::Install { .. } | Self::Back(_) | Self::Remove(_) | Self::Withdraw(_)
        )
    }

    /// Whether a person wants something to stop. That can't wait for a plugin that is tried, which may be the very one.
    const fn goes_first(&self) -> bool {
        matches!(self, Self::Off(_) | Self::Remove(_) | Self::Withdraw(_))
    }

    /// Whether it's possible while the site runs without plugins: nothing has to be tried for it.
    const fn stops(&self) -> bool {
        matches!(
            self,
            Self::Off(_) | Self::Remove(_) | Self::Withdraw(_) | Self::Pause { .. }
        )
    }
}

/// Why something wasn't done.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum No {
    /// This program runs without plugins.
    WithoutPlugins,
    /// Another change is under way.
    Busy,
    /// It isn't as the page showed it any more.
    NotNow,
    /// Somebody else made it, and nobody has said yet that they trust them.
    KeyFirst,
    /// This person may not.
    NotAllowed,
    /// It was tried, and the plugins are as before.
    Failed(Why),
}

/// What came of a change that worked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    pub action: Action,
    /// The name of the plugin, or of the key.
    pub name: String,
    pub version: String,
}

/// What a change does.
struct Plan {
    /// The plugins that are different after it.
    changed: Vec<Installed>,
    /// The version that it's about. A key has none.
    version: Option<Version>,
    /// What that is allowed from now on, if it was approved now.
    approves: Option<BTreeSet<Permission>>,
    /// The key that is approved with it.
    trusts: Option<PublicKey>,
    withdraws: Option<store::Key>,
    action: Action,
    content: Content,
    before: Content,
}

impl Plan {
    /// Whether there's something in the next set that isn't in this one.
    fn is_new(&self, entry: &Entry) -> bool {
        self.before.is_new(entry)
    }

    fn starts_something(&self) -> bool {
        self.content.plugins.iter().any(|entry| self.is_new(entry))
    }

    /// The name of what it's about, and its version.
    fn about(&self) -> (String, String) {
        let key = self.withdraws.as_ref().map(|key| (key.name.clone(), String::new()));
        let version = self.version.as_ref();
        key.or_else(|| version.map(|one| (one.slug.clone(), one.version.clone())))
            .unwrap_or_default()
    }

    /// What was approved, for the Event log: what the plugin may ask, and its hooks.
    fn granted(&self) -> Option<String> {
        let mut all: Vec<_> = self.approves.as_ref()?.iter().map(ToString::to_string).collect();
        let manifest = self.version.as_ref().and_then(Version::manifest);
        all.extend(
            manifest
                .iter()
                .flat_map(|manifest| manifest.hooks.keys())
                .map(|hook| hook.name().to_owned()),
        );
        Some(all.join(" "))
    }
}

/// Write down that a plugin has paused itself on this copy, so that it is on all of them. Nobody waits for it.
pub(super) fn pause_later(entry: Entry, why: Paused) {
    let work = async move {
        let plugins = laravel::resolve::<Plugins>().await?;
        let wish = Wish::Pause {
            version: entry.version_id,
            why: paused_to_text(why),
        };
        for _ in 0..20 {
            match plugins.change(wish.clone(), None).await? {
                Err(No::Busy) => tokio::time::sleep(Duration::from_secs(3)).await,
                Ok(_) | Err(_) => return Ok(()),
            }
        }
        Ok(())
    };
    if let Err(error) = laravel::task::background(work) {
        tracing::warn!(%error, "that a plugin is paused can't be written down");
    }
}

impl Plugins {
    /// Change something, and wait until it's done everywhere. Without a person, it's someone with access to the server, or
    /// the site itself.
    ///
    /// # Errors
    ///
    /// Fails when the database does. Then the plugins are as before.
    pub async fn change(&self, wish: Wish, by: Option<By>) -> laravel::Result<Result<Done, No>> {
        if self.is_off() && !wish.stops() {
            return Ok(Err(No::WithoutPlugins));
        }
        if let Some(by) = by
            && !may(by, wish.installs()).await?
        {
            return Ok(Err(No::NotAllowed));
        }
        let patient = tokio::time::timeout(PATIENCE, self.working.lock());
        let lock = match self.working.try_lock() {
            Ok(lock) => Ok(lock),
            Err(_) if wish.goes_first() => {
                end_trial().await?;
                // The same for those that begin meanwhile.
                let ends = || async { end_trial().await.err().map(Err) };
                beside(LOOKS, async { Ok(patient.await) }, ends).await?
            }
            Err(_) => patient.await,
        };
        let Ok(mut next) = lock else {
            return Ok(Err(No::Busy));
        };
        *next = None;
        if wish.goes_first() {
            // One that another copy of the site is trying.
            end_trial().await?;
        }
        let (row, plan) = match self.begin(&wish).await? {
            Ok(begun) => begun,
            Err(no) => return Ok(Err(no)),
        };
        // From here on, it's written down how this ends.
        let done = match self.go(&row, &plan, by).await {
            Ok(Ok(())) => {
                let (name, version) = plan.about();
                return Ok(Ok(Done {
                    action: plan.action,
                    name,
                    version,
                }));
            }
            Ok(Err(why)) => Ok(Err(No::Failed(why))),
            Err(error) => Err(error),
        };
        let why = match &done {
            Ok(Err(No::Failed(why))) => why.clone(),
            _ => Why::new("other", ""),
        };
        give_up(row.id, &why, by).await?;
        done
    }

    /// Write down the next set, if nobody else is doing so.
    async fn begin(&self, wish: &Wish) -> laravel::Result<Result<(SetRow, Plan), No>> {
        let (_, next) = store::now_and_next().await?;
        if let Some(next) = next {
            if now() < next.made_at + FORGOTTEN_AFTER {
                return Ok(Err(No::Busy));
            }
            give_up(next.id, &Why::new("interrupted", ""), None).await?;
        }
        let number = store::highest_number().await? + 1;
        let plan = match self.plan(wish).await? {
            Ok(plan) => plan,
            Err(no) => return Ok(Err(no)),
        };
        let withdrawn = plan.withdraws.as_ref();
        let key = withdrawn
            .map(|key| key.name.clone())
            .or_else(|| plan.trusts.as_ref().map(store::name_of));
        // Several plugins can be turned off with their key. Otherwise it's about one, which has a name and a version.
        let (slug, version) = if withdrawn.is_some() {
            Default::default()
        } else {
            plan.about()
        };
        let off = withdrawn.map(|_| {
            let off: Vec<_> = plan.changed.iter().map(|one| one.slug.as_str()).collect();
            off.join(" ")
        });
        let id = uuid7();
        let row = values! {
            id: id, number: number, state: store::PREPARING, content: serde_json::to_string(&plan.content)?,
            slug: slug, version: version, granted: plan.granted(), key_name: key, turned_off: off, made_at: now(),
        };
        // Of several with the same number, the database takes one. What the others have planned may not fit any more.
        store::sets().insert_or_ignore(row).await?;
        let (_, next) = store::now_and_next().await?;
        match next {
            Some(row) if row.id == id => Ok(Ok((row, plan))),
            _ => Ok(Err(No::Busy)),
        }
    }

    /// What this wish does, with everything as it is now.
    async fn plan(&self, wish: &Wish) -> laravel::Result<Result<Plan, No>> {
        let mut installed = store::installed().await?;
        let before = store::content(&installed).await?;
        let place = |slug: &str| installed.iter().position(|one| one.slug == slug);
        if let Wish::Withdraw(fingerprint) = wish {
            return self.plan_withdrawing(fingerprint, installed, before).await;
        }
        let (mut one, mut approves, mut trusts) = (None, None, None);
        let action = match wish {
            Wish::Install { version, trusts_key } => {
                let Some(new) = store::version(*version).await? else {
                    return Ok(Err(No::NotNow));
                };
                let Some(manifest) = new.manifest() else {
                    return Ok(Err(No::NotNow));
                };
                if self.may_run(&new.signer).is_err() {
                    return Ok(Err(No::NotNow));
                }
                let old = place(&new.slug).map(|at| installed[at].clone());
                if self.takes_our_name(&new, old.as_ref()) || self.needs_trust(&new, old.as_ref()).await? {
                    if !trusts_key {
                        return Ok(Err(No::KeyFirst));
                    }
                    trusts = new.key();
                }
                approves = Some(manifest.permissions);
                let is_there = old.as_ref().is_some_and(|old| old.status != store::REMOVED);
                // Such as after its key was withdrawn, and is approved again.
                let is_same = old
                    .as_ref()
                    .is_some_and(|old| old.version_id == new.id && old.status == store::OFF);
                one = Some(Installed {
                    inside: self.version_inside(&new).await?,
                    id: old.as_ref().map_or_else(uuid7, |old| old.id),
                    slug: new.slug.clone(),
                    status: store::ON.to_owned(),
                    version_id: new.id,
                    before_id: match &old {
                        Some(old) if old.version_id != new.id => Some(old.version_id),
                        Some(old) => old.before_id,
                        None => None,
                    },
                    signer: new.signer,
                    paused_at: None,
                    paused_why: None,
                    removed_at: None,
                    installed_at: old
                        .as_ref()
                        .filter(|_| is_there)
                        .map_or_else(now, |old| old.installed_at),
                });
                if is_same {
                    Action::PluginOn
                } else if is_there {
                    Action::PluginUpdated
                } else {
                    Action::PluginInstalled
                }
            }
            Wish::Follow { version } => {
                let Some(new) = store::version(*version).await? else {
                    return Ok(Err(No::NotNow));
                };
                let old = place(&new.slug).map(|at| installed[at].clone());
                let ours = |old: &Installed| old.signer == store::US && new.signer == store::US;
                let Some(old) = old.filter(|old| ours(old) && old.version_id != new.id) else {
                    return Ok(Err(No::NotNow));
                };
                let (Some(used), Some(manifest)) = (store::version(old.version_id).await?, new.manifest()) else {
                    return Ok(Err(No::NotNow));
                };
                if ours::wants_more(&new, &used) {
                    return Ok(Err(No::NotAllowed));
                }
                let is_older = used.manifest().is_some_and(|used| manifest.version < used.version);
                approves = Some(manifest.permissions);
                // On or off, or removed: that stays as it is.
                one = Some(Installed {
                    inside: self.version_inside(&new).await?,
                    version_id: new.id,
                    before_id: Some(old.version_id),
                    paused_at: None,
                    paused_why: None,
                    ..old
                });
                if is_older {
                    Action::PluginWentBack
                } else {
                    Action::PluginUpdated
                }
            }
            Wish::On(slug) => {
                let found = place(slug).map(|at| installed[at].clone());
                let Some(found) = found.filter(|one| one.status != store::ON || one.paused_at.is_some()) else {
                    return Ok(Err(No::NotNow));
                };
                if !self.is_trusted(found.version_id).await? {
                    return Ok(Err(No::KeyFirst));
                }
                let action = match (found.status.as_str(), found.paused_at) {
                    (store::REMOVED, _) => Action::PluginBroughtBack,
                    (store::ON, Some(_)) => Action::PluginResumed,
                    _ => Action::PluginOn,
                };
                one = Some(Installed {
                    status: store::ON.to_owned(),
                    paused_at: None,
                    paused_why: None,
                    removed_at: None,
                    ..found
                });
                action
            }
            Wish::Off(slug) => {
                let found = place(slug).map(|at| installed[at].clone());
                one = found.filter(|one| one.status == store::ON).map(|found| Installed {
                    status: store::OFF.to_owned(),
                    paused_at: None,
                    paused_why: None,
                    ..found
                });
                Action::PluginOff
            }
            Wish::Back(slug) => {
                let found = place(slug).map(|at| installed[at].clone());
                if let Some(found) = found.filter(|one| one.status != store::REMOVED)
                    && let Some(id) = found.before_id
                    && let Some(before) = store::version(id).await?
                {
                    if self.needs_trust(&before, None).await? {
                        return Ok(Err(No::KeyFirst));
                    }
                    one = Some(Installed {
                        version_id: before.id,
                        before_id: Some(found.version_id),
                        signer: before.signer,
                        paused_at: None,
                        paused_why: None,
                        ..found
                    });
                }
                Action::PluginWentBack
            }
            Wish::Remove(slug) => {
                let found = place(slug).map(|at| installed[at].clone());
                one = found.filter(|one| one.status != store::REMOVED).map(|found| Installed {
                    status: store::REMOVED.to_owned(),
                    paused_at: None,
                    paused_why: None,
                    removed_at: Some(now()),
                    ..found
                });
                Action::PluginRemoved
            }
            Wish::Pause { version, why } => {
                let is_it =
                    |one: &&Installed| one.version_id == *version && one.status == store::ON && one.paused_at.is_none();
                one = installed.iter().find(is_it).cloned().map(|found| Installed {
                    paused_at: Some(now()),
                    paused_why: Some(why.clone()),
                    ..found
                });
                Action::PluginPaused
            }
            // Handled above.
            Wish::Withdraw(_) => return Ok(Err(No::NotNow)),
        };
        let Some(one) = one else {
            return Ok(Err(No::NotNow));
        };
        let Some(version) = store::version(one.version_id).await? else {
            return Ok(Err(No::NotNow));
        };
        match installed.iter_mut().find(|other| other.id == one.id) {
            Some(other) => *other = one.clone(),
            None => installed.push(one.clone()),
        }
        installed.sort_by(|a, b| a.slug.cmp(&b.slug));
        let mut content = store::content(&installed).await?;
        if let Some(approves) = &approves
            && let Some(entry) = content.plugins.iter_mut().find(|entry| entry.slug == one.slug)
        {
            // It's written down when all of this is.
            entry.granted = approves.clone();
        }
        Ok(Ok(Plan {
            changed: vec![one],
            version: Some(version),
            approves,
            trusts,
            withdraws: None,
            action,
            content,
            before,
        }))
    }

    /// Every plugin with this key is off afterwards. They keep everything else.
    async fn plan_withdrawing(
        &self,
        fingerprint: &str,
        mut installed: Vec<Installed>,
        before: Content,
    ) -> laravel::Result<Result<Plan, No>> {
        let Some(key) = store::keys()
            .await?
            .into_iter()
            .find(|key| key.fingerprint == fingerprint)
        else {
            return Ok(Err(No::NotNow));
        };
        let mut changed = Vec::new();
        for one in &mut installed {
            if one.signer == fingerprint && one.status == store::ON {
                store::OFF.clone_into(&mut one.status);
                (one.paused_at, one.paused_why) = (None, None);
                changed.push(one.clone());
            }
        }
        Ok(Ok(Plan {
            changed,
            version: None,
            approves: None,
            trusts: None,
            withdraws: Some(key),
            action: Action::PluginKeyWithdrawn,
            content: store::content(&installed).await?,
            before,
        }))
    }

    /// What the program has inside it now, if this version is one of ours.
    async fn version_inside(&self, new: &Version) -> laravel::Result<Option<String>> {
        if new.signer != store::US {
            return Ok(None);
        }
        let inside = self.read_inside(&new.slug).await?;
        Ok(inside.map(|package| package.manifest.version.to_string()))
    }

    /// Whether whoever signed this version is still trusted.
    async fn is_trusted(&self, version: Uuid) -> laravel::Result<bool> {
        Ok(match store::version(version).await? {
            Some(version) => !self.needs_trust(&version, None).await?,
            None => true,
        })
    }

    /// Whether somebody must be warned first about who made this: a key that nobody has approved here, or another one than
    /// the name belongs to (Decisions 44 and 45).
    pub async fn needs_trust(&self, new: &Version, old: Option<&Installed>) -> laravel::Result<bool> {
        if old.is_some_and(|old| old.signer != new.signer) {
            return Ok(true);
        }
        let is_known = matches!(new.signer.as_str(), store::US | store::NOBODY);
        Ok(!is_known && !store::is_approved(&new.signer).await?)
    }

    /// Prepare it, and make it the current one.
    async fn go(&self, row: &SetRow, plan: &Plan, by: Option<By>) -> laravel::Result<Result<(), Why>> {
        let began = Instant::now();
        let now_here = self.here();
        let mut set = None;
        if plan.starts_something() {
            let care = if now_here.is_known { Care::Try } else { Care::OnlyTry };
            let is_new = |entry: &Entry| plan.is_new(entry);
            let ready = async {
                let ready = self
                    .prepare((row.number, &plan.content), &now_here.set, is_new, care)
                    .await?;
                let others = match &ready {
                    Ok(_) => self.wait_for_others(row, began).await?,
                    Err(_) => Ok(()),
                };
                Ok::<_, laravel::Error>(others.and(ready))
            };
            let id = row.id;
            let gave_way = move || async move { is_given_up(id).await.then(|| Ok(Err(Why::new("gave-way", "")))) };
            let ready = beside(LOOKS, ready, gave_way).await?;
            match ready {
                Ok(ready) => set = Some(ready),
                Err(why) => return Ok(Err(why)),
            }
        }
        if let Err(why) = self.commit(row, plan, by).await? {
            return Ok(Err(why));
        }
        if !now_here.is_known || self.is_off() {
            return Ok(Ok(()));
        }
        let set = match set {
            Some(set) => set,
            // Nothing is new, so this only leaves something out.
            None => match self
                .prepare((row.number, &plan.content), &now_here.set, |_| false, Care::Start)
                .await?
            {
                Ok(set) => set,
                Err(why) => return Ok(Err(why)),
            },
        };
        self.use_set(set);
        Ok(Ok(()))
    }

    /// Wait until all copies that say they're there are ready.
    async fn wait_for_others(&self, row: &SetRow, began: Instant) -> laravel::Result<Result<(), Why>> {
        let pace = self.pace;
        loop {
            let copies: Vec<store::CopyRow> = store::copies()
                .use_write_connection()
                .filter(col("number").eq(row.number) & col("id").ne(self.copy))
                .select(["id", "is_ready", "trouble"])
                .get()
                .await?;
            if let Some(trouble) = copies.iter().find_map(|copy| copy.trouble.clone()) {
                return Ok(Err(Why::new("another-copy", trouble)));
            }
            let all_are_ready = copies.iter().all(|copy| copy.is_ready);
            // Everybody has looked meanwhile, or is gone.
            if (all_are_ready && began.elapsed() >= pace.gather) || began.elapsed() >= pace.at_most {
                return Ok(Ok(()));
            }
            tokio::time::sleep(pace.quick).await;
        }
    }

    /// Make it the current one. Says why not, such as when somebody has given up on it meanwhile.
    async fn commit(&self, row: &SetRow, plan: &Plan, by: Option<By>) -> laravel::Result<Result<(), Why>> {
        // Somebody can change the roles or the content types at the same moment.
        for _ in 0..TRIES {
            match self.try_commit(row, plan, by).await {
                Err(error) if error.downcast_ref::<Error>().is_some_and(is_conflict) => {}
                Err(error) => {
                    return match error.downcast_ref::<Lost>() {
                        Some(Lost(why)) => Ok(Err(why.clone())),
                        None => Err(error),
                    };
                }
                Ok(()) => return Ok(Ok(())),
            }
        }
        Ok(Err(Why::new("interrupted", "")))
    }

    async fn try_commit(&self, row: &SetRow, plan: &Plan, by: Option<By>) -> laravel::Result<()> {
        db::transaction_with_attempts(TRIES, async |_| {
            store::sets()
                .filter(col("state").eq(store::CURRENT))
                .update(values! { state: store::EARLIER })
                .await?;
            let taken = store::sets()
                .filter(col("id").eq(row.id) & col("state").eq(store::PREPARING))
                .update(values! { state: store::CURRENT })
                .await?;
            if taken == 0 {
                return Err(Lost(Why::new("interrupted", "")).into());
            }
            if let (Some(version), Some(granted)) = (&plan.version, &plan.approves) {
                store::approve(version, granted).await?;
            }
            if let Some(key) = &plan.trusts {
                store::approve_key(key).await?;
                record(by, Action::PluginKeyApproved, row.id).await?;
            }
            if let Some(key) = &plan.withdraws {
                store::forget_key(key).await?;
            }
            for one in &plan.changed {
                if store::save(one).await?.is_some_and(|signer| signer != one.signer) {
                    settings::forget_secrets(&one.slug).await?;
                    tools::turn_all_off(&one.slug).await?;
                }
            }
            for entry in plan.content.plugins.iter().filter(|entry| !entry.types.is_empty()) {
                let is_changed = plan.changed.iter().any(|one| one.slug == entry.slug);
                let version = plan.version.as_ref().filter(|version| version.id == entry.version_id);
                if let Some(manifest) = version.filter(|_| is_changed).and_then(Version::manifest)
                    && let Err(why) = types::bring(&entry.slug, &manifest).await?
                {
                    return Err(Lost(Why::new("types", why)).into());
                }
            }
            keep_places(&plan.content).await?;
            times::keep(&plan.content).await?;
            store::copies().delete().await?;
            record(by, plan.action, row.id).await
        })
        .await
    }

    /// Follow what the database says: prepare what is being prepared, and use what is the current one. Safe to call often.
    ///
    /// # Errors
    ///
    /// Fails when the database does. The next one goes on from there.
    pub async fn follow(&self) -> laravel::Result<()> {
        if self.is_off() {
            return Ok(());
        }
        // Whoever changes something here does all of it.
        let Ok(mut next) = self.working.try_lock() else {
            return Ok(());
        };
        let until = Instant::now() + self.pace.at_most + self.pace.gather;
        loop {
            let (current, preparing) = store::now_and_next().await?;
            self.catch_up(current.as_ref(), &mut next).await?;
            let Some(row) = preparing.filter(|row| now() < row.made_at + FORGOTTEN_AFTER) else {
                *next = None;
                return Ok(());
            };
            if Instant::now() >= until {
                return Ok(());
            }
            if next.as_ref().is_none_or(|(number, _)| *number != row.number) {
                *next = Some((row.number, self.prepare_beside(&row, current.as_ref()).await?));
            }
            tokio::time::sleep(self.pace.quick).await;
        }
    }

    /// Say that this copy is there, and prepare what another one is preparing.
    async fn prepare_beside(&self, row: &SetRow, current: Option<&SetRow>) -> laravel::Result<Option<Set>> {
        let own = || store::copies().filter(col("id").eq(self.copy));
        own().delete().await?;
        store::copies()
            .insert(values! { id: self.copy, number: row.number, is_ready: false })
            .await?;
        let now_here = self.here().set;
        let content = row.content()?;
        let before = current.map(SetRow::content).transpose()?.unwrap_or_default();
        let is_new = |entry: &Entry| before.is_new(entry);
        let ready = async {
            let ready = self.prepare((row.number, &content), &now_here, is_new, Care::Try);
            ready.await.map(Some)
        };
        let id = row.id;
        let gave_way = move || async move { is_given_up(id).await.then_some(Ok(None)) };
        let Some(ready) = beside(LOOKS, ready, gave_way).await? else {
            return Ok(None);
        };
        let trouble = ready.as_ref().err().map(|why| why.detail.clone());
        own()
            .update(values! { is_ready: ready.is_ok(), trouble: trouble })
            .await?;
        Ok(ready.ok())
    }

    /// Use the current set, if this copy doesn't yet.
    async fn catch_up(&self, current: Option<&SetRow>, next: &mut Prepared) -> laravel::Result<()> {
        let here = self.here();
        let Some(row) = current else {
            if !here.is_known || here.set.number != 0 {
                self.use_set(Set::default());
            }
            return Ok(());
        };
        let tries_again = here
            .set
            .broken_since()
            .is_some_and(|since| since.elapsed() >= self.pace.again);
        if here.is_known && here.set.number == row.number && !tries_again {
            return Ok(());
        }
        if let Some((number, Some(_))) = next
            && *number == row.number
            && let Some((_, Some(set))) = next.take()
        {
            self.use_set(set);
            return Ok(());
        }
        if !tries_again {
            // It's behind the others, so nobody gets an answer from it now.
            self.fall_behind();
        }
        let content = row.content()?;
        let ready = self
            .prepare((row.number, &content), &here.set, |_| false, Care::Start)
            .await?;
        if let Ok(set) = ready {
            self.use_set(set);
        }
        Ok(())
    }
}

/// The set that this copy has prepared for a number, or nothing if it couldn't.
pub(super) type Prepared = Option<(i64, Option<Set>)>;

/// Somebody else has given up on a set, or the site can't have it.
#[derive(Debug)]
struct Lost(Why);

const fn is_conflict(error: &Error) -> bool {
    matches!(error, Error::Conflict { .. })
}

impl std::fmt::Display for Lost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "this set of plugins can't be used: {}", self.0.what)
    }
}

impl std::error::Error for Lost {}

/// Whether this person may change plugins. Turning one on and off takes less than installing one.
async fn may(by: By, installs: bool) -> laravel::Result<bool> {
    let standing = Standing::of(&LaravelStore::new(), id(by.person)).await?;
    Ok(standing.has(if installs { INSTALL_PLUGINS } else { ACTIVATE_PLUGINS }))
}

async fn record(by: Option<By>, action: Action, set: Uuid) -> laravel::Result<()> {
    match by {
        Some(by) => audit::record(by, action, Some(set), None).await,
        None => audit::record_by_app_about(Uuid::nil(), action, set).await,
    }
}

/// Write down that a set won't be the current one, and why.
async fn give_up(set: Uuid, why: &Why, by: Option<By>) -> laravel::Result<()> {
    let detail: String = why.detail.chars().take(2_000).collect();
    db::transaction(async |_| {
        let taken = store::sets()
            .filter(col("id").eq(set) & col("state").eq(store::PREPARING))
            .update(values! { state: store::FAILED, why: why.what, detail: detail })
            .await?;
        store::copies().delete().await?;
        if taken == 1 {
            record(by, Action::PluginFailed, set).await?;
        }
        Ok(())
    })
    .await
}

/// Do something, and look every now and then whether to stop with it. When it's done, a look that has begun still ends: to
/// break off a question to the database costs a connection.
pub(super) async fn beside<T, Look: Future<Output = Option<T>>>(
    pause: Duration,
    work: impl Future<Output = T>,
    look: impl Fn() -> Look,
) -> T {
    let mut work = std::pin::pin!(work);
    loop {
        tokio::select! {
            biased;
            done = &mut work => return done,
            () = tokio::time::sleep(pause) => {}
        }
        let mut looks = std::pin::pin!(look());
        let mut done = None;
        let stop = loop {
            tokio::select! {
                biased;
                is_done = &mut work, if done.is_none() => done = Some(is_done),
                stop = &mut looks => break stop,
            }
        };
        if let Some(end) = done.or(stop) {
            return end;
        }
    }
}

/// Whether somebody has given up on this set, or somebody else on this copy of the site has finished it.
async fn is_given_up(set: Uuid) -> bool {
    let state = store::sets().use_write_connection().filter(col("id").eq(set));
    // When the database doesn't answer, whatever is under way hears it too.
    let state = state.value::<String>("state").await;
    state.is_ok_and(|state| state.as_deref() != Some(store::PREPARING))
}

/// Give up on the set that is being prepared, if something is tried for it. One that only leaves something out is done at
/// once, and stays.
async fn end_trial() -> laravel::Result<()> {
    let (current, Some(next)) = store::now_and_next().await? else {
        return Ok(());
    };
    let before = current.map(|row| row.content()).transpose()?.unwrap_or_default();
    if next.content()?.plugins.iter().any(|entry| before.is_new(entry)) {
        give_up(next.id, &Why::new("gave-way", ""), None).await?;
    }
    Ok(())
}

/// How long something was set aside for.
pub const KEPT_FOR: Duration = Duration::from_hours(30 * 24);
/// A version that nobody has approved stays for so long.
const WAITS_FOR: Duration = Duration::from_hours(24);

/// Delete what was removed 30 days ago, what nobody has approved for a day, and sets as old as the Event log. Safe to run
/// from several copies at once.
///
/// # Errors
///
/// Fails when the database does. The next one goes on from there.
pub async fn clean_up(plugins: Arc<Plugins>) -> laravel::Result<()> {
    let Ok(_alone) = plugins.working.try_lock() else {
        return Ok(());
    };
    let old: Timestamp = now() - audit::ENTRIES_FOR;
    store::sets()
        .filter(col("state").is_in([store::EARLIER, store::FAILED]) & col("made_at").lt(old))
        .delete()
        .await?;
    if store::now_and_next().await?.1.is_some() {
        return Ok(());
    }
    for gone in store::installed().await? {
        let is_over = gone.removed_at.is_some_and(|removed| removed < now() - KEPT_FOR);
        if gone.status != store::REMOVED || !is_over {
            continue;
        }
        let all: Vec<Uuid> = store::versions().filter(col("slug").eq(&gone.slug)).pluck("id").await?;
        let deleted = store::all_installed()
            .filter(col("id").eq(gone.id) & col("status").eq(store::REMOVED))
            .delete()
            .await?;
        if deleted == 1 {
            store::delete_versions(all).await?;
            forget(&gone.slug).await?;
            tracing::info!(plugin = gone.slug, "a plugin that was removed is deleted for good");
        }
    }
    let installed = store::installed().await?;
    let used: Vec<Uuid> = installed
        .iter()
        .flat_map(|one| [Some(one.version_id), one.before_id])
        .flatten()
        .collect();
    let mut unused = store::versions().filter(col("added_at").lt(now() - WAITS_FOR));
    if !used.is_empty() {
        unused = unused.filter(col("id").is_not_in(used));
    }
    let unused: Vec<Uuid> = unused.pluck("id").await?;
    store::delete_versions(unused).await?;
    // What is left when the server stopped while it deleted one, or when a new one made its tables and was never used.
    // Every version is there before anything else of its plugin, so they're asked for last.
    let mut left = slugs_with_something().await?;
    let known: Vec<String> = store::versions().use_write_connection().pluck("slug").await?;
    left.retain(|slug| !known.contains(slug));
    for slug in left {
        forget(&slug).await?;
        tracing::info!(plugin = slug, "what was left of a plugin is deleted");
    }
    let names: BTreeSet<_> = installed.into_iter().map(|one| one.slug).collect();
    let folder = plugins.folder.clone();
    tokio::task::spawn_blocking(move || forget_folders(&folder, &names)).await?;
    Ok(())
}

/// Delete everything that belongs to a plugin besides its versions. The list of its tables goes last, so that this can be done
/// again when it was interrupted.
async fn forget(slug: &str) -> laravel::Result<()> {
    settings::delete(slug).await?;
    given::delete(slug).await?;
    types::leave(slug).await?;
    tables::drop_all(slug).await
}

/// Every plugin that has something of its own in the database.
async fn slugs_with_something() -> laravel::Result<BTreeSet<String>> {
    let mut found = BTreeSet::new();
    for table in ["package_settings", "package_given", "package_stamps", "package_tables"] {
        let slugs: Vec<String> = db::table(table).use_write_connection().distinct().pluck("slug").await?;
        found.extend(slugs);
    }
    Ok(found)
}

/// The files of plugins that aren't installed any more, and finished code that was made from them.
fn forget_folders(folder: &std::path::Path, names: &BTreeSet<String>) {
    for kind in ["packages", "code"] {
        let Ok(all) = std::fs::read_dir(folder.join(kind)) else {
            continue;
        };
        for entry in all.flatten() {
            if !entry.file_name().to_str().is_some_and(|name| names.contains(name)) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
}
