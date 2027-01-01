# *Without* the SDK

The SDK is for Rust. This is what it does for you. With another language that compiles to WebAssembly, you do the same yourself.

## The module

`plugin.wasm` is a plain WebAssembly module for `wasm32`, of at most 8 MB. It isn't a component, and there is no WASI.

| It exports | |
|---|---|
| `memory` | Its memory |
| `reserve(length: i32) -> i32` | Makes room for this many bytes, and says where |
| `call(at: i32, length: i32) -> i64` | Answers the request that is there. The answer is where the text begins times 2³² plus how long it is, in bytes. |

| It imports | |
|---|---|
| `ask(at: i32, length: i32) -> i64` from the module `site` | Asks the site what is written there. The answer comes in the same form, in room that the site got from `reserve`. |

It can import nothing else. The module begins afresh for every call, so nobody has to give memory back.

## The messages

All of them are JSON in UTF-8, of at most 1 MB. The site calls with:

```json
{ "function": "hello", "input": { "name": "Ann" } }
```

The plugin answers with one of these, and so does the site when it's asked:

```json
{ "ok": { "line": "Hello, Ann!" } }
```

```json
{ "error": "there is no Ann" }
```

`error` is a text for the log and for whoever makes the plugin. Visitors don't see it.

## What functions get and answer

It depends on what the function is for. The types of the SDK say it, in the modules [`hooks`](../api/hooks.md), `elements`, `pages` and `addresses`. Each field has the name that it has in JSON.

## What a plugin can ask

| Question | Answer |
|---|---|
| `{ "ask": "now" }` | Milliseconds since 1970 |
| `{ "ask": "settings" }` | `{ "values": { "hours": "24" }, "secrets": ["key"] }` |
| `{ "ask": "pages", "language": "en" }` | `{ "terms": "/terms" }`: where the pages are that the owner has chosen in settings of the kind `page` |
| `{ "ask": "secret", "key": "key" }` | The secret |
| `{ "ask": "rows", "rows": { "table": "things", "where": [["at", ">", 5]], "sort": [["at", true]], "limit": 50, "skip": 0, "with": [] } }` | A list of rows. The `true` puts the highest first. |
| `{ "ask": "count", "rows": { "table": "things", "where": [] } }` | A number |
| `{ "ask": "sum", "rows": { "table": "things" }, "column": "left" }` | A number |
| `{ "ask": "change", "changes": [ … ] }` | `{ "all": ["the id of each new row"] }`, `{ "not-so-many": 0 }` or `{ "taken": 0 }`, with the number of the change that stopped it |
| `{ "ask": "request", "request": { "method": "get", "host": "api.example.com", "path": ["v1"], "query": [], "headers": [["key", [{ "secret": "key" }]]], "body": null } }` | `{ "answer": { "status": 200, "headers": [], "body": "" } }` or `{ "none": "timed-out" }` |
| `{ "ask": "email", "letter": { "to": "to", "subject": "Hi", "text": "Hello" } }` | `true` or `false` |
| `{ "ask": "published", "type": "post", "language": "en", "limit": 5, "after": null }` | `{ "entries": [], "older": null }` |
| `{ "ask": "users" }` | `{ "users": [] }` |
| `{ "ask": "site" }` | `{ "name": "The stall", "address": "https://stall.example", "language": "en" }` |
| `{ "ask": "random" }` | 64 letters and digits that nobody can guess |
| `{ "ask": "tell", "what": "shop:payment", "about": {} }` | `{ "plugin": "shop", "name": "Shop", "said": { "Ok": null } }`, or `null` when nobody hears it |
| `{ "ask": "signed-with", "key": "signing_key", "text": "", "signature": "" }` | `true` or `false` |
| `{ "ask": "signed", "public_key": "", "text": "", "signature": "" }` | `true` or `false` |

How a column is compared in `where`: `=`, `!=`, `<`, `<=`, `>`, `>=`, `in`, `begins` and `empty`.

A change is one of these:

```json
[
  { "insert": { "table": "things", "set": { "values": { "name": "Rye" } } } },
  { "update": { "rows": { "table": "things", "where": [["name", "=", "Rye"]] }, "set": { "add": { "left": -1 } }, "must": 1 } },
  { "delete": { "rows": { "table": "things", "where": [["left", "=", 0]] }, "must": null } }
]
```

`must` is how many rows it has to be. Otherwise nothing of all this happens.

## The file

A `.tar.gz` with one folder that has the name in `slug`: `plugin.json`, `plugin.wasm`, `elements/` and `signature`. `componentor-plugin` makes and signs it, also of a module that you have built yourself:

```sh
componentor-plugin pack --code my-plugin.wasm
```
