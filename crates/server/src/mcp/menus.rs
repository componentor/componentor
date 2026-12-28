//! What the tools for menus do (record 0013, Decision 23). A menu's version is text here, as an entry's is, so that
//! `publish_content` takes both.

use componentor_accounts::session::now;
use componentor_core::access::Caller;
use componentor_core::operations::Menus;
use componentor_core::operations::menus::{MenuDetails, MenuEdit, MenuView, NewMenu};
use componentor_core::{Error, Id};
use serde_json::{Value as Json, json};

use super::tools::{Arguments, own};
use crate::api::{ServerHost, menus as api};
use crate::changes;
use crate::connections::Connection;
use crate::limits::Counted;
use crate::people::links::{self, About, Purpose};

const DRAFT: &str = "It's a draft. Visitors see it when it's published with publish_content and has a place in \
                     `shown_in`, from place_menu.";

pub(super) struct Board<'a> {
    pub host: &'a ServerHost,
    pub storage: &'a Counted,
    pub connection: &'a Connection,
}

fn with_text(mut json: Json) -> Json {
    json["version"] = json["version"].to_string().into();
    json
}

fn whole(menu: &MenuDetails) -> Json {
    let mut json = with_text(menu.to_json());
    if menu.view.menu.has_changes() || !menu.view.menu.is_live() || menu.view.shown_in.is_empty() {
        json["note"] = DRAFT.into();
    }
    json
}

/// What is `None` is about something else than a menu that the tool may see.
type Maybe = laravel::Result<Option<Json>>;

impl Board<'_> {
    fn menus(&self) -> Menus<'_, Counted, ServerHost> {
        Menus::new(self.storage, self.host)
    }

    fn caller(&self) -> Caller {
        self.connection.caller()
    }

    async fn is_a_menu(&self, id: Id) -> laravel::Result<bool> {
        match self.menus().get(&self.caller(), id).await {
            Ok(_) => Ok(true),
            Err(Error::NotFound | Error::Refused(_)) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }

    pub async fn get(&self, arguments: &Arguments) -> laravel::Result<Json> {
        let (menus, caller) = (self.menus(), self.caller());
        if arguments.text("id")?.is_some() {
            return Ok(whole(&menus.get(&caller, arguments.menu()?).await?));
        }
        let mut json = api::places(&menus.locations(&caller).await?);
        let all = menus.list(&caller, false).await?;
        json["menus"] = all.iter().map(MenuView::to_json).map(with_text).collect();
        Ok(json)
    }

    pub async fn save(&self, arguments: &Arguments) -> laravel::Result<Json> {
        let (menus, caller) = (self.menus(), self.caller());
        let mut sent = arguments.all().clone();
        let saved = if sent.remove("id").is_some_and(|id| !id.is_null()) {
            if sent.contains_key("from_pages") {
                return Err(Error::Invalid("`from_pages` is only for a new menu".into()).into());
            }
            sent.insert("version".into(), arguments.menu_version()?.into());
            let (seen, edit) = MenuEdit::from_json(&sent.into())?;
            menus.change(&caller, arguments.menu()?, seen, &edit).await?
        } else {
            menus.create(&caller, &NewMenu::from_json(&sent.into())?).await?
        };
        Ok(whole(&saved))
    }

    pub async fn place(&self, arguments: &Arguments) -> laravel::Result<Json> {
        let (location, language, shows) = api::placing(arguments.all())?;
        let placed = self
            .menus()
            .place(&self.caller(), &location, language.as_ref(), shows)
            .await?;
        Ok(api::places(&placed))
    }

    pub async fn publish(&self, id: Id, arguments: &Arguments) -> Maybe {
        if !self.is_a_menu(id).await? {
            return Ok(None);
        }
        let seen = arguments.menu_version()?;
        Ok(Some(whole(&self.menus().publish(&self.caller(), id, seen).await?)))
    }

    pub async fn trash(&self, id: Id) -> Maybe {
        if !self.is_a_menu(id).await? {
            return Ok(None);
        }
        Ok(Some(with_text(self.menus().trash(&self.caller(), id).await?.to_json())))
    }

    pub async fn preview(&self, id: Id) -> Maybe {
        if !self.is_a_menu(id).await? {
            return Ok(None);
        }
        let menu = self.menus().preview(&self.caller(), id).await?;
        let mut json = preview_link(self.connection, id).await?;
        json["title"] = menu.view.menu.name.into();
        Ok(Some(json))
    }

    pub async fn history(&self, id: Id) -> Maybe {
        if !self.is_a_menu(id).await? {
            return Ok(None);
        }
        let changes = self.menus().history(&self.caller(), id).await?;
        let changes = changes.iter().map(|change| {
            let mut json = change.to_json();
            json["yours"] = own(&change.by, self.connection).into();
            json
        });
        Ok(Some(json!({ "changes": changes.collect::<Json>() })))
    }

    pub async fn undo(&self, id: Id, change: Id, sitting: bool) -> Maybe {
        if !self.is_a_menu(id).await? {
            return Ok(None);
        }
        if sitting {
            let says = "`sitting` is only for entries. Undo the changes of a menu one by one, the newest first";
            return Err(Error::Invalid(says.into()).into());
        }
        Ok(Some(whole(&self.menus().undo(&self.caller(), id, change).await?)))
    }

    /// The places, for whoever may see menus.
    pub async fn places(&self) -> Maybe {
        match self.menus().locations(&self.caller()).await {
            Ok(places) => Ok(Some(places.iter().map(|place| place.location.name).collect())),
            Err(Error::Refused(_)) => Ok(None),
            Err(error) => Err(error.into()),
        }
    }
}

/// A link that shows the draft of an entry or a menu.
pub(super) async fn preview_link(connection: &Connection, id: Id) -> laravel::Result<Json> {
    let about = About {
        person: Some(connection.person_id),
        entry: Some(changes::uuid(id)),
        connection: Some(connection.id),
        ..About::default()
    };
    let (_, link) = links::make(Purpose::Preview, about).await?;
    Ok(json!({ "link": link, "works_until": (now() + Purpose::Preview.lasts()).to_string() }))
}
