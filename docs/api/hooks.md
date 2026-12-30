# Hooks

This page is made from the code, by the tests of `componentor-plugin-sdk`. Until version 1.0, hooks may change.

A plugin says in `plugin.json` which hooks it has, which of its functions each one calls, and its place among other plugins. The lowest `order` comes first, and among equals the name of the plugin decides. Without one it's 10.

```json
"hooks": { "the_title": { "function": "titles", "order": 10 } }
```

**Every call has a list,** and the answer has one thing for each in it, in the same order. The SDK makes a function for one fit:

```rust
plugin! {
    "titles" => the_title(|title| Ok(title.title.replace("...", "…"))),
}
```

Before a plugin is used, the site calls each of its hooks once with the example that is here.

## Filters

They change something on its way to a visitor. When a plugin fails, takes too long or answers something else, the site uses what it had. Previews in the dashboard show pages without them.

### `the_title`

The title of a published entry, on its page and in lists of entries. Not in menus, and not in `/llms.txt`.

`Title` → `String`

It gets:

```json
[
  {
    "entry": {
      "address": "/post/our-bread",
      "id": "01980000-0000-7000-8000-000000000000",
      "language": "en",
      "type": "post"
    },
    "title": "Our bread"
  }
]
```

It answers, for example:

```json
[
  "Our fresh bread"
]
```

### `the_excerpt`

The start of a published entry in lists, and its description for search engines, unless somebody has written one.

`Excerpt` → `String`

It gets:

```json
[
  {
    "entry": {
      "address": "/post/our-bread",
      "id": "01980000-0000-7000-8000-000000000000",
      "language": "en",
      "type": "post"
    },
    "excerpt": "We bake it every morning."
  }
]
```

It answers, for example:

```json
[
  "We bake it every morning, with rye."
]
```

### `the_content`

What is on the page of a published entry, as its elements. A page of more than 1 MB isn't sent.

`Content` → `Value`

It gets:

```json
[
  {
    "entry": {
      "address": "/post/our-bread",
      "id": "01980000-0000-7000-8000-000000000000",
      "language": "en",
      "type": "post"
    },
    "page": {
      "format": 1,
      "root": [
        {
          "id": "paragraph1",
          "props": {
            "text": "We bake it every morning."
          },
          "type": "core/paragraph",
          "version": 1
        }
      ]
    }
  }
]
```

It answers, for example:

```json
[
  {
    "format": 1,
    "root": [
      {
        "id": "paragraph1",
        "props": {
          "text": "We bake it every morning."
        },
        "type": "core/paragraph",
        "version": 1
      }
    ]
  }
]
```

### `document_title`

What a browser shows in the tab, on the front page and the pages of entries.

`DocumentTitle` → `String`

It gets:

```json
[
  {
    "page": {
      "address": "https://example.com/post/our-bread",
      "entry": {
        "address": "/post/our-bread",
        "id": "01980000-0000-7000-8000-000000000000",
        "language": "en",
        "type": "post"
      },
      "language": "en",
      "published_at": 1798000000000,
      "site": "The bakery"
    },
    "title": "Our bread · The bakery"
  }
]
```

It answers, for example:

```json
[
  "Our bread, from The bakery"
]
```

### `head_tags`

What is in the head of those pages for search engines and for those who show a link. The site writes the HTML, so nothing in it can run or load anything.

`Head` → `Vec<Tag>`

It gets:

```json
[
  {
    "page": {
      "address": "https://example.com/post/our-bread",
      "entry": {
        "address": "/post/our-bread",
        "id": "01980000-0000-7000-8000-000000000000",
        "language": "en",
        "type": "post"
      },
      "language": "en",
      "published_at": 1798000000000,
      "site": "The bakery"
    },
    "tags": [
      {
        "content": "We bake it every morning.",
        "name": "description",
        "tag": "meta"
      },
      {
        "href": "https://example.com/post/our-bread",
        "rel": "canonical",
        "tag": "link"
      },
      {
        "content": "Our bread",
        "property": "og:title",
        "tag": "property"
      }
    ]
  }
]
```

It answers, for example:

```json
[
  [
    {
      "content": "noindex",
      "name": "robots",
      "tag": "meta"
    },
    {
      "data": {
        "@context": "https://schema.org",
        "@type": "Bakery"
      },
      "tag": "data"
    }
  ]
]
```

