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
| `Tabs` | Links to the same page with something else after the `?`, each with how many there are |
| `Heading`, `Text` | Words |
| `Numbers` | Numbers that people look at first |
| `Table` | Columns and rows. `empty` is what it says without rows, `older` is a link to more of them, `filter` is what people can look for, and `picks` is what they can do with several rows at once. |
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
- **A number can change while somebody has the page open,** such as by a sale. `Done::seen` has what stood in each field for a number when they got it. So add the difference, and don't write over what has happened since.
- **Rows that somebody has chosen** for one of the `picks` are in `Done::picked`: what each `opens`.
- **`Tabs`, `filter`, `picks` and `Cell::State`** need Componentor 0.9.0.
- **Only actions can change something.** The function of the page itself can only read, and ask other servers with `get`.
- **Ask first** with `confirm` on a button for what can't be undone.

**The panel beside an entry** of one of your [content types](content-types.md) is made the same way. Its functions get `Beside<Asked>` and `Beside<Done>`, which also say which `entry` it is. A button or a form in it is sent when everything that the person wrote before the press is stored, so the entry that you read is the one that they see. When it can't be stored, your function isn't called, and the person is told why.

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
- **It can lead to another website,** such as one where people pay: `Answer::redirect("https://pay.example.com/7")`, when the plugin has `network:` for that host. The visitor gets a page that says where it goes, with a button that leads there. Nobody is sent away from the site without seeing it.
- With the permission `read-visitor`, `came.visitor` is who is signed in.

- **Which button** somebody pressed is a field too, when the button has a `name` and a `value`. With `formnovalidate="yes"`, the browser doesn't check the fields first.
- **`from.address`** is where the page with the form is, so `Answer::redirect(&from.address)` goes back to it.

The plugin for forms in `plugins/forms` is a larger example.

## Pages of your own on the site

An address can also be a whole page made of elements, such as a cart. The site shows it in its own look, with what is above and below every page:

```json
{ "addresses": { "cart": { "title": { "en": "Cart", "nb": "Handlekurv" }, "page": [{ "type": "shop/cart" }] } } }
```

It's at `/p/<slug>/cart`, in the site's main language or the one after `?language=`. Search engines don't show it.

## Know a visitor again

With the permission `remember-visitors`, `came.key` stands for the visitor: 64 letters and digits that nobody can guess. Keep it in a table to know whose a cart is.

- **It's a new one each time,** until you answer a form with `.remember()`: `Answer::redirect("/p/shop/cart").remember()`. Then the visitor has the same key for 14 days after the last time.
- **The site keeps the cookie,** and you never see it. So whoever reads your tables can't pretend to be a visitor, and no other plugin can know the same visitor.
- **Nobody gets a cookie by only looking at pages.** Ask only when somebody has done something that needs it.
- **An element gets the key too,** as `asked.key`, with `each_visitor` or [`remembers`](plugin-json.md#elements).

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

## In the site's API

Programs that people have connected use the site's API. With `api` in `plugin.json`, your plugin has a part of it:

```json
{ "api": { "orders": { "reads": "read_orders", "changes": "change_orders", "needs": "manage_options" } } }
```

It's at `/api/v1/plugins/<slug>/orders`, and at everything under it with up to 4 more parts.

```rust
use componentor_plugin_sdk::api::{Answer, Asked};
use componentor_plugin_sdk::tables::{col, table};
use componentor_plugin_sdk::{Error, plugin};
use serde_json::{Value, json};

fn read_orders(asked: Asked) -> Result<Answer, Error> {
    Ok(match asked.at().as_slice() {
        [] => {
            let page = asked.page();
            let some: Vec<Value> = table("orders").sort_down("at").skip(page.skips()).limit(page.size).get()?;
            Answer::list(json!(some), table("orders").count()?, page)
        }
        [id] => match table("orders").filter(col("id").is(*id)).first::<Value>()? {
            Some(order) => Answer::fine(order),
            None => Answer::nothing_there(),
        },
        _ => Answer::nothing_there(),
    })
}

plugin! { "read_orders" => read_orders }
```

- **A program connects with OAuth.** The person who lets it in chooses whether it may use what plugins have, and it can do no more than that person may. `asked.is_program` says that it's a program and not a person in the dashboard.
- **The site finds out who is calling,** and whether they have the right in `needs`. Your function doesn't see how they signed in.
- **`reads`** is for `GET` and can change nothing. Without `changes`, nobody can change anything.
- **`page` and `per_page`** in the address are in `asked.page()`: 10 on a page when nobody says how many, and at most 100. `Answer::list` puts how many there are in the headers `x-total` and `x-total-pages`.
- **`Answer::wrong(422, "no_price", "It has no price.")`** says what is wrong: a code for programs, and a sentence for people.

**With `"open": true` in place of `needs`,** it's for everybody, such as a cart that another website shows. Then you know nothing about who is calling. With `remember-visitors`, `asked.key` stands for the visitor, and `Answer::fine(cart).remember()` gives a token in the header `visitor-token`. A program that sends the same header the next time is the same visitor. One address on the internet can ask 600 times in ten minutes.

## At a set time

With `times` in `plugin.json`, the site calls a function by itself:

```json
{ "times": { "old": { "function": "forget_old", "every": 60 }, "night": { "function": "tidy", "at": "03:30" } } }
```

```rust
use componentor_plugin_sdk::tables::{Changes, col, table};
use componentor_plugin_sdk::times::Due;
use componentor_plugin_sdk::{Error, plugin};

fn forget_old(due: Due) -> Result<(), Error> {
    let a_month_ago = due.at - 30 * 24 * 60 * 60 * 1000;
    let old = table("orders").filter(col("at").less_than(a_month_ago));
    Changes::new().delete(old).make()?;
    Ok(())
}

plugin! { "forget_old" => forget_old }
```

- **It can come late,** and only once for the times when the site was away. So look at what there is to do, and not at the clock.
- **It can come twice,** when a server stops in the middle. Do nothing that can't be done twice, or use `tables::once`.
- **It has 10 minutes,** of which 60 seconds of its own work. When it fails, the site writes down why and calls it at the next time.
- Only one copy of the site does it.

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
