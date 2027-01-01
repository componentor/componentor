//! What is done to one entry with a button on its page. Each works as a plain form.

use componentor_core::Id;
use componentor_core::operations::Version;
use laravel::prelude::*;

use super::super::visit::{Visit, go};
use super::{Desk, build_of, caller, front, list_of, no, page_of, sent, value};
use crate::api::ServerHost;

pub async fn act(
    Params((id, action)): Params<(String, String)>,
    host: Inject<ServerHost>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    let Ok(id) = id.parse::<Id>() else {
        return visit.missing().await;
    };
    let me = caller(person);
    let desk = match Desk::open(&visit, person, host).await? {
        Ok(desk) => desk,
        Err(response) => return Ok(response),
    };
    let content = desk.content();
    let page = page_of(id);
    let sent = sent(&visit.request);
    // Publishing and discarding are about what someone saw.
    let seen = value(&sent, "version").and_then(|version| version.parse::<Version>().ok());
    // A text that is still an example doesn't get to visitors unless somebody has been told. The builder shows them.
    if action == "publish"
        && value(&sent, "anyway").is_none()
        && let Ok(entry) = content.get(&me, id).await
        && entry.page.elements().any(|element| element.example().is_some())
    {
        return go(&format!("{}?publish", build_of(id)));
    }
    if let "unpublish" | "trash" = action.as_str()
        && value(&sent, "sure").is_none()
    {
        let front = front::leaving(&desk, &[id]).await?;
        if !front.is_empty() {
            let asked = front::Asked {
                action: &action,
                to: &format!("{page}/{action}"),
                fields: vec![("sure", "yes")],
                back: &page,
            };
            return front::ask(&visit, front, asked).await;
        }
    }
    if let "front-page" | "front-posts" = action.as_str() {
        let wanted = (action == "front-page").then_some(id);
        if wanted.is_some() && value(&sent, "sure").is_none() {
            let front = front::replacing(&desk, person, id).await?;
            if !front.is_empty() {
                let asked = front::Asked {
                    action: &action,
                    to: &format!("{page}/{action}"),
                    fields: vec![("sure", "yes")],
                    back: &page,
                };
                return front::ask(&visit, front, asked).await;
            }
        }
        return match front::choose(&desk, person, wanted).await {
            Ok(says) => {
                visit.say(says)?;
                go(&page)
            }
            Err(error) => no(&visit, error, &page).await,
        };
    }
    let result = match (action.as_str(), seen) {
        ("publish", Some(seen)) => content.publish(&me, id, seen).await,
        ("discard", Some(seen)) => content.discard(&me, id, seen).await,
        ("unpublish", _) => content.unpublish(&me, id).await,
        ("trash", _) => content.trash(&me, id).await,
        ("restore", _) => content.restore(&me, id).await,
        _ => return visit.missing().await,
    };
    match result {
        Ok(entry) => {
            visit.say(&format!("one-{action}"))?;
            go(&if action == "trash" {
                list_of(&entry.post.post_type)
            } else {
                page
            })
        }
        Err(error) => no(&visit, error, &page).await,
    }
}
