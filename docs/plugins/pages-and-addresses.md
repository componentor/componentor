# Pages, addresses and *AI tools*

## A page in the dashboard

A function says what is on the page, and the site draws it. It gets `pages::Asked`: the language of the person, and what stands after the `?` in the address.

```rust
use componentor_plugin_sdk::pages::{Asked, Fact, Number, Page, Part};
use componentor_plugin_sdk::{Error, plugin};

fn orders(asked: Asked) -> Result<Page, Error> {
    let title = if asked.language == "nb" { "I dag" } else { "Today" };
    Ok(Page::new()
        .with(Part::Heading(title.to_owned()))
        .with(Part::Numbers(vec![Number::new("Orders", 12), Number::new("Loaves", 31)]))
        .with(Part::Facts(vec![Fact { label: "Open".to_owned(), text: "7 to 16".to_owned() }])))
}

plugin! { "orders" => orders }
```

| Part | |
|---|---|
| `Heading`, `Text` | Words |
| `Numbers` | Numbers that people look at first |
| `Table` | Columns and rows. `empty` is what it says without rows, and `older` is a link to more of them. |
| `Facts` | Names with what they are, such as everything about one order |
| `Form` | Fields and a button |
| `Buttons` | Each calls one of the page's `actions` |
| `Link` | To the same page with something else after the `?` |

- **Open a row:** give it `opens`, and the page is asked again with that as `row` in `asked.query`.
- **A button or a form** calls the function of its action, by the name in `actions` in `plugin.json`. The function gets `pages::Done`, with what is in the fields and the row that the button is in. It answers with `pages::Outcome`:
  - `Outcome::said("It's gone.")` is shown at the top of the next page.
  - `Outcome::problem("It isn't there any more.")` is a warning.
  - `wrong` says what is wrong with which field. The form is then shown again, with what was typed.
  - `goes_to` is what then stands after the `?`.
- **Only actions can change something.** The function of the page itself can only read, and ask other servers with `get`.
- **Ask first** with `confirm` on a button for what can't be undone.

[The first plugin](first-plugin.md#4-remember-something) has a page with a form and a table.

## A form on the site

A form is an element with `<form to="order">` in its template, and `order` is one of the `addresses` in `plugin.json` that take a `form`:

```html
<form to="order">
  <label>{{ t.email }}<input type="email" name="email" required></label>
  <label>{{ t.loaves }}<input type="number" name="loaves" min="1" max="20"></label>
  <button type="submit">{{ t.order }}</button>
</form>
```

The function gets `addresses::Came` when somebody has sent it:

```rust
use componentor_plugin_sdk::addresses::{Answer, Came, Page, What};
use componentor_plugin_sdk::tables::Changes;
use componentor_plugin_sdk::{Error, now, plugin};

fn order(came: Came) -> Result<Answer, Error> {
    let email = came.field("email").trim();
    let loaves = came.field("loaves").parse::<i64>().unwrap_or(0);
    if !email.contains('@') || !(1..=20).contains(&loaves) {
        let page = Page {
            title: "Not yet".to_owned(),
            text: vec!["Go back and look at these:".to_owned()],
            list: vec!["Your email address, and 1 to 20 loaves".to_owned()],
        };
        return Ok(Answer::new(422, What::Page(page)));
    }
    let at = now()?;
    Changes::new()
        .insert("orders", |row| row.set("email", email).set("loaves", loaves).set("at", at))
        .make()?;
    Ok(Answer::page("Thank you", "We have your order."))
}

plugin! { "order" => order }
```

- **Check everything again.** A browser checks `required` and `max`, and a program that sends a form doesn't.
- **`came.from`** is the page and the element with the form, with everything inside it, as it's published. A visitor can't change that. So read a price or a choice there, and never from a field.
- **`from.entry`** is what the form was about: the page, or the entry beside it when it's in a list. It's `None` for one in the header or the footer of a page that is about no entry, such as the newest posts.
- **It works without scripts,** and only from the site's own pages. One person can send 60 forms in ten minutes.
- **It answers** with a page in the look of the site, or sends the visitor to another page of it: `Answer::redirect("/thank-you")`.
- With the permission `read-visitor`, `came.visitor` is who is signed in.

The plugin for forms in `plugins/forms` is a larger example.

## What other servers send

An address that takes a `call` is for others, such as a supplier that tells you what became of a delivery. It's at `/p/<slug>/<name>`, and the page of the plugin shows it, so that the owner can copy it.

The function gets `addresses::Came` too, with `method`, `query`, `body` and `headers`. Of the headers, it gets `content-type` and the ones that you name in `plugin.json`:

```json
{ "addresses": { "delivered": { "function": "delivered", "takes": "call", "headers": ["x-signature"] } } }
```

- **At most 10, in small letters.** Whoever approves the plugin sees which.
- **One that is sent twice isn't there,** because nobody can say which one counts.
- **Never one that lets somebody in,** such as `cookie` or `authorization`.

**Anybody on the internet can send anything there.** So check first that it's from the one you think: with `signatures::is_signed`, or with a secret that both know. It answers with `Answer::text`, JSON (`What::Json`) or `Answer::redirect`, also to a host that the plugin has `network:` for.

## Tools for AI

People connect AI tools to their site. A tool of yours lets them ask about what your plugin has:

```rust
use componentor_plugin_sdk::tables::{col, table};
use componentor_plugin_sdk::{Error, plugin};
use serde::Deserialize;
use serde_json::Value;

/// What is in `input` in plugin.json.
#[derive(Deserialize)]
struct Find {
    email: String,
}

fn find(asked: Find) -> Result<Vec<Value>, Error> {
    table("orders").filter(col("email").is(asked.email)).get()
}

plugin! { "find" => find }
```

- **An administrator turns each one on.** Until then, no AI sees it.
- **`description` is all that an AI knows about it.** Say when to use it, and what each input is. It's in English.
- **`input`** has the type of each: `string`, `integer`, `number` or `boolean`, with `description`, `required` and `choices`. The site checks it before your function is called.
- **`"changes": true`** is for one that changes something. Without it, the function can only read, and ask other servers with `get`.
- **`needs`** is the right that the person must have.
