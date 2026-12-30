//! Which names a content type can have. Its name is a part of addresses and of what the roles may do, so it can't be one that means
//! something already.

use std::collections::BTreeSet;

use crate::access::roles;
use crate::changeset::conflict;
use crate::content::{all, post_type};
use crate::ports::Storage;
use crate::record::{Kind, Scalar};
use crate::{Error, Filter, Guard, Id, Query, Result, Target, visitors};

pub fn taken(name: &str, what: &str) -> Error {
    Error::Invalid(format!("`{name}` can't be the name of a content type: {what}"))
}

/// Check that a new type can be called `name`. What it gives has to be true as well when the type `id` is written.
pub async fn check<S: Storage>(storage: &S, name: &str, id: Id) -> Result<Guard> {
    let types = all(storage, Query::new(Kind::PostType)).await?;
    let has_name = |name: &str| {
        let built_in = post_type::BUILT_IN.iter().any(|(built_in, ..)| *built_in == name);
        built_in
            || types
                .iter()
                .any(|ty| ty.get("name") == Some(&Scalar::Text(name.into())))
    };
    if has_name(name) {
        return Err(taken(name, "there is one with that name already"));
    }
    if visitors::reserved(storage).await?.contains(name) {
        return Err(taken(name, "the site has something else with it"));
    }
    // A type called `others_post` would give its authors the right to `edit_others_posts`.
    let mut known: BTreeSet<String> = BTreeSet::new();
    for role in roles::list(storage).await? {
        known.extend(role.capabilities);
    }
    for (role, _) in roles::BUILT_IN {
        known.extend(roles::general(role).iter().map(|name| (*name).to_owned()));
    }
    // One that nobody has published yet has no rights of its own, but it will.
    for ty in &types {
        if let Some(Scalar::Text(name)) = ty.get("name") {
            known.extend(roles::for_type(roles::ADMINISTRATOR, name));
        }
    }
    let rights = roles::for_type(roles::ADMINISTRATOR, name);
    if rights.iter().any(|capability| known.contains(capability)) {
        return Err(taken(name, "a right on this site is called the same"));
    }
    if types.len() >= post_type::MOST {
        return Err(Error::Invalid(format!(
            "a site has at most {} content types of its own",
            post_type::MOST
        )));
    }
    no_page(storage, name, id).await
}

/// Check that no page has the address of a type: its entries are at `/name/…`, where that page and those under it are.
pub async fn no_page<S: Storage>(storage: &S, name: &str, id: Id) -> Result<Guard> {
    let page = Query::new(Kind::Post)
        .column_eq("type", Scalar::Text("page".into()))
        .column_eq("slug", Scalar::Text(name.into()))
        .filter(Filter::IsNull(Target::Column("parent_id".into())));
    if !storage.query(&page.clone().limit(1)).await?.records.is_empty() {
        return Err(taken(name, "a page has this address"));
    }
    Ok(Guard::new(page, Vec::new(), conflict(Kind::PostType, id)))
}
