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

The owner can choose a page of the site in a setting of the kind `page`. `settings::pages("nb")` says where those are, such as `/vilkar`: the page in this language if there is one, and otherwise in the main language of the site. One that visitors can't open isn't among them.

A secret isn't among them either. Your code only learns whether somebody has typed it. [Another server](#other-servers) can still get it.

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

- **Conditions:** `is`, `is_not`, `less_than`, `at_most`, `more_than`, `at_least`, `is_in`, `begins_with` and `is_empty`. All that you give must be true. An empty value is never the same as something, and never another: use `is_empty`. For an `id` that somebody else gives, such as in an address, use `is_id`: nothing has one that can't be right.
- **`limit`** is 20 when you say nothing, and at most 200. `skip` goes on after that many.
- **`with("thing")`** puts the row itself where a column of the kind `row` has its id.
- Capitals and small letters are different, in all databases.

To count and add up for each day, state or product:

```rust,no_run
use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::tables::{By, table};

fn report() -> Result<(), Error> {
    // A day begins at midnight on a clock that is 60 minutes ahead of the world's.
    for day in table("orders").groups(By::day("at", 60), &["loaves"])? {
        let (when, orders, loaves) = (day.by, day.count, day.sums[0]);
    }
    // Who has bought the most comes first.
    let best = table("orders").limit(10).highest(By::same("email"), &["loaves"])?;
    Ok(())
}
```

A day without rows isn't there. There can be 200 groups, and 10 columns to add up.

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

A plugin may keep 100 MB, and the owner can allow it more. What stands in an index counts again. The site tells the owner when four fifths of it are used. When it's full, `make` gives an error, and what is there can still be read and deleted.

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

It says `false` when nobody has typed an address, or the site can't send emails. Nothing is sent later then either, so keep in a table what mustn't be lost. It sends at most 100 of them in an hour.

## Emails to people

`plugin.json` needs the permission `email-people:orders`, and a column in the table `orders` that is marked with `person`.

```rust,no_run
use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::emails::{self, ToPerson};

fn confirm(order: &str) -> Result<(), Error> {
    let goes = emails::send_to(&ToPerson {
        table: "orders".to_owned(),
        row: order.to_owned(),
        column: "email".to_owned(),
        subject: "Your order".to_owned(),
        text: "We have your order. It's ready tomorrow.".to_owned(),
    })?;
    Ok(())
}
```

You say which row it's about, and the site finds the address in it. It says `false` as above, and when there is no address in the row. A plugin sends at most 1,000 of these in an hour, and 20 to the same address.

**Only write to people about what they have asked for.** Anybody can type the address of somebody else in a form, so don't put what a visitor has written in an email to an address that nobody has confirmed.

## Tell other systems

Webhooks go to the addresses that the owner types in a setting. `plugin.json` needs the permission `webhook:tell`, where `tell` is a setting of the kind `text`.

```rust,no_run
use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::webhooks::Message;
use serde_json::json;

fn tell(order: &str) -> Result<(), Error> {
    let body = json!({ "id": order, "loaves": 2 });
    for sent in Message::new("tell", "order.created", order, body).signed_with("tell_key").send()? {
        if !sent.has_arrived() { /* keep sent.address in a table, and try again at a set time */ }
    }
    Ok(())
}
```

- **There can be 10 addresses,** with spaces between them. The site sends to them with `POST` over HTTPS, and never to servers in its own network.
- **The headers** are `x-webhook-topic`, `x-webhook-id` and, when somebody has typed the secret, `x-webhook-signature`: HMAC with SHA-256 of the body, in Base64. `tell_key` is a setting of the kind `secret`, with `"for": ["webhook:tell"]`.
- **You only get the status,** and not what the other end says.
- **Use the same id when you send it again.** Then whoever gets it does nothing twice.

## Plugins that work together

A plugin can ask others, such as a shop that asks which ways there are to pay. It says so in `offers` in `plugin.json`, and others answer in their `hooks`: `"shop:payment_methods": { "function": "methods" }`.

