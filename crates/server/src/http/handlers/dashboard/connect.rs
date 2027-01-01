//! Someone comes from an AI tool that wants to work with the site, and decides if it may, and what (record 0006,
//! Decision 11).
//!
//! What a tool says about itself is shown as its own words. The address that people are sent back to is what
//! counts, because whoever has it gets the connection.

use componentor_accounts::rate_limits::TooMany;
use componentor_core::access::roles::MANAGE_OPTIONS;
use componentor_core::access::{Permissions, UPLOAD, design};
use fluent_bundle::FluentArgs;
use laravel::prelude::*;
use laravel::str::Uuid;

use super::visit::{HOME, Visit, confirm_first, go};
use crate::connections::addresses::{Door, Site};
use crate::connections::clients::{Client, Kind, Unknown, find};
use crate::connections::documents::Documents;
use crate::connections::requests::{self, Asked, Checked, Wrong};
use crate::connections::{self, Agreed, Agreement, redirects};
use crate::people::Person;
use crate::site;

pub fn routes(route: &mut Router) {
    route.get("/dashboard/connect/{id}", show);
    route.post("/dashboard/connect/{id}", decide);
}

pub fn page_of(id: Uuid) -> String {
    format!("/dashboard/connect/{id}")
}

/// Everything that is known about a request to connect.
struct Open {
    site: Site,
    asked: Asked,
    client: Client,
    checked: Checked,
}

/// Say what is wrong, for someone who can't do anything about it here.
pub async fn problem(session: Session, request: Request, text: &str) -> laravel::Result<Response> {
    wrong(&Visit::begin(session, request).await?, text, None).await
}

pub async fn slow_down(session: Session, request: Request, too_many: TooMany) -> laravel::Result<Response> {
    Visit::begin(session, request).await?.slow_down(too_many).await
}

/// `back` is where the tool learns about it, and the name of that site. Nobody is sent there by themselves: a
/// stranger could use that to lead people from this site to theirs.
async fn wrong(visit: &Visit, text: &str, back: Option<(&str, &str)>) -> laravel::Result<Response> {
    let text = visit.text(text)?;
    let page = visit.page("connect-problem", data! { text, back }).await?;
    Ok(page.with_status(StatusCode::BAD_REQUEST))
}

/// The request that this browser brought, if all of it is right. Otherwise the page that says what isn't.
async fn open(
    visit: &Visit,
    person: &Person,
    id: Uuid,
    documents: &dyn Documents,
) -> laravel::Result<Result<Open, Response>> {
    let Some(site) = Site::current() else {
        return Ok(Err(wrong(visit, "join-no-https", None).await?));
    };
    let Some(asked) = requests::get(&visit.session, id) else {
        return Ok(Err(wrong(visit, "join-over", None).await?));
    };
    let client = match find(person.id, asked.client_id(), documents).await? {
        Ok(client) => client,
        Err(Unknown::TooMany(too_many)) => return Ok(Err(visit.slow_down(too_many).await?)),
        Err(Unknown::NotRegistered) => return Ok(Err(wrong(visit, "join-not-registered", None).await?)),
        Err(Unknown::NoDocument) => return Ok(Err(wrong(visit, "join-no-document", None).await?)),
    };
    match asked.check(&site, &client) {
        Ok(checked) => Ok(Ok(Open {
            site,
            asked,
            client,
            checked,
        })),
        Err(Wrong::NoWayBack) => Ok(Err(wrong(visit, "join-no-way-back", None).await?)),
        Err(Wrong::Tell(code, says)) => {
            let answer = [("error", code), ("error_description", says)];
            let there = asked.answer(&site, &answer);
            let host = redirects::host(asked.redirect_uri());
            let back = there.as_deref().map(|there| (host.as_str(), there));
            let text = if code == "invalid_target" {
                "join-other-site"
            } else {
                "join-wrong"
            };
            Ok(Err(wrong(visit, text, back).await?))
        }
    }
}

