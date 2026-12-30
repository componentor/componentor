# Everything in *plugin.json*

It says what the plugin is, what it brings and what it wants to do. A site refuses a file with something in it that it doesn't know, because nobody would be told of it. `componentor-plugin check` reads it as a site does.

Here is one with a little of everything:

```json plugin.json
{
  "format": 1,
  "slug": "bread-orders",
  "name": { "en": "Bread orders", "nb": "Brødbestillinger" },
  "description": { "en": "Lets people order bread.", "nb": "Lar folk bestille brød." },
  "version": "1.0.0",
  "author": "Ann Berg",
  "license": "MIT",
  "componentor": "0.6.0",
  "permissions": ["send-email:to", "network:api.example.com", "read-published:post"],
  "settings": [
    { "key": "to", "kind": "text", "label": "Send new orders to", "help": "An email address." },
    {
      "key": "pickup", "kind": "choice", "label": "How they get it", "default": "shop",
      "choices": [{ "value": "shop", "label": "In the shop" }, { "value": "bike", "label": "By bicycle" }]
    },
    {
      "key": "key", "kind": "secret", "label": "Key for the bicycles", "required": true,
      "when": { "pickup": "bike" }, "for": ["network:api.example.com"]
    }
  ],
  "tables": {
    "orders": {
      "name": { "en": "Orders", "nb": "Bestillinger" },
      "columns": {
        "email": { "kind": "text", "person": true, "required": true, "name": { "en": "Email", "nb": "E-post" } },
        "loaves": { "kind": "number", "required": true, "name": { "en": "Loaves", "nb": "Brød" } },
        "at": { "kind": "time", "name": { "en": "When", "nb": "Når" } }
      },
      "index": [["at"]]
    }
  },
  "functions": {
    "order": { "example": { "method": "POST", "language": "en", "fields": {}, "from": null, "visitor": null } },
    "orders": { "example": { "language": "en" } },
    "delete": { "example": { "language": "en", "row": null } },
    "find": { "example": { "email": "ann@example.com" } }
  },
  "elements": { "form": {} },
  "addresses": { "order": { "function": "order", "takes": "form" } },
  "pages": [
    {
      "key": "orders", "name": { "en": "Orders", "nb": "Bestillinger" }, "icon": "inbox", "function": "orders",
      "actions": { "delete": "delete" }
    }
  ],
  "tools": {
    "find_orders": {
      "function": "find", "description": "Find what somebody has ordered. `email` is their address.",
      "input": { "email": { "type": "string", "required": true } }
    }
  },
  "hooks": { "the_title": { "function": "titles", "order": 20 } }
}
```

## What it is

| | |
|---|---|
| `format` | Always 1 |
| `slug` | Its name in addresses and files: small letters, digits and hyphens, at most 64. A site can only have one plugin with a name, so choose one that nobody else has thought of. It can't change later. |
| `name`, `description` | What people read. At most 80 and 1,000 characters. |
| `version` | Three numbers, such as `1.2.0`. |
| `author` | Who makes it |
| `license` | For those who want to know. The site doesn't use it. |
| `componentor` | The oldest version of Componentor that it works with |

**Every text that people read** is either one text, in English, or one for each language: `{ "en": "Orders", "nb": "Bestillinger" }`. English must be there. It's what others get.

## `functions`

Every function that the site can call, with an `example` of what it gets. The names are those in `plugin! { … }` in your code. Functions of hooks aren't here, because the site has examples of its own for those.

**The site calls each one with its example before it uses the plugin,** and a new version of it. If one gives an error, nothing has changed, and the page says which. During such a try, nothing is kept in tables, no email goes out, and other servers aren't asked.

## `permissions`

The administrator reads them and says yes or no to all of them. An update that wants a new one waits for a new yes. So ask for few.

| | It can |
|---|---|
| `read-published:post` | read what is published of this type, such as `post` or `page` |
| `network:api.example.com` | send requests over HTTPS to this host. One line for each host. |
| `mail-server:host` | connect to the mail server that the owner types in the setting `host` |
| `send-email:to` | send emails to the address that the owner types in the setting `to`, and to nobody else |
| `read-visitor` | know who is signed in when they come to one of its addresses |
| `read-users` | read the names, email addresses and roles of the site's users |
| `read-secret:key` | read the secret in the setting `key` itself. To use a secret in a request, it needs no permission. |

