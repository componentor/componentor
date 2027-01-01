//! What the page Plugins does, for whoever runs the server. They can change the site's files and its database already, so
//! nobody asks them who they are.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use componentor_plugin_package::{Manifest, is_slug};
use laravel::console::{Console, command};
use laravel::container::{Inject, Registrar};
use laravel::str::Uuid;

use super::change::{No, Wish};
use super::review::{Adds, adds, alike, are_like};
use super::store::{self, Installed};
use super::tables::people;
use super::{Plugins, set};

pub(super) fn add(app: &mut Registrar) {
    app.commands()
        .add::<list>()
        .add::<install>()
        .add::<on>()
        .add::<off>()
        .add::<update>()
        .add::<back>()
        .add::<remove>()
        .add::<distrust>()
        .add::<person>();
}

/// A terminal does what some signs say.
fn plain(text: &str) -> String {
    text.chars().filter(|sign| !sign.is_control()).collect()
}

/// List the plugins of the site.
#[command("plugins")]
pub async fn list(plugins: Inject<Plugins>, console: &mut Console) -> laravel::Result<u8> {
    let all = store::installed().await?;
    if all.is_empty() {
        console.info("This site has no plugins.");
    }
    for one in &all {
        let version = store::version(one.version_id).await?;
        let state = match (&one.paused_why, one.status.as_str()) {
            (Some(why), _) => format!("paused, because it failed too often ({:?})", set::paused_from_text(why)),
            (None, store::REMOVED) => "removed, and deleted 30 days after that".to_owned(),
            (None, status) => status.to_owned(),
        };
        let number = version.as_ref().map_or("?", |version| version.version.as_str());
        console.line(format!("{} {number}: {state}", one.slug));
        for permission in version.iter().flat_map(store::Version::granted) {
            console.line(format!("  may {permission}"));
        }
        for hook in version.iter().flat_map(hooks_of) {
            console.line(format!("  is asked at {hook}"));
        }
    }
    for key in store::keys().await? {
        console.line(format!("Trusted key: {}, {}", plain(&key.name), key.fingerprint));
    }
    if plugins.is_off() {
        console.warn("`COMPONENTOR_PLUGINS` is `off`, so this server runs none of them.");
    }
    for one in plugins.all_inside().await? {
        if !all
            .iter()
            .any(|known| known.slug == one.slug && known.signer == store::US)
        {
            console.line(format!(
                "{} {}: comes with Componentor, and not installed",
                one.slug, one.version
            ));
        }
    }
    for name in plugins.offered_names() {
        if !all.iter().any(|one| one.slug == name) {
            console.line(format!("{name}: in the folder, and not installed"));
        }
    }
    Ok(0)
}

fn hooks_of(version: &store::Version) -> Vec<&'static str> {
    let hooks = version.manifest().map(|manifest| manifest.hooks).unwrap_or_default();
    hooks.keys().map(|hook| hook.name()).collect()
}

/// Install a plugin, or another version of one.
#[command("plugins:install")]
pub async fn install(
    /// The name of one that comes with Componentor, a `.tar.gz`, or the name of a folder in `storage/plugins`.
    plugin: String,
    /// Don't ask. It gets everything that it wants to do.
    #[arg(long)]
    yes: bool,
    /// Say that you trust whoever made it. Needed once for each key, and when a plugin comes from somebody else than before.
    #[arg(long)]
    trust_key: bool,
    plugins: Inject<Plugins>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let plugins: Arc<Plugins> = plugins.into();
    let taken = if let Some(version) = plugins.take_inside(&plugin).await? {
        Ok(version)
    } else if is_slug(&plugin) && !Path::new(&plugin).is_file() {
        Arc::clone(&plugins).take_from_folder(plugin).await?
    } else {
        match std::fs::File::open(PathBuf::from(&plugin)) {
            Ok(file) => Arc::clone(&plugins).take_file(file).await?,
            Err(error) => {
                console.error(format!("`{}` can't be read: {error}", plain(&plugin)));
                return Ok(1);
            }
        }
    };
    match taken {
        Ok(version) => approve(&plugins, version, (yes, trust_key), console).await,
        Err(refused) => {
            console.error(plain(&refused.to_string()));
            Ok(1)
        }
    }
}