/// Which rights a person can give at all, for this. The core has the last word at each call.
pub async fn can_give(person: &Person, door: Door) -> laravel::Result<Permissions> {
    Ok(Permissions {
        read: true,
        write: true,
        trash: true,
        types: person.access.has(MANAGE_OPTIONS),
        upload: person.access.has(UPLOAD),
        templates: person.access.has(design::CHANGE),
        css: person.access.has(design::CHANGE),
        plugins: door == Door::Api,
        publish: site::ai_may_publish().await?,
    })
}

async fn show(
    Params(id): Params<Uuid>,
    documents: Inject<dyn Documents>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let Open { client, checked, .. } = match open(&visit, person, id, &*documents).await? {
        Ok(open) => open,
        Err(response) => return Ok(response),
    };
    if !visit.is_fresh().await? {
        return confirm_first(&page_of(id));
    }
    let to = checked.redirect_uri.as_str();
    let data = data! {
        id, email => person.email,
        name => client.name, tool => client.tool(to), pretends => client.pretends(to),
        vouched_by => client.vouched_by(), registered => client.kind == Kind::Registered,
        host => redirects::host(to), this_computer => redirects::leads_to_this_computer(to),
        rights => switches(Permissions::default()), can => switches(can_give(person, checked.door).await?), for_api => checked.door == Door::Api,
        may_change_site => person.access.has(MANAGE_OPTIONS),
    };
    visit.page("connect", data).await
}

/// As the templates know them.
pub fn switches(may: Permissions) -> impl serde::Serialize {
    data! {
        read => may.read, write => may.write, trash => may.trash, types => may.types, upload => may.upload,
        templates => may.templates, css => may.css, plugins => may.plugins, publish => may.publish,
    }
}

#[derive(Debug)]
#[laravel::input]
pub struct Rights {
    read: Option<String>,
    write: Option<String>,
    trash: Option<String>,
    types: Option<String>,
    upload: Option<String>,
    templates: Option<String>,
    css: Option<String>,
    plugins: Option<String>,
    publish: Option<String>,
    answer: Option<String>,
}

impl Rights {
    /// What was switched on, of what the person can give.
    pub const fn given(&self, can: Permissions) -> Permissions {
        Permissions {
            read: self.read.is_some() && can.read,
            write: self.write.is_some() && can.write,
            trash: self.trash.is_some() && can.trash,
            types: self.types.is_some() && can.types,
            upload: self.upload.is_some() && can.upload,
            templates: self.templates.is_some() && can.templates,
            css: self.css.is_some() && can.css,
            plugins: self.plugins.is_some() && can.plugins,
            publish: self.publish.is_some() && can.publish,
        }
    }
}

async fn decide(
    Params(id): Params<Uuid>,
    documents: Inject<dyn Documents>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let Open {
        site,
        asked,
        client,
        checked,
    } = match open(&visit, person, id, &*documents).await? {
        Ok(open) => open,
        Err(response) => return Ok(response),
    };
    let form: Rights = visit.request.parse()?;
    let back = |answer: &[(&str, &str)]| match asked.answer(&site, answer) {
        Some(there) => go(&there),
        None => go(HOME),
    };
    if form.answer.as_deref() != Some("allow") {
        requests::forget(&visit.session, id);
        return back(&[("error", "access_denied")]);
    }
    if !visit.is_fresh().await? {
        return confirm_first(&page_of(id));
    }
    let agreement = Agreement {
        client: &client,
        redirect_uri: &checked.redirect_uri,
        code_challenge: &checked.code_challenge,
        may: form.given(can_give(person, checked.door).await?),
        door: checked.door,
    };
    match connections::agree(visit.by(person.id), agreement).await? {
        Agreed::Done(code) => {
            requests::forget(&visit.session, id);
            back(&[("code", &code)])
        }
        Agreed::TooMany => {
            let most = FluentArgs::from_iter([("most", connections::limits::MOST_CONNECTIONS)]);
            visit.warn_with(visit.text_with("connections-full", &most)?);
            go(super::settings::CONNECTIONS)
        }
        Agreed::Gone => wrong(&visit, "join-over", None).await,
    }
}
