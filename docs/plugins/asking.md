# What your code can *ask the site*

A function can reach nothing by itself. It asks the site, and waits for the answer. The names here are modules of `componentor_plugin_sdk`. All of them give a `Result`, and with `?` your function ends when the site says no.

The examples are built by a test, and each can be tried with [the stand-in](#try-it-without-a-site).

## The time

`now()` is the time in milliseconds since 1970. There is no other clock.

## Settings

```rust,no_run
use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::settings::Settings;

fn read() -> Result<(), Error> {
    let settings = Settings::read()?;
    let hours = settings.number("hours").unwrap_or(24);
    let is_open = settings.is_on("open");
    let greeting = settings.get("greeting").unwrap_or("Hi");
    let has_a_key = settings.has_secret("key");
    Ok(())
}
```

A secret isn't among them. Your code only learns whether somebody has typed it. [Another server](#other-servers) can still get it.

## Tables

`plugin.json` [describes them](plugin-json.md#tables). To get rows:

```rust,no_run
use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::tables::{col, table};
use serde::Deserialize;

#[derive(Deserialize)]
struct Order {
    id: String,
    email: String,
    loaves: i64,
    /// A column that can be empty is an `Option`.
    at: Option<i64>,
}

fn read() -> Result<(), Error> {
    let large: Vec<Order> = table("orders")
        .filter(col("loaves").at_least(10))
        .sort_down("at")
        .limit(50)
        .get()?;
    let one: Option<Order> = table("orders").filter(col("email").is("ann@example.com")).first()?;
    let how_many = table("orders").count()?;
    let loaves = table("orders").filter(col("at").more_than(0)).sum("loaves")?;
    Ok(())
}
```

- **Conditions:** `is`, `is_not`, `less_than`, `at_most`, `more_than`, `at_least`, `is_in`, `begins_with` and `is_empty`. All that you give must be true. An empty value is never the same as something, and never another: use `is_empty`.
- **`limit`** is 20 when you say nothing, and at most 200. `skip` goes on after that many.
- **`with("thing")`** puts the row itself where a column of the kind `row` has its id.
- Capitals and small letters are different, in all databases.

To change them:

```rust,no_run
use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::tables::{Changes, Made, col, table};

fn sell() -> Result<(), Error> {
    let made = Changes::new()
        .update(
            table("breads").filter(col("name").is("rye")).filter(col("left").at_least(1)),
            |set| set.add("left", -1),
        )
        .must_change(1)
        .insert("orders", |row| row.set("email", "ann@example.com").set("loaves", 1))
        .make()?;
    match made {
        Made::All(ids) => { /* done, with the ids of the new rows */ }
        Made::NotSoMany(_) => { /* there was none left, and nothing has changed */ }
        Made::Taken(_) => { /* a column that is `unique` has this value already */ }
    }
    Ok(())
}
```

**All of it happens, or none of it,** also when two people buy the last one in the same moment. At most 200 changes at once.

**Together they change or delete at most 1,000 rows, and have one second.** In many databases the whole site waits while they're made. If it's more, nothing happens and you get an error, so do it in several steps. A column that you look for rows by should have an index. New rows don't count.

A plugin may keep 100 MB, and the owner can allow it more. What stands in an index counts again. When it's full, `make` gives an error, and what is there can still be read and deleted.

## Other servers

`plugin.json` needs the permission `network:` with the host.

```rust,no_run
use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::network::{Request, secret, words};
use serde_json::json;

fn send() -> Result<(), Error> {
    let answer = Request::post("api.example.com", ["v1", "messages"])
        .query("lang", "en")
        .header("authorization", words!["Bearer ", secret("key")])
        .json(&json!({ "text": "Hello" }))
        .send()?;
    match answer {
        Ok(answer) if answer.status == 200 => { /* it's in answer.body */ }
        Ok(answer) => { /* it said something else */ }
        Err(why) => { /* there was no answer. why.may_have_arrived() says whether it can have got it */ }
    }
    Ok(())
}
```

- **You never see the secret.** You write where it goes, and the site puts it in, only for hosts that are in `for` in the setting. When the other server sends it back, you get `***`.
- **The path is a list of its parts,** so nothing that somebody has typed can lead to another address.
- Only HTTPS, and only servers on the internet. An answer is at most 512 KB and has 30 seconds. Nobody follows a redirect: you get `NoAnswer::Redirected`.
- **While a visitor waits, everything together has 2 seconds.** Let an element use what it got again, with `keeps`.

`network::Connection` speaks with the owner's mail server. The plugin for email in `plugins/email` shows how.

## Emails to the owner

`plugin.json` needs the permission `send-email:to`, and `to` is a setting where the owner types their address.

```rust,no_run
use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::emails::{self, Letter};

fn tell() -> Result<(), Error> {
    let goes = emails::send(&Letter {
        to: "to".to_owned(),
        subject: "A new order".to_owned(),
        text: "Ann wants 2 loaves of rye bread.".to_owned(),
    })?;
    Ok(())
}
```

It says `false` when nobody has typed an address, or the site can't send emails. Nothing is sent later then either, so keep in a table what mustn't be lost. A plugin can never write to anybody else, and sends at most 100 emails in an hour.

## What is published

`plugin.json` needs the permission `read-published:post`, or with another type.

```rust,no_run
use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::entries::newest;

fn read() -> Result<(), Error> {
    let list = newest("post").language("nb").limit(5).get()?;
    for entry in &list.entries {
        let (title, address) = (&entry.title, &entry.address);
    }
    // Those that are older than these.
    if let Some(older) = &list.older {
        let more = newest("post").language("nb").limit(5).after(older).get()?;
    }
    Ok(())
}
```

## People and signatures

- `users::all()` has the names, email addresses and roles of the site's users. It needs `read-users`. When a person has set the function off, they must also be allowed to see the users.
- `settings::read_secret("key")` is a secret itself, and needs `read-secret:key`.
- `signatures::is_signed(public_key, text, signature)` says whether a signature is right: ECDSA with P-256 and SHA-256, all in Base64.

## Try it without a site

`testing::Site` answers as a site does, with tables in memory. It says no to the same things, in the same words, and a test of ours asks both the same questions.

```rust
use componentor_plugin_sdk::network::{Request, Response, secret, words};
use componentor_plugin_sdk::testing::Site;

// In your plugin, this is include_str!("../plugin.json").
let manifest = r#"{
    "permissions": ["network:api.example.com"],
    "settings": [{ "key": "key", "kind": "secret", "label": "Key", "for": ["network:api.example.com"] }]
}"#;
let site = Site::new(manifest).secret("key", "abc").server("api.example.com", |request| {
    assert_eq!(request.path, ["weather"]);
    Ok(Response { status: 200, headers: Vec::new(), body: "sun".to_owned() })
});
let weather = || Request::get("api.example.com", ["weather"]).header("key", words![secret("key")]).send();
let answer = site.run(weather).unwrap().unwrap();
assert_eq!(answer.body, "sun");
assert_eq!(site.requests().len(), 1);
```

| Before | |
|---|---|
| `setting`, `secret` | What the owner has chosen and typed |
| `at` | What the clock shows |
| `published`, `users` | What is on the site |
| `server` | What another server answers. One that you say nothing about can't be reached. |
| `without_email` | The site can't send emails |
| `signed` | Whether signatures are right |

| After | |
|---|---|
| `run` | Runs something with this site |
| `wait` | Puts the clock forward |
| `rows`, `letters`, `requests` | What is in a table, and what the plugin has sent |

It doesn't have the limits of time and memory, or mail servers. And it doesn't look at what your function answers. For that, install the plugin in a site.