/// Update a plugin to the version in `storage/plugins`, or one of ours to the version that comes with Componentor.
#[command("plugins:update")]
pub async fn update(
    /// The plugin's name.
    plugin: String,
    /// Don't ask. It gets everything that it wants to do.
    #[arg(long)]
    yes: bool,
    /// Say that you trust whoever made it. Needed when it comes from somebody else than before.
    #[arg(long)]
    trust_key: bool,
    plugins: Inject<Plugins>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let Some(one) = find(&plugin, console).await? else {
        return Ok(1);
    };
    let plugins: Arc<Plugins> = plugins.into();
    let inside = if one.signer == store::US {
        plugins.take_inside(&plugin).await?
    } else {
        None
    };
    let taken = match inside {
        Some(version) => Ok(version),
        None => Arc::clone(&plugins).take_from_folder(plugin).await?,
    };
    match taken {
        Ok(version) if version == one.version_id && one.status == store::ON => {
            console.success("The site has this version already.");
            Ok(0)
        }
        Ok(version) => approve(&plugins, version, (yes, trust_key), console).await,
        Err(refused) => {
            console.error(plain(&refused.to_string()));
            Ok(1)
        }
    }
}

fn is_older(manifest: &Manifest, used: &store::Version) -> bool {
    used.manifest().is_some_and(|used| manifest.version < used.version)
}

/// What the plugin calls something stands in quotes.
fn in_words(one: &Adds<'_>) -> String {
    match one {
        Adds::Elements(count) => format!("elements for the website builder: {count}"),
        Adds::Types(names) => {
            let names: Vec<_> = names
                .iter()
                .map(|name| format!("`{}`", plain(name.in_language("en"))))
                .collect();
            format!("content types, which it calls {}", names.join(", "))
        }
        Adds::Page(name) => format!(
            "a page in the dashboard, which it calls `{}`",
            plain(name.in_language("en"))
        ),
        Adds::Forms => "forms, and gets what visitors send in them".to_owned(),
        Adds::Call { path, headers } if headers.is_empty() => format!("{path}, where everybody can send something"),
        Adds::Call { path, headers } => {
            format!("{path}, where everybody can send something, and it sees the headers {headers}")
        }
        Adds::Tool { description, changes } => {
            let what = if *changes { "changes something" } else { "only reads" };
            format!("a tool for AI that {what}, which it calls `{}`", plain(description))
        }
        Adds::Resource { path, changes, is_open } => {
            let who = if *is_open { "everybody" } else { "programs" };
            let what = if *changes { "read and change" } else { "read" };
            format!("{path}, where {who} can {what} something of it")
        }
        Adds::Times(count) => format!("things that it does by itself at set times: {count}"),
        Adds::Offers(name) => format!(
            "a hook for other plugins, which it calls `{}`",
            plain(name.in_language("en"))
        ),
        Adds::Answers { plugin, hook } => format!("answers for the plugin `{plugin}` at its hook `{hook}`"),
        Adds::Tells { plugin, what } => format!("tells the plugin `{plugin}` something, at `{what}`"),
        Adds::Hears(name) => format!(
            "something that other plugins can tell it, which it calls `{}`",
            plain(name.in_language("en"))
        ),
        Adds::People => "tables with something about people".to_owned(),
    }
}

