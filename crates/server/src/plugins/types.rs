//! The content types that plugins bring (record 0019, Decision 29). Their entries are written as all others. What a plugin
//! keeps about one in its own tables is written in the same transaction, or nothing is.

use componentor_core::changeset::Beside;
use componentor_core::content::Post;
use componentor_core::operations::types::{self, Brought, source_of};
use componentor_core::operations::{Live, Objection};
use componentor_core::schema::{CONTENT, Field, Fields};
use componentor_core::{Error, Timestamp};
use componentor_plugin_host::limits::Purpose;
use componentor_plugin_package::Manifest;
use componentor_plugin_sdk::tables::Changes;
use componentor_plugin_sdk::types::{Live as Shown, Saved, Saving};
use componentor_store_laravel::LaravelStore;
use laravel::db::{self, col};

use super::hooks::short;
use super::set::{How, Set};
use super::tables::{self, Beside as NotWritten};
use super::{Plugins, here};
use crate::api::ServerHost;
use crate::changes::uuid;
use crate::languages::Language;
use crate::people;

/// Make the content types of a plugin that is turned on, or change them to what this version brings. Says why when the site
/// can't have them.
pub(super) async fn bring(slug: &str, manifest: &Manifest) -> laravel::Result<Result<(), String>> {
    let brought = manifest.types.iter().map(|(name, ty)| Brought {
        name: name.clone(),
        label: ty.name.in_language("en").to_owned(),
        hierarchical: ty.hierarchical,
        only_inside: ty.only_inside,
        fields: ty.fields("en"),
    });
    let brought: Vec<_> = brought.collect();
    if brought.is_empty() {
        return Ok(Ok(()));
    }
    let host = laravel::resolve::<ServerHost>().await?;
    match types::bring(&LaravelStore::new(), &*host, slug, &brought).await {
        Err(Error::Invalid(why)) => Ok(Err(why)),
        Err(error) => Err(error.into()),
        Ok(()) => Ok(Ok(())),
    }
}

/// The plugin is gone for good, so what it brought is the site's own.
pub(super) async fn leave(slug: &str) -> laravel::Result<()> {
    let host = laravel::resolve::<ServerHost>().await?;
    Ok(types::leave(&LaravelStore::new(), &*host, slug).await?)
}

/// What people call the entries of a type in this language, if a plugin brings it.
#[must_use]
pub fn name_in(set: &Set, ty: &str, tag: &str) -> Option<String> {
    Some(set.content_type(ty)?.about.name.in_language(tag).to_owned())
}

/// Put what people read of a plugin's own fields in this language. Those that the site has added stay as they are.
pub fn translate(set: &Set, ty: &str, tag: &str, fields: &mut Fields) {
    let Some(ty) = set.content_type(ty) else { return };
    let translated = ty.about.fields(tag);
    for field in &mut fields.0 {
        if let Some(own) = translated
            .0
            .iter()
            .find(|own| own.name == field.name && same_kind(own, field))
        {
            field.clone_from(own);
        }
    }
}

/// While a new version is taken in, a field can be another one than the plugin that this request has says.
fn same_kind(one: &Field, other: &Field) -> bool {
    std::mem::discriminant(&one.ty) == std::mem::discriminant(&other.ty)
}

/// Whether a plugin keeps something about the live entries of this type.
pub(crate) async fn is_kept_beside(post_type: &str) -> laravel::Result<bool> {
    if let Some(ty) = here().await?.content_type(post_type) {
        return Ok(ty.about.saves.is_some());
    }
    // A program without plugins doesn't know them.
    if !laravel::resolve::<Plugins>().await?.is_off() {
        return Ok(false);
    }
    let source: Option<String> = db::table("post_types")
        .filter(col("name").eq(post_type))
        .value("source")
        .await?;
    Ok(source.is_some_and(|source| source.starts_with(&source_of(""))))
}

/// What the plugin keeps about these from now on, or why it says no. One that is off or doesn't answer says no as well: what
/// it has in its tables would be wrong from then on.
pub(crate) async fn beside(live: &Live<'_>) -> laravel::Result<Result<Vec<Beside>, Objection>> {
    let set = here().await?;
    let ty = set.content_type(live.post_type);
    let objection = |why| Objection {
        from: ty.map_or_else(String::new, |ty| ty.plugin.clone()),
        why,
        about: None,
    };
    let Some((ty, function)) = ty.and_then(|ty| Some((ty, ty.about.saves.as_ref()?))) else {
        return Ok(Err(objection(None)));
    };
    let Some(plugin) = set.plugin(&ty.plugin) else {
        return Ok(Err(objection(None)));
    };
    let person = uuid(live.person);
    let language = people::find(person).await?.and_then(|person| person.language);
    let saving = Saving {
        group: live.group.to_string(),
        ty: live.post_type.to_owned(),
        before: live.before.iter().map(shown).collect(),
        after: live.after.iter().map(shown).collect(),
        language: Language::of(language.as_deref(), None).tag().to_owned(),
    };
    let how = How {
        person: Some(person),
        only_reads: true,
        ..How::new(Purpose::Saving)
    };
    let read = |answer| serde_json::from_value::<Saved>(answer).map_err(|error| error.to_string());
    let input = serde_json::to_value(saving)?;
    Ok(match plugin.ask(how, function, &input, read, |_| {}).await {
        Ok(Saved::Keep(changes)) => Ok(vec![Beside {
            of: ty.plugin.clone(),
            changes: serde_json::to_value(changes)?,
        }]),
        Ok(Saved::No(why)) => Err(objection(Some(short(&why)))),
        Err(why) => {
            tracing::warn!(plugin = ty.plugin, %why, "a plugin didn't say what it keeps about an entry");
            Err(objection(None))
        }
    })
}

fn shown(post: &Post) -> Shown {
    let mut fields = post.fields.clone();
    fields.remove(CONTENT);
    Shown {
        id: post.id.to_string(),
        language: post.language.as_str().to_owned(),
        title: post.title.clone(),
        slug: post.slug.clone(),
        parent: post.parent_id.map(|id| id.to_string()),
        published_at: post.published_at.map(Timestamp::unix_millis),
        fields,
    }
}

/// Write what plugins keep about entries, in the transaction that writes those.
pub(crate) async fn write(all: &[Beside]) -> laravel::Result<()> {
    let set = here().await?;
    for Beside { of, changes } in all {
        let silent = |why: &str| {
            tracing::warn!(plugin = of, why, "what a plugin keeps about an entry can't be written");
            Error::Stopped(vec![Objection {
                from: of.clone(),
                why: None,
                about: None,
            }])
        };
        let Some(answers) = set.plugin(of).and_then(|plugin| plugin.answers()) else {
            return Err(silent("it doesn't run any more").into());
        };
        let changes: Changes = serde_json::from_value(changes.clone())?;
        match tables::write_beside(&answers, &changes).await? {
            Ok(()) => {}
            Err(NotWritten::Wrong(why)) => return Err(silent(&why).into()),
            // The rows aren't as the plugin saw them. Everything is worked out again.
            Err(NotWritten::Moved) => {
                return Err(Error::Conflict {
                    kind: "rows of a plugin",
                    id: of.clone(),
                }
                .into());
            }
        }
    }
    Ok(())
}