The last three are shown as sensitive. Settings, tables, elements, pages, addresses and the clock need no permission. What a plugin brings, and its hooks, are on the page where it's approved.

## `settings`

The site makes a page of them, checks what is typed and keeps it.

| | |
|---|---|
| `key` | Its name in your code: small letters, digits and `_` |
| `kind` | `text`, `number`, `switch` (`yes` or `no`), `choice` or `secret` |
| `label`, `help` | What people read |
| `choices` | For a `choice`: the `value` that your code gets, and its `label` |
| `default` | What counts until somebody chooses. A secret can't have one. |
| `required` | The plugin isn't used before it's filled in |
| `when` | Only shown and used with this choice in a setting before it |
| `for` | For a `secret`: the hosts that it may be sent to. Each is one of the permissions. |

## `tables`

What the plugin keeps. The site makes the tables, and each row also gets an `id`.

| | |
|---|---|
| `columns` | At most 60, in the order that people see them |
| `kind` | `text` (up to 255 characters), `long-text`, `number` (a whole one), `switch`, `time` (milliseconds since 1970) or `row` |
| `of` | For a `row`: the table that the row is in |
| `required` | A new row must have it |
| `unique` | Columns that no two rows have the same in, such as `[["code"]]` or `[["day", "table"]]` |
| `index` | Columns that you often look for. It makes that quick. |
| `person` | The column has the email address or the user id of the person that the row is about. The site keeps it in small letters, and looks for it in them. A version that comes later can't change this. |
| `name` | What people call the table or the column |

**Keep as little as you can about people, and mark it with `person`.** Then the owner of the site can find what there is about somebody, give it to them and delete it, as the law asks for in many countries. They see it with your names, so give the table and its columns a `name`.

**Write money in its smallest unit,** such as cents, in a `number`.

**A new version can add tables and columns, and nothing else.** The version before must be able to go on, also when somebody goes back to it. If a column was wrong, make a new one with another name.

## `elements`

The folders in `elements/`, in the order that people see them in the builder. [Elements](elements.md) says what is in them.

| | |
|---|---|
| `{}` | It shows only what somebody has set in the builder |
| `function` | Gives it something more |
| `keeps` | For how many seconds the site uses an answer again, at most 86,400. Without it: until something has changed that the function asked for, and for 5 minutes when it asked another server or the clock. |
| `each_visitor` | `true` when each visitor can get something else. Nothing is kept then, so use it only when it's needed: see below. |

**`each_visitor` costs the whole page something,** and not only your element. Browsers and caches may not store a page that has one, so it's sent in full every time, and your function is called for every view while the visitor waits.

- **Never put it on an element that people have on every page** if there's another way. Then nothing on their site can be stored.
- **Don't ask another server in it.** At most 16 calls of your plugin run at once. If each waits 200 ms, that's 80 views a second on each copy of the site, and the rest of the visitors wait or get the page without your answer.
- **Use `keeps` instead** when it's only the time that makes a difference. With `"keeps": 60`, everybody gets the same for a minute, and nobody waits when it's made again.

## `addresses`, `pages` and `tools`

[Pages, addresses and AI tools](pages-and-addresses.md) says how their functions work.

| | |
|---|---|
| `addresses` | By what stands after `/p/<slug>/`: the `function`, and what it `takes`: `form` or `call`. A call can name the `headers` that it needs. |
| `pages` | A `key` for the address, a `name`, a `function`, and the function of each of its `actions` |
| `icon` | Of a page: `album`, `build`, `camera`, `code`, `dashboard`, `design`, `edit`, `inbox`, `info`, `key`, `link`, `list`, `log`, `mail`, `media`, `pages`, `plugins`, `posts`, `quote`, `search`, `settings` or `users` |
| `needs` | Of a page or a tool: the right that somebody must have. `manage_options`, which administrators have, when it isn't there. Others are `edit_theme_options`, `list_users`, `manage_categories`, `upload_files`, `edit_posts`, `edit_others_posts`, `edit_pages` and `edit_others_pages`. |
| `tools` | By its name: a `description` for the AI, a `function`, its `input`, and `"changes": true` when it changes something |

## `hooks`

Where the plugin is asked, by [the name of the hook](../api/hooks.md): the `function`, and its `order` among other plugins. The lowest comes first, and it's 10 when it isn't there.