```rust,no_run
use componentor_plugin_sdk::{Error, offers};
use serde_json::json;

fn ways() -> Result<(), Error> {
    for one in offers::ask_all("payment_methods", &json!({ "country": "NO" }))? {
        match one.said {
            Ok(methods) => { /* what one.plugin answers. Check it. */ }
            Err(why) => { /* it has failed, and the others haven't */ }
        }
    }
    // Only the one that somebody has chosen.
    let paid = offers::ask_one("payment_methods", "cards", &json!({ "order": "7" }))?;
    Ok(())
}
```

- **Others get only what you give them.** They have their own permissions, and see nothing in your tables.
- **All are asked at once,** within the time that your function has.
- **Whoever is asked can't ask others in turn** or write entries, and can only read when you can only read.
- **It goes the other way too.** With `hears` in your `plugin.json`, others can tell you something, such as that somebody has paid: `"hears": { "payment": { "name": "Payments", "function": "paid" } }`. They have `"tells": ["shop:payment"]`, and call `offers::tell("shop:payment", &about)`. Your function gets `offers::Told`, and `by` in it is the plugin that tells it. The site says that, so nobody can say that they're another one.
- **Say in your documentation** what you give and what you want back. When that changes, offer a new hook, so that older plugins still work.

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

## Entries that your plugin writes

`plugin.json` needs the permission `write-entries:product`, or with another type. Also for [a type that the plugin brings](content-types.md).

```rust,no_run
use componentor_plugin_sdk::Error;
use componentor_plugin_sdk::entries::{self, New, Wanted, edit};

fn write(id: &str) -> Result<(), Error> {
    let products = entries::of("product");
    // As it's written now, also when nobody has published it.
    let bread = products.get(id)?;
    let bread = products.edit(&bread, vec![edit::title("Rye bread"), edit::field("price", 4900)])?;
    products.publish(&bread)?;
    products.create(New { title: "Wheat bread".into(), ..New::default() })?;
    let some = products.find(Wanted { search: Some("bread".into()), ..Wanted::default() })?;
    Ok(())
}
```

- **Only while somebody uses the plugin:** on one of its pages, beside an entry, over the API or with an AI tool. In a hook, an element or a form for visitors, the site says no.
- **It can do no more than that person may.** When an AI has set it off, the rules for AI tools hold too.
- **Ask before you change your own tables for an entry.** `bread.may("publish")` says what that person may do with it, in the words of the API's `allowed`. The site checks what you do with entries, but it can't know that a number in your table belongs to one. What visitors see at once should take the right to publish.
- **Everything is in the history,** where it says that the person did it with your plugin. They can undo it.
- **An error is a sentence for people,** such as why another plugin doesn't want it published. Show it as it is.

## People and signatures

- `users::all()` has the names, email addresses and roles of the site's users. It needs `read-users`. When a person has set the function off, they must also be allowed to see the users.
- `settings::read_secret("key")` is a secret itself, and needs `read-secret:key`.
- `signatures::is_signed(public_key, text, signature)` says whether a signature is right: ECDSA with P-256 and SHA-256, all in Base64.
- `signatures::is_signed_with("signing_key", text, signature)` is for a secret that both know: HMAC with SHA-256, in hexadecimal. `signing_key` is a setting of the kind `secret` with `"checks": true`. The site checks it, and you never see the secret.
- `site()` says what the site is called, where it is and its main language, such as for a link in an email.
- `random()` gives 64 letters and digits that nobody can guess, such as for an address that only one visitor may have.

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
| `published`, `users`, `with_entries` | What is on the site |
| `server` | What another server answers. One that you say nothing about can't be reached. |
| `without_email` | The site can't send emails |
| `others`, `hears` | What other plugins answer at your hooks, and what one says when you tell it something |
| `signed` | Whether signatures are right |

| After | |
|---|---|
| `run` | Runs something with this site |
| `wait` | Puts the clock forward |
| `try_examples(call_by_name)` | Tries every function with its `example`, as a site does before it installs the plugin. `plugin!` makes `call_by_name`. |
| `rows`, `entries`, `letters`, `letters_to`, `requests`, `told` | What is in a table, what is written, and what the plugin has sent: to the owner, to people, to other servers and as webhooks |

It doesn't have the limits of time and memory, or mail servers. And it doesn't look at what your function answers. For that, install the plugin in a site.