/// Show what a version wants, and install it if they agree.
async fn approve(
    plugins: &Plugins,
    id: Uuid,
    (yes, trust_key): (bool, bool),
    console: &mut Console,
) -> laravel::Result<u8> {
    let Some(version) = store::version(id).await? else {
        console.error("It's gone again.");
        return Ok(1);
    };
    let Some(manifest) = version.manifest() else {
        console.error("Its `plugin.json` can't be read.");
        return Ok(1);
    };
    let installed = store::installed().await?;
    let old = installed.iter().find(|one| one.slug == version.slug);
    let used = match old {
        Some(old) => store::version(old.version_id).await?,
        None => None,
    };
    let had = used.as_ref().map(store::Version::granted).unwrap_or_default();
    let had_hooks = used.as_ref().map(hooks_of).unwrap_or_default();
    let new = |is_new: bool| if old.is_some() && is_new { " (new)" } else { "" };
    console.info(format!("{} {}", version.slug, version.version));
    if let Some(used) = used.as_ref().filter(|used| is_older(&manifest, used)) {
        console.warn(format!("This is an older version. The site has {} now.", used.version));
    }
    if let Some(other) = alike(&manifest, &installed).await? {
        let slug = &other.slug;
        console.warn(format!(
            "The site has `{slug}`, which has almost the same name. This is another plugin."
        ));
    }
    if version.signer != store::US
        && let Some(ours) = plugins
            .all_inside()
            .await?
            .iter()
            .find(|ours| are_like(&manifest, ours))
    {
        let slug = &ours.slug;
        console.warn(format!("Componentor comes with `{slug}`. This is another plugin."));
    }
    let wants = &manifest.permissions;
    for permission in wants {
        console.line(format!("  It wants to {permission}{}", new(!had.contains(permission))));
    }
    for hook in hooks_of(&version) {
        console.line(format!(
            "  It wants to be asked at {hook}{}",
            new(!had_hooks.contains(&hook))
        ));
    }
    if wants.is_empty() {
        console.line("  It asks the site for nothing.");
    }
    let used_manifest = used.as_ref().and_then(store::Version::manifest);
    for (one, is_new) in adds(&manifest, used_manifest.as_ref().unwrap_or(&manifest)) {
        console.line(format!("  It adds {}{}", in_words(&one), new(is_new)));
    }
    let mut trusts_key = trust_key;
    if (plugins.takes_our_name(&version, old) || plugins.needs_trust(&version, old).await?) && !trust_key {
        let who = version.key().map_or("nobody".to_owned(), |key| {
            format!("`{}`, {}", key.name(), key.fingerprint())
        });
        console.warn(format!("We didn't make this plugin. It's signed by {who}."));
        if old.is_some_and(|old| old.signer != version.signer) {
            console.warn("The one that this site has under the same name is from somebody else.");
        }
        trusts_key = !yes
            && console
                .confirm("Do you trust them, and are you sure that it's their key?")
                .default(false)
                .await?;
        if !trusts_key {
            console.error("Nothing was changed. Where nobody can answer, add `--trust-key`.");
            return Ok(1);
        }
    }
    if !yes
        && !console
            .confirm("Install it, and let it do this?")
            .default(false)
            .await?
    {
        console.error("Nothing was changed. Where nobody can answer, add `--yes`.");
        return Ok(1);
    }
    let wish = Wish::Install {
        version: id,
        trusts_key,
    };
    go(plugins, wish, console).await
}

/// Turn a plugin on, let it go on after a pause, or bring back one that was removed.
#[command("plugins:on")]
pub async fn on(
    /// The plugin's name.
    plugin: String,
    plugins: Inject<Plugins>,
    console: &mut Console,
) -> laravel::Result<u8> {
    change(&plugins, plugin, Wish::On, console).await
}

/// Turn a plugin off. It keeps everything that it has.
#[command("plugins:off")]
pub async fn off(
    /// The plugin's name.
    plugin: String,
    plugins: Inject<Plugins>,
    console: &mut Console,
) -> laravel::Result<u8> {
    change(&plugins, plugin, Wish::Off, console).await
}

