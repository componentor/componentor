//! What the tools for content types do (record 0015, decisions 45 and 46). They work on the draft that people see too, and only a
//! person publishes it.

use componentor_core::access::Caller;
use componentor_core::operations::types::{TypeChanged, TypeDetails, TypeEdit};
use componentor_core::operations::{Content, Types};
use componentor_core::{Error, Id};
use serde_json::{Value as Json, json};

use super::tools::Arguments;
use super::using::Using;
use crate::api::pointing::{self, Sent};
use crate::api::{ServerHost, types as api};
use crate::connections::addresses::Site;
use crate::limits::Counted;

const DRAFT: &str = "Entries have what is in `live` until a person publishes the draft, at `edit_at`. You can't. Tell the person, \
                     with what `effects` says that it takes away.";

pub(super) struct Maker<'a> {
    pub host: &'a ServerHost,
    pub storage: &'a Counted,
    pub site: &'a Site,
    pub using: &'a Using<'a>,
}

impl Maker<'_> {
    fn types(&self) -> Types<'_, Counted, ServerHost> {
        Types::new(self.storage, self.host)
    }

    const fn caller(&self) -> &Caller {
        &self.using.caller
    }

    pub async fn get(&self, arguments: &Arguments) -> laravel::Result<Json> {
        let Some(name) = arguments.text("name")? else {
            return Ok(api::listed(&self.types().list(self.caller()).await?));
        };
        let details = self.types().get(self.caller(), name).await?;
        self.whole(&details, details.to_json()).await
    }

    pub async fn change(&self, arguments: &Arguments) -> laravel::Result<Json> {
        let edits = match arguments.all().get("edits") {
            None | Some(Json::Null) => Vec::new(),
            Some(edits) => TypeEdit::list_from_json(edits)?,
        };
        let changed = match (arguments.text("name")?, arguments.text("label")?) {
            (Some(name), None) => self.types().change(self.caller(), name, &edits).await?,
            (None, Some(label)) => self.types().begin(self.caller(), label, &edits).await?,
            _ => {
                let says = "send `name` to change a content type, or `label` to begin a new one. `set_type` changes the label of \
                            one that is there";
                return Err(Error::Invalid(says.into()).into());
            }
        };
        self.changed(&changed).await
    }

    /// What was done to the type called `name`.
    pub async fn history(&self, name: &str) -> laravel::Result<Json> {
        let changes = self.types().history(self.caller(), name).await?;
        let changes = changes.iter().map(|change| {
            let mut json = change.to_json();
            json["yours"] = self.using.did(&change.by).into();
            json
        });
        Ok(json!({ "changes": changes.collect::<Json>() }))
    }

    pub async fn undo(&self, name: &str, change: Id, sitting: bool) -> laravel::Result<Json> {
        if sitting {
            let says = "`sitting` is only for entries. Undo the changes of a content type one by one, the newest first";
            return Err(Error::Invalid(says.into()).into());
        }
        self.changed(&self.types().undo(self.caller(), name, change).await?)
            .await
    }

    async fn changed(&self, changed: &TypeChanged) -> laravel::Result<Json> {
        self.whole(&changed.details, changed.to_json()).await
    }

    async fn whole(&self, details: &TypeDetails, mut json: Json) -> laravel::Result<Json> {
        json["edit_at"] = self.site.address(&format!("/dashboard/types/{}", details.name)).into();
        if details.has_changes {
            let effects = self.types().effects(self.caller(), &details.name).await?;
            json["effects"] = api::effects(&effects)["effects"].take();
            json["note"] = DRAFT.into();
        }
        Ok(json)
    }
}

/// What a field can point at.
pub(super) async fn find_for_field(
    content: &Content<'_, Counted, ServerHost>,
    caller: &Caller,
    arguments: &Arguments,
) -> laravel::Result<Json> {
    let owned = |name| arguments.text(name).map(|text| text.map(str::to_owned));
    let sent = Sent {
        to: owned("to")?.unwrap_or_default(),
        only: arguments.texts("only")?.unwrap_or_default(),
        language: owned("language")?,
        search: owned("search")?,
        limit: arguments.limit()?.map(|limit| limit.to_string()),
        ids: arguments.texts("ids")?,
    };
    Ok(pointing::find(content, caller, &sent).await?)
}