## Checks

They come before something is written, and may say no with a reason. When a plugin doesn't answer or is paused, that is a no too, and the person reads which plugin it was.

### `pre_publish_post`

Before an entry is published, and before what is published of it changes. Also when that comes from undoing something.

`Asked` → `Verdict`

It gets:

```json
[
  {
    "entry": {
      "address": "/post/our-bread",
      "id": "01980000-0000-7000-8000-000000000000",
      "language": "en",
      "type": "post"
    },
    "text": "We bake it every morning.",
    "title": "Our bread"
  }
]
```

It answers, for example:

```json
[
  {
    "no": "It has no picture."
  }
]
```

### `pre_trash_post`

Before an entry is moved to the trash.

`Asked` → `Verdict`

It gets:

```json
[
  {
    "entry": {
      "address": "/post/our-bread",
      "id": "01980000-0000-7000-8000-000000000000",
      "language": "en",
      "type": "post"
    },
    "text": "We bake it every morning.",
    "title": "Our bread"
  }
]
```

It answers, for example:

```json
[
  "yes"
]
```

## Actions

They hear what has happened, within seconds. When a plugin fails, the site tries again, further and further apart, for a day. So the same thing can come twice, with the same `number`, and later than something newer. A plugin doesn't hear what it did itself. When it's turned on again, it hears what happens from then on. The site only tries it when `number` is 0, and the SDK doesn't call your function then.

### `save_post`

An entry was made or changed, also when only its working copy was. While somebody writes, this comes often.

`Happened` → `()`

It gets:

```json
[
  {
    "at": 1798000000000,
    "entry": {
      "address": "/post/our-bread",
      "id": "01980000-0000-7000-8000-000000000000",
      "language": "en",
      "type": "post"
    },
    "id": "01980000-0000-7000-8000-000000000000",
    "number": 0,
    "title": "Our bread"
  }
]
```

### `publish_post`

An entry was published, or what is published of it has changed. It comes after `save_post`.

`Happened` → `()`

It gets:

```json
[
  {
    "at": 1798000000000,
    "entry": {
      "address": "/post/our-bread",
      "id": "01980000-0000-7000-8000-000000000000",
      "language": "en",
      "type": "post"
    },
    "id": "01980000-0000-7000-8000-000000000000",
    "number": 0,
    "title": "Our bread"
  }
]
```

### `unpublish_post`

An entry was taken off the site, and is a draft again.

`Happened` → `()`

It gets:

```json
[
  {
    "at": 1798000000000,
    "entry": {
      "address": "/post/our-bread",
      "id": "01980000-0000-7000-8000-000000000000",
      "language": "en",
      "type": "post"
    },
    "id": "01980000-0000-7000-8000-000000000000",
    "number": 0,
    "title": "Our bread"
  }
]
```

### `trashed_post`

An entry was moved to the trash.

`Happened` → `()`

It gets:

```json
[
  {
    "at": 1798000000000,
    "entry": {
      "address": "/post/our-bread",
      "id": "01980000-0000-7000-8000-000000000000",
      "language": "en",
      "type": "post"
    },
    "id": "01980000-0000-7000-8000-000000000000",
    "number": 0,
    "title": "Our bread"
  }
]
```

### `deleted_post`

An entry was deleted for good.

`Happened` → `()`

It gets:

```json
[
  {
    "at": 1798000000000,
    "entry": null,
    "id": "01980000-0000-7000-8000-000000000000",
    "number": 0,
    "title": null
  }
]
```

## Jobs

One plugin does each, the first in order. The site keeps what there is to do, and tries again for three days when a plugin asks for that, fails or isn't there. Without a plugin for it, the site does without.

### `send_email`

The site wants to send an email, such as an invitation. The function gets all of it.

`Email` → `Sent`

It gets:

```json
[
  {
    "html": null,
    "id": "",
    "name": "Ann Berg",
    "site": "The bakery",
    "subject": "Our bread",
    "text": "We bake it every morning.",
    "to": "ann@example.com"
  }
]
```

It answers, for example:

```json
[
  {
    "later": {
      "after": 60,
      "needs_a_person": false,
      "why": "The mail server is busy."
    }
  }
]
```