/// Go back to the version of a plugin from before.
#[command("plugins:back")]
pub async fn back(
    /// The plugin's name.
    plugin: String,
    plugins: Inject<Plugins>,
    console: &mut Console,
) -> laravel::Result<u8> {
    change(&plugins, plugin, Wish::Back, console).await
}

/// Remove a plugin. For 30 days, `plugins:on` brings it back.
#[command("plugins:remove")]
pub async fn remove(
    /// The plugin's name.
    plugin: String,
    plugins: Inject<Plugins>,
    console: &mut Console,
) -> laravel::Result<u8> {
    change(&plugins, plugin, Wish::Remove, console).await
}

/// Stop trusting a key. Every plugin that is signed with it is turned off, and keeps everything that it has.
#[command("plugins:distrust")]
pub async fn distrust(
    /// The fingerprint of the key. `plugins` shows them.
    fingerprint: String,
    plugins: Inject<Plugins>,
    console: &mut Console,
) -> laravel::Result<u8> {
    let fingerprint = fingerprint.split_whitespace().collect();
    go(&plugins, Wish::Withdraw(fingerprint), console).await
}

async fn find(slug: &str, console: &mut Console) -> laravel::Result<Option<Installed>> {
    let found = store::installed().await?.into_iter().find(|one| one.slug == slug);
    if found.is_none() {
        console.error(format!(
            "This site has no plugin `{}`. `plugins` lists them.",
            plain(slug)
        ));
    }
    Ok(found)
}

async fn change(
    plugins: &Plugins,
    slug: String,
    wish: fn(String) -> Wish,
    console: &mut Console,
) -> laravel::Result<u8> {
    if find(&slug, console).await?.is_none() {
        return Ok(1);
    }
    go(plugins, wish(slug), console).await
}

async fn go(plugins: &Plugins, wish: Wish, console: &mut Console) -> laravel::Result<u8> {
    match plugins.change(wish, None).await? {
        Ok(done) => {
            console.success(format!(
                "{}: {} {}",
                done.action.as_str().replace('_', " "),
                done.name,
                done.version
            ));
            Ok(0)
        }
        Err(no) => {
            console.error(match no {
                No::WithoutPlugins => {
                    "`COMPONENTOR_PLUGINS` is `off`. Without plugins, they can only be turned off and removed."
                        .to_owned()
                }
                No::Busy => "Another change is under way. Try again in a minute.".to_owned(),
                No::NotNow => "There's nothing to change. `plugins` says how it is now.".to_owned(),
                No::KeyFirst => {
                    "Nobody here trusts the key that it's signed with any more. Install it again to trust the key."
                        .to_owned()
                }
                No::NotAllowed => "It takes an approval first.".to_owned(),
                No::Failed(why) => format!(
                    "It didn't work ({}), and the plugins are as before. {}",
                    why.what,
                    plain(&why.detail)
                ),
            });
            Ok(1)
        }
    }
}

/// Show what the plugins have about a person, one row on each line, or delete it.
#[command("plugins:person")]
pub async fn person(
    /// The person's email address.
    email: String,
    /// Delete all of it.
    #[arg(long)]
    delete: bool,
    console: &mut Console,
) -> laravel::Result<u8> {
    let user = crate::people::list().await?;
    let user = user.into_iter().find(|user| user.email.eq_ignore_ascii_case(&email));
    // Some plugins write down who it is, and some their address.
    let who: Vec<String> = user
        .map(|user| user.id.to_string())
        .into_iter()
        .chain([email])
        .collect();
    if delete {
        console.info(format!("Deleted {} rows.", people::delete(&who).await?));
        return Ok(0);
    }
    let all = people::find(&who).await?;
    if all.is_empty() {
        console.info("The plugins have nothing about this person.");
    }
    for people::About { plugin, table, row } in all {
        let line = serde_json::json!({ "plugin": plugin, "table": table, "row": row });
        console.line(plain(&line.to_string()));
    }
    Ok(0)
}
