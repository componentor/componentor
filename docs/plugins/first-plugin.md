# Make your *first plugin*

You make a plugin for a bakery, a café or a shop: the people who work there write what is fresh, and a page shows it. After a day it's gone from the page by itself. It has everything that most plugins have: a page in the dashboard, a table where it keeps things, and an element for the website builder.

It takes an afternoon. You need to have programmed a little before. If you haven't used Rust, copy what is here, and read [the first chapters of its book](https://doc.rust-lang.org/book/) some other day.

A test in Componentor's own repository follows this page word for word, so everything in it works.

## 1. Get ready

**A site to try it in.** [Install Componentor](../guide/install.md) on your own computer, and [set up your site](../guide/first-page.md). Leave it running.

**Rust.** Get it from [rustup.rs](https://rustup.rs). If you have it already, update it:

```sh
rustup update stable
```

**The tool for plugins.** It takes some minutes to build:

```sh
cargo install --locked --git https://github.com/componentor/componentor componentor-plugin-kit
```

## 2. Make a plugin that works

Open a terminal in the folder where you keep your projects:

```sh
componentor-plugin new fresh-today
cd fresh-today
```

You have a folder with a small plugin that says hello:

| File | What it is |
|---|---|
| `plugin.json` | What the plugin is, what it brings and what it wants to do |
| `src/lib.rs` | Its code |
| `elements/hello/` | An element for pages: its settings, HTML, look and texts |
| `Cargo.toml`, `rust-toolchain.toml` | What Rust needs to know |

Make the file that a site installs:

```sh
componentor-plugin pack
```

The first time, you also get a key. The plugin is signed with it, so that a site knows that the next version is from you too. The tool says where the key is. Keep a copy of it somewhere safe.

## 3. See it on your site

1. Open <http://localhost:8000/dashboard/plugins>.
2. Under **Add a plugin**, choose `fresh-today-1.0.0.tar.gz` from the folder, and then **See what it wants to do**.
3. The site says that it doesn't know who made the plugin, and shows the fingerprint of the key. It's the one that the tool showed you. Say that you trust it, and install the plugin.
4. Open a page of your site in the builder. Under **Add**, your plugin has a group of its own. Drag **Hello** to the page, and write a name in its settings.

That is all of it: write, pack, install. The rest of this page makes the plugin do something.

## 4. Remember something

The people in the bakery need a place to write what is fresh. The site makes a table for it and draws the page. You say what is in them.

Put this in `plugin.json`:

```json plugin.json
{
  "format": 1,
  "slug": "fresh-today",
  "name": "Fresh today",
  "description": "Shows what is fresh, and takes it away after a day.",
  "version": "1.1.0",
  "author": "Ann Berg",
  "componentor": "0.6.0",
  "tables": {
    "things": {
      "columns": {
        "name": { "kind": "text", "required": true },
        "price": { "kind": "text" },
        "at": { "kind": "time", "required": true }
      }
    }
  },
  "functions": {
    "hello": {
      "example": { "element": { "type": "fresh-today/hello", "props": { "name": "Ann" } }, "language": "en" }
    },
    "things": { "example": { "language": "en" } },
    "add": { "example": { "language": "en", "values": { "name": "Rye bread", "price": "5" } } },
    "delete": { "example": { "language": "en", "row": null } }
  },
  "pages": [
    {
      "key": "things", "name": "Fresh today", "icon": "list", "function": "things", "needs": "edit_pages",
      "actions": { "add": "add", "delete": "delete" }
    }
  ],
  "elements": {
    "hello": { "function": "hello" }
  }
}
```

- **`tables`** says what the plugin keeps. Each row also gets an `id`.
- **`functions`** has every function that the site can call, with an example of what it gets. The site calls each of them once with its example before it uses the plugin. So a plugin that doesn't work is never turned on. What a function writes in its tables then is taken back.
- **`pages`** puts a page in the menu of the dashboard, for everybody who may edit pages.

Then the code. Put this in `src/lib.rs`:

```rust src/lib.rs
use componentor_plugin_sdk::pages::{self, Button, Cell, Done, Field, Form, Outcome, Page, Part, Row, Table};
use componentor_plugin_sdk::tables::{Changes, col, table};
use componentor_plugin_sdk::{Error, elements, now, plugin};
use serde::Deserialize;
use serde_json::{Value, json};

// The names are those in `functions` in plugin.json.
plugin! {
    "hello" => hello,
    "things" => things,
    "add" => add,
    "delete" => delete,
}

/// A row of the table.
#[derive(Deserialize)]
struct Thing {
    id: String,
    name: String,
    /// Nothing when nobody has written one.
    price: Option<String>,
    at: i64,
}

fn hello(asked: elements::Asked) -> Result<Value, Error> {
    let name = asked.text("name").unwrap_or("world");
    Ok(json!({ "line": format!("Hello, {name}!") }))
}

/// The page in the dashboard: a form, and what is in the table.
fn things(_: pages::Asked) -> Result<Page, Error> {
    let field = |key: &str, label: &str, required: bool| Field {
        key: key.to_owned(),
        label: label.to_owned(),
        required,
        ..Field::default()
    };
    let form = Form {
        action: "add".to_owned(),
        button: "Add".to_owned(),
        fields: vec![field("name", "What is fresh", true), field("price", "Price", false)],
        ..Form::default()
    };
    let things: Vec<Thing> = table("things").sort_down("at").limit(100).get()?;
    let row = |thing: Thing| Row {
        cells: vec![
            Cell::Text(thing.name),
            Cell::Text(thing.price.unwrap_or_default()),
            Cell::Time { time: thing.at },
        ],
        buttons: vec![Button {
            text: "Delete".to_owned(),
            action: "delete".to_owned(),
            row: Some(thing.id),
            confirm: None,
        }],
        ..Row::default()
    };
    let list = Table {
        name: "What is fresh".to_owned(),
        columns: vec!["What".to_owned(), "Price".to_owned(), "Written".to_owned()],
        rows: things.into_iter().map(row).collect(),
        empty: "Nothing yet.".to_owned(),
        ..Table::default()
    };
    Ok(Page::new().with(Part::Form(form)).with(Part::Table(list)))
}

/// Somebody has sent the form.
fn add(done: Done) -> Result<Outcome, Error> {
    let typed = |key: &str| done.values.get(key).map_or("", |value| value.trim()).to_owned();
    let (name, price) = (typed("name"), typed("price"));
    if name.is_empty() || name.chars().count() > 100 {
        let mut outcome = Outcome::default();
        outcome.wrong.insert("name".to_owned(), "Write what it is, in at most 100 letters.".to_owned());
        return Ok(outcome);
    }
    let says = format!("{name} is on the list.");
    let now = now()?;
    Changes::new()
        .insert("things", |row| row.set("name", name).set("price", price).set("at", now))
        .make()?;
    Ok(Outcome::said(says))
}

/// Somebody has pressed Delete in a row.
fn delete(done: Done) -> Result<Outcome, Error> {
    if let Some(id) = done.row {
        Changes::new().delete(table("things").filter(col("id").is(id))).make()?;
    }
    Ok(Outcome::said("It's gone."))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use componentor_plugin_sdk::testing::Site;

    use super::*;

    /// Send the form with this name in it.
    fn send(name: &str) -> Result<Outcome, Error> {
        add(Done {
            language: "en".to_owned(),
            row: None,
            values: BTreeMap::from([("name".to_owned(), name.to_owned())]),
            ..Done::default()
        })
    }

    #[test]
    fn things_are_added_and_deleted() {
        let site = Site::new(include_str!("../plugin.json"));
        assert!(site.run(|| send(" ")).unwrap().wrong.contains_key("name"));
        site.run(|| send("Rye bread")).unwrap();
        let rows = site.rows("things");
        assert_eq!(rows[0]["name"], "Rye bread");
        let done = Done {
            language: "en".to_owned(),
            row: rows[0]["id"].as_str().map(str::to_owned),
            ..Done::default()
        };
        site.run(|| delete(done)).unwrap();
        assert!(site.rows("things").is_empty());
    }
}
```

`Site` is a stand-in for a site, with your tables in memory. So you can try a function without installing anything:

```sh
cargo test
```

Pack it, and add the new file on the page **Plugins** as before. This time the site doesn't ask about the key.

```sh
componentor-plugin pack
```

**Fresh today** is in the menu of the dashboard now. Open it, and add a few things.

## 5. Show it on a page

An element is a folder with a few files. This one gets what is in the table from the plugin. Delete the one that says hello:

```sh
rm -r elements/hello
```

Make the folder `elements/list` with these files. The first one says what the element is:

```json elements/list/element.json
{
  "type": "fresh-today/list",
  "version": 1,
  "group": "text",
  "icon": "M5 7h14M5 12h14M5 17h9",
  "settings": [{ "name": "title", "type": "text", "max": 100 }],
  "styles": ["typography", "margin", "padding", "background", "border"],
  "given": { "is_empty": "true_false", "things": { "name": "text", "price": "text" } },
  "example": {
    "props": { "title": { "en": "Fresh today", "nb": "Ferskt i dag" } },
    "given": {
      "things": [
        { "name": { "en": "Rye bread", "nb": "Rugbrød" }, "price": "5" },
        { "name": { "en": "Cinnamon buns", "nb": "Kanelboller" }, "price": "3" }
      ]
    }
  }
}
```

- **`settings`** is what people choose in the builder.
- **`given`** is what your code gives. The builder shows the `example` until it has the answer.
- **`example`** also has what a new list begins with. A text can be in several languages, and the site takes the one of the page. [Elements](elements.md#1-say-what-it-is) says more.
- **`icon`** is a drawing of 24 by 24 units, with one line, as the `d` of an SVG path.

The HTML of it. Everything in `{{ … }}` is escaped, so it's always a text:

```html elements/list/template.html
<div>{% if title %}<strong>{{ title }}</strong>{% end %}{% if given.is_empty %}<p>{{ t.nothing }}</p>{% else %}<ul>{% each given.things %}<li><span>{{ item.name }}</span>{% if item.price %}<span>{{ item.price }}</span>{% end %}</li>{% end %}</ul>{% end %}</div>
```

Its look, with the colors and distances of the site:

```css elements/list/style.css
.fresh-today--list { display: grid; gap: var(--space-2); }
.fresh-today--list ul { display: grid; gap: var(--space-2); margin: 0; padding: 0; list-style: none; }
.fresh-today--list li { display: flex; justify-content: space-between; border-block-end: 1px solid var(--color-line); }
```

And its texts:

```ftl elements/list/languages/en.ftl
name = What is fresh
description = Shows what is fresh today. People write it on the page Fresh today in the dashboard.
setting-title = Title
nothing = Nothing yet today. Come back later!
```

In `plugin.json`, the function `list` takes the place of `hello`:

```json plugin.json
{
  "format": 1,
  "slug": "fresh-today",
  "name": "Fresh today",
  "description": "Shows what is fresh, and takes it away after a day.",
  "version": "1.2.0",
  "author": "Ann Berg",
  "componentor": "0.6.0",
  "tables": {
    "things": {
      "columns": {
        "name": { "kind": "text", "required": true },
        "price": { "kind": "text" },
        "at": { "kind": "time", "required": true }
      }
    }
  },
  "settings": [
    { "key": "hours", "kind": "number", "label": "How many hours something is fresh", "default": "24" }
  ],
  "functions": {
    "list": { "example": { "element": { "type": "fresh-today/list" }, "language": "en" } },
    "things": { "example": { "language": "en" } },
    "add": { "example": { "language": "en", "values": { "name": "Rye bread", "price": "5" } } },
    "delete": { "example": { "language": "en", "row": null } }
  },
  "pages": [
    {
      "key": "things", "name": "Fresh today", "icon": "list", "function": "things", "needs": "edit_pages",
      "actions": { "add": "add", "delete": "delete" }
    }
  ],
  "elements": {
    "list": { "function": "list" }
  }
}
```

There's also a setting now. The site makes a page for it, and keeps what the owner chooses.

In `src/lib.rs`, change `"hello" => hello,` to `"list" => list,` and put this in the place of the function `hello`:

```rust src/lib.rs hello
/// What the element shows: what was written in the last hours.
fn list(_: elements::Asked) -> Result<Value, Error> {
    let hours = Settings::read()?.number("hours").unwrap_or(24);
    let since = now()? - hours * 60 * 60 * 1000;
    let fresh = table("things").filter(col("at").more_than(since)).sort("name");
    let things: Vec<Thing> = fresh.limit(100).get()?;
    let shown = |thing: &Thing| json!({ "name": thing.name, "price": thing.price });
    let all: Vec<Value> = things.iter().map(shown).collect();
    Ok(json!({ "is_empty": all.is_empty(), "things": all }))
}
```

It reads the settings, so it needs one more line at the top:

```rust src/lib.rs top
use componentor_plugin_sdk::settings::Settings;
```

Test that things go away again. This goes at the end, inside `mod tests`:

```rust src/lib.rs tests
    #[test]
    fn after_a_day_it_is_gone() {
        let site = Site::new(include_str!("../plugin.json"));
        let asked = || serde_json::from_value(json!({ "element": { "type": "fresh-today/list" }, "language": "en" }));
        site.run(|| send("Rye bread")).unwrap();
        let shown = site.run(|| list(asked().unwrap())).unwrap();
        assert_eq!(shown["things"][0]["name"], "Rye bread");
        site.wait(25 * 60 * 60 * 1000);
        let shown = site.run(|| list(asked().unwrap())).unwrap();
        assert_eq!(shown["is_empty"], true);
    }
```

```sh
cargo test
componentor-plugin pack
```

Install version 1.2.0, open a page in the builder, and drag **What is fresh** to it. Publish the page. Then add something on the page **Fresh today** in the dashboard, and look at your page again: it's there.

You have made a plugin.

## 6. Go on

- **When you change something,** give it a higher number in `version`, pack it and install it. If the new version doesn't work, the site goes on with the one before and says why. **Go back** on the page **Plugins** takes you back too.
- **Give it to others:** they install the same `.tar.gz`. [Hand out a plugin](handing-out.md) says what to think of.
- **Say it in Norwegian too.** Every `name`, `label` and `description` in `plugin.json` can be `{ "en": "Fresh today", "nb": "Ferskt i dag" }`, and an element can have `languages/nb.ftl`. Functions get the language of whoever asks.
- **Do more:** [everything in `plugin.json`](plugin-json.md), [elements](elements.md), [what your code can ask the site](asking.md), [pages, addresses and AI tools](pages-and-addresses.md) and [hooks](../api/hooks.md).

## If something doesn't work

| What you see | What to do |
|---|---|
| `can't find crate for core` | Run `rustup target add wasm32-unknown-unknown`. |
| `Not right yet: …` | A site would refuse the plugin. The rest of the line says what is wrong, and in which element. |
| `the plugin has no function …` | A name in `functions` in `plugin.json` isn't in `plugin! { … }` in the code. |
| It started, but it failed its own example | One of the functions gave an error for its `example`. **What exactly went wrong** has the text of it. |
| A new version is made for a newer Componentor | `componentor` in `plugin.json` is the oldest version that the plugin works with. Yours is older than that. |
| Your element isn't on the page any more | Its `version` or its settings have changed. [Elements](elements.md#when-you-change-it) says how to do that. |
