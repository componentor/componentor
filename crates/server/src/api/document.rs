//! The documentation of the API, as OpenAPI 3.1. It's made from the list of endpoints that the routes come from
//! too, and the tests check every answer against its schemas.

use componentor_core::page::Elements;
use serde_json::{Map, Value as Json, json};

use super::endpoints::{ENDPOINTS, Endpoint, Method, OnFonts, OnIcons, OnMenus, OnPictures, OnTypes, Operation};
use super::schemas::schemas;
use crate::connections::addresses::{AUTHORIZE, SCOPE, TOKEN};

/// The whole document.
#[must_use]
pub fn document() -> Json {
    let mut paths = Map::new();
    for endpoint in ENDPOINTS {
        let path = paths.entry(endpoint.path).or_insert_with(|| json!({}));
        path[endpoint.method.name()] = describe(endpoint);
    }
    json!({
        "openapi": "3.1.0",
        "info": {
            "title": "Componentor",
            "version": "1",
            "description": "Read and change the content of a site. Everything is JSON, and times are \
                            milliseconds since 1970. Everyone works on one working copy of an entry, and \
                            publishing is a step of its own. A program begins at \
                            `/.well-known/oauth-protected-resource/api/v1`: a person of the site lets it in and \
                            chooses what it may do, and it sends its token as `Authorization: Bearer`. What the \
                            plugins of a site have is under `/plugins/<plugin>/`, and each plugin describes its own.",
        },
        "servers": [{ "url": "/api/v1" }],
        "paths": paths,
        "security": [{ "program": [SCOPE] }],
        "components": {
            "schemas": schemas(&Elements::built_in()),
            "securitySchemes": { "program": {
                "type": "oauth2",
                "description": "With PKCE, and `resource` as the address of this API. A program introduces itself at \
                                `/oauth/register`, or with a document at an address of its own.",
                "flows": { "authorizationCode": {
                    "authorizationUrl": AUTHORIZE, "tokenUrl": TOKEN, "refreshUrl": TOKEN,
                    "scopes": { SCOPE: "What the person has switched on for this program." },
                } },
            } },
        },
    })
}

fn refer(schema: &str) -> Json {
    json!({ "application/json": { "schema": { "$ref": format!("#/components/schemas/{schema}") } } })
}

fn describe(endpoint: &Endpoint) -> Json {
    let mut parameters = Vec::new();
    for (name, about) in [
        ("type", "The name of a content type, such as `post` or `page`."),
        (
            "id",
            match endpoint.operation {
                Operation::Pictures(_) => "The id of the picture.",
                Operation::Menus(_) => "The id of the menu.",
                Operation::Icons(OnIcons::Delete | OnIcons::Uses) => "The id of the set, or of one icon.",
                Operation::Icons(_) => "The id of the set.",
                Operation::Fonts(_) => "The short name of the font, such as `nunito-sans`.",
                _ => "The id of the entry.",
            },
        ),
        ("name", "The name of the copy, such as `960.webp`."),
    ] {
        if endpoint.path.contains(&format!("{{{name}}}")) {
            parameters.push(json!({
                "name": name, "in": "path", "required": true, "description": about, "schema": { "type": "string" },
            }));
        }
    }
    for parameter in endpoint.query {
        let mut schema = json!({ "type": "string" });
        if !parameter.one_of.is_empty() {
            schema["enum"] = json!(parameter.one_of);
        }
        parameters.push(json!({
            "name": parameter.name,
            "in": "query",
            "required": parameter.required,
            "description": parameter.about,
            "schema": schema,
        }));
    }

    let mut responses = Map::new();
    let (status, about) = match endpoint.operation {
        Operation::Create
        | Operation::Types(OnTypes::Create)
        | Operation::Pictures(OnPictures::Upload)
        | Operation::Menus(OnMenus::Create)
        | Operation::Icons(OnIcons::Add)
        | Operation::Fonts(OnFonts::Add) => ("201", "It's made."),
        Operation::Delete
        | Operation::Types(OnTypes::Delete)
        | Operation::Pictures(OnPictures::Delete)
        | Operation::Menus(OnMenus::Delete)
        | Operation::Icons(OnIcons::Delete) => ("204", "It's gone."),
        _ => ("200", "Done."),
    };
    let mut done = json!({ "description": about });
    if let Some(schema) = endpoint.gives {
        done["content"] = refer(schema);
    }
    if endpoint.gives_file {
        done["content"] = json!({ "*/*": { "schema": { "type": "string", "format": "binary" } } });
    }
    let is_picture = matches!(endpoint.operation, Operation::Pictures(_));
    if endpoint.takes_file && is_picture {
        done["content"]["text/event-stream"] = json!({ "schema": { "type": "string" } });
        if endpoint.operation == Operation::Pictures(OnPictures::Upload) {
            let mut known = done.clone();
            known["description"] = "The site has this file already, and this is its picture.".into();
            responses.insert("200".into(), known);
        }
    }
    responses.insert(status.into(), done);
    let mut wrong = |status: &str, about: &str| {
        responses.insert(
            status.into(),
            json!({ "description": about, "content": refer("Error") }),
        );
    };
    wrong(
        "401",
        "Nobody is signed in, or the token doesn't count any more. `www-authenticate` says how to get one.",
    );
    wrong("403", "The caller may not do this. `allowed` says what they may do.");
    wrong("404", "There is no such thing for the caller.");
    wrong("422", "Something that was sent is wrong. `message` says what.");
    wrong(
        "429",
        "The caller has done as much as they may in a while, and nothing was done. `retry-after` says for how many \
         seconds to wait.",
    );
    if endpoint.method != Method::Get {
        wrong(
            "409",
            if endpoint.can_clash {
                "Someone else changed the same since, and `clashes` holds both. Or the version is too far behind \
                 (`read_again`). Nothing was done."
            } else {
                "Others are changing it right now, and nothing was done."
            },
        );
        wrong(
            "415",
            if endpoint.takes_file && !is_picture {
                "What was sent is neither `application/octet-stream` nor a font by its type."
            } else if endpoint.takes_file {
                "What was sent is neither `application/octet-stream` nor a picture by its type."
            } else {
                "What was sent isn't `application/json`. That is needed even with nothing to send."
            },
        );
    }

    if endpoint.takes_file {
        wrong("400", "The file stopped arriving before all of it was here.");
        wrong("413", "The file is too large.");
        if is_picture {
            wrong("503", "The server had no memory for it. It can be tried again.");
            wrong(
                "507",
                "There's no room for more pictures on this site, or on the server's disk right now.",
            );
        } else {
            wrong("507", "There's no room on the server's disk right now.");
        }
    } else if endpoint.method != Method::Get {
        for (status, about) in [
            ("400", "What was sent isn't JSON."),
            ("413", "What was sent is too large."),
        ] {
            responses.insert(
                status.into(),
                json!({ "description": about, "content": refer("Unreadable") }),
            );
        }
    }

    let mut json = json!({
        "operationId": endpoint.name,
        "summary": endpoint.about,
        "parameters": parameters,
        "responses": responses,
    });
    if let Some(schema) = endpoint.takes {
        json["requestBody"] = json!({ "required": true, "content": refer(schema) });
    }
    if endpoint.takes_file {
        let file = json!({ "schema": { "type": "string", "format": "binary" } });
        let content =
            json!({ "application/octet-stream": file, (if is_picture { "image/*" } else { "font/*" }): file });
        json["requestBody"] = json!({ "required": true, "content": content });
    }
    json
}
