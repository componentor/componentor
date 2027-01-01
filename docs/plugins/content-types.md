# Content types

A plugin can bring content types of its own, such as products, courses or recipes. The site makes them when somebody turns the plugin on. From then on people write in them as in everything else: with drafts, history, undo, several languages and several people at once. The API and the AI tools that people have connected can do the same.

```json plugin.json
{
  "types": {
    "product": {
      "name": { "en": "Products", "nb": "Produkter" }, "saves": "save_product",
      "fields": [
        { "name": "price", "type": "number", "min": 0, "same_in_every_language": true,
          "label": { "en": "Price", "nb": "Pris" } },
        { "name": "color", "type": "text", "label": { "en": "Color", "nb": "Farge" } }
      ],
      "sections": [{ "key": "sale", "name": { "en": "Sale", "nb": "Salg" }, "fields": ["price"] }]
    }
  }
}
```

**You write no form.** The site draws the fields, checks what is typed, and saves it. `sections` puts fields together under a name. Those that are in no section are beside the text.

## What your plugin must be sure of

A field is what somebody has typed. It can be in a draft that nobody has published, and an undo can bring back an older one. So don't sell from a field. **Keep what your plugin acts on in a table of its own,** and let the site write it at the right moment.

That's what the function in `saves` is for. The site calls it before something of an entry goes live, changes there or is taken off. It gets what is live before and after, in every language, and answers one of two things:

| | |
|---|---|
| `Saved::Keep(changes)` | Changes of your tables. The site writes them **in the same step as the entry**: both, or none of it. |
| `Saved::No(why)` | It isn't done, and the person reads why |

```rust
use componentor_plugin_sdk::tables::{Changes, col, table};
use componentor_plugin_sdk::types::{Saved, Saving};
use componentor_plugin_sdk::{Error, plugin};

fn save_product(saving: Saving) -> Result<Saved, Error> {
    let row = || table("prices").filter(col("product").is(saving.group.as_str()));
    let Some(live) = saving.after.first() else {
        // Nobody can see it any more, in any language.
        return Ok(Changes::new().delete(row()).into());
    };
    let Some(price) = live.fields.get("price").and_then(|price| price.as_i64()) else {
        return Ok(Saved::No("Give it a price first.".into()));
    };
    if row().count()? == 1 {
        return Ok(Changes::new().update(row(), |row| row.set("price", price)).into());
    }
    let product = saving.group.as_str();
    Ok(Changes::new().insert("prices", |row| row.set("product", product).set("price", price)).into())
}

plugin! { "save_product" => save_product }
```

- **The function only reads.** It can look in its tables, and it says what to change. It can't change anything itself.
- **`group` is the entry in all its languages.** Use it as the name of the thing in your tables. `after` has one part for each language that is live.
- **Say who may be faster.** With `unique` columns and `must_change`, your changes fail when somebody else has changed the same rows meanwhile. Then the site asks you again, and nobody notices.
- **What changes by itself isn't a field,** such as how many are left. Keep it only in your table.

## When the plugin is off

What is live stays, and people can go on writing drafts. But nothing of its entries goes live or is taken off, because your plugin wouldn't hear of it. The person reads that the plugin is off. When the plugin is deleted for good, 30 days after somebody has removed it, the content type is the site's own. No entry is ever deleted with a plugin.

## A new version

It can add types and fields, change their texts and put them in other sections. What entries have in a field that is gone stays, and is there again when the field is.
