//! What plugins do with entries that aren't published, or that they write (record 0019, Decision 29). Three limits hold at once:
//! the types that an administrator has let the plugin write, what the person who uses it may do, and that somebody uses it now.
//! What an AI has set off is done by the rules for AI tools.

use componentor_core::access::{Action, Caller, Through};
use componentor_core::operations::{Content, EntryEdit, EntryView, Find, NewEntry};
use componentor_core::ports::Storage;
use componentor_core::{Error, Id};
use componentor_plugin_package::Permission;
use componentor_plugin_sdk::entries::{Found, Wanted, Work, Written};
use serde_json::Value;

use super::questions::Answers;
use crate::api::{ServerHost, describe, log};
use crate::limits::Counted;

/// The longest name that the history remembers.
const LONGEST: usize = 64;

pub(super) async fn answer(call: &Answers, ty: String, work: Work) -> laravel::Result<Result<Value, String>> {
    if let Err(no) = call.check(&Permission::WriteEntries(ty.clone())) {
        return Ok(Err(no));
    }
    if call.is_a_try {
        return Ok(Ok(made_up(ty, &work)?));
    }
    let Some(caller) = &call.caller else {
        return Ok(Err(
            "nobody uses the plugin now, and it can only do this while somebody does".to_owned(),
        ));
    };
    let caller = match &caller.through {
        Through::Ai(_) => caller.clone(),
        _ => Caller {
            user: caller.user,
            through: Through::Plugin {
                slug: call.manifest.slug.clone(),
                name: call.manifest.name.in_language("en").chars().take(LONGEST).collect(),
            },
        },
    };
    let host = laravel::resolve::<ServerHost>().await?;
    let storage = Counted::new();
    match perform(&Content::new(&storage, &*host), &caller, &ty, work).await {
        Ok(answer) => Ok(Ok(answer)),
        Err(error) => {
            log("a plugin", &error).await;
            let (_, said) = describe(&error);
            Ok(Err(said["message"].as_str().unwrap_or_default().to_owned()))
        }
    }
}

/// During a try there is nobody, and nothing is written.
fn made_up(ty: String, work: &Work) -> laravel::Result<Value> {
    Ok(match work {
        Work::Find(_) => serde_json::to_value(Found::default())?,
        _ => serde_json::to_value(Written {
            id: "0".to_owned(),
            group: "0".to_owned(),
            ty,
            language: "en".to_owned(),
            status: "draft".to_owned(),
            allowed: names(&Action::ALL),
            ..Written::default()
        })?,
    })
}

async fn perform<S: Storage>(
    content: &Content<'_, S, ServerHost>,
    caller: &Caller,
    ty: &str,
    work: Work,
) -> Result<Value, Error> {
    let shown = |entry: &EntryView| to_json(&written(entry));
    // One of another type isn't there for it.
    let get = async |id: &str| -> Result<EntryView, Error> {
        let id = id.parse().map_err(|_| Error::NotFound)?;
        let entry = content.get(caller, id).await?;
        if entry.post.post_type == ty {
            Ok(entry)
        } else {
            Err(Error::NotFound)
        }
    };
    let id_of = async |id: &str| -> Result<Id, Error> { Ok(get(id).await?.id) };
    match work {
        Work::Find(wanted) => find(content, caller, ty, wanted).await,
        Work::Get(id) => shown(&get(&id).await?),
        Work::Create(new) => {
            let new = NewEntry::from_json(ty, &to_json(&new)?)?;
            shown(&content.create(caller, &new).await?)
        }
        Work::Edit(id, version, edits) => {
            let edits = EntryEdit::list_from_json(&Value::Array(edits))?;
            let edited = content.edit(caller, id_of(&id).await?, version.parse()?, &edits);
            shown(&edited.await?.entry)
        }
        Work::Publish(id, version) => shown(&content.publish(caller, id_of(&id).await?, version.parse()?).await?),
        Work::Unpublish(id) => shown(&content.unpublish(caller, id_of(&id).await?).await?),
        Work::Trash(id) => shown(&content.trash(caller, id_of(&id).await?).await?),
    }
}

async fn find<S: Storage>(
    content: &Content<'_, S, ServerHost>,
    caller: &Caller,
    ty: &str,
    wanted: Wanted,
) -> Result<Value, Error> {
    let find = Find {
        post_type: ty.to_owned(),
        status: wanted.status.map(|status| status.parse()).transpose()?,
        language: wanted.language.map(|tag| tag.parse()).transpose()?,
        search: wanted.search,
        limit: wanted.limit,
        after: wanted.after,
        ..Find::default()
    };
    let found = content.list(caller, &find).await?;
    let entries = found.entries.iter().map(|entry| Written {
        id: entry.id.to_string(),
        version: entry.version.to_string(),
        title: entry.title.clone(),
        slug: entry.slug.clone(),
        has_changes: entry.unpublished_changes,
        ..of_post(&entry.post)
    });
    to_json(&Found {
        entries: entries.collect(),
        next: found.next,
    })
}

fn of_post(post: &componentor_core::content::Post) -> Written {
    Written {
        group: post.translation_group.to_string(),
        ty: post.post_type.clone(),
        language: post.language.as_str().to_owned(),
        status: post.status.as_str().to_owned(),
        parent: post.parent_id.map(|id| id.to_string()),
        published_at: post.published_at.map(|at| at.unix_millis()),
        ..Written::default()
    }
}

fn written(entry: &EntryView) -> Written {
    Written {
        id: entry.id.to_string(),
        version: entry.version.to_string(),
        title: entry.title.clone(),
        slug: entry.slug.clone(),
        parent: entry.parent.map(|id| id.to_string()),
        has_changes: entry.unpublished_changes,
        fields: entry.fields.clone(),
        allowed: names(&entry.allowed),
        ..of_post(&entry.post)
    }
}

fn names(actions: &[Action]) -> Vec<String> {
    actions.iter().map(|action| action.as_str().to_owned()).collect()
}

fn to_json(value: &impl serde::Serialize) -> Result<Value, Error> {
    serde_json::to_value(value).map_err(|error| Error::Invalid(error.to_string()))
}
