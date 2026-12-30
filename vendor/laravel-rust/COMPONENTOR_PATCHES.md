# Componentor patches to Laravel for Rust

This folder is a squashed git subtree of [laravel/rust-framework](https://github.com/laravel/rust-framework). The design is recorded in Decision 9 of `docs/decisions/0001-foundation.md`.

- **Upstream:** https://github.com/laravel/rust-framework
- **Vendored ref:** `v0.4.0` (commit `4271251a0a4839c8698088f9e2f2137289a86450`)

## Updating from upstream

```sh
git subtree pull --prefix=vendor/laravel-rust https://github.com/laravel/rust-framework <tag> --squash
```

After each pull:

1. Update the vendored ref above.
2. Re-check every patch below.
3. Run the full CI matrix: native and `wasm32`, on every database.

There are four kinds of patches, with a list for each.

## Browser patches

They make the framework run in a browser. Rules:

- **Gate every change** behind `cfg(target_arch = "wasm32")`, or behind a feature that only `wasm32` builds turn on. Native behavior must stay identical to upstream.
- **Keep each patch small and self-contained,** written so it could be offered upstream.
- **List every patch below** with its files and the reason for it, in the same commit that makes the change.

None yet.

## Security patches

They change every build. Decision 19 of `docs/decisions/0003-accounts-and-site-names.md` allows them. Rules:

- **Only to meet a security decision** that the app can't meet through an extension point.
- **Tiny:** a few lines each, one concern per patch, written so it could be offered upstream.
- **Tested,** next to the code that changes.
- **List every patch below** in the same commit that makes the change, with its files, the reason, and what stops working.

### 1. Session IDs hold 256 bits

- **Change:** session IDs and CSRF tokens have 43 letters and digits instead of 40.
- **Why:** 40 of them hold about 238 bits. Decision 51 of record 0001 asks for at least 256 in every secret token.
- **Files:** `crates/http/src/session/mod.rs` (the constant), `crates/http/src/session/store.rs` (its documentation).
- **Tests:** `ids_hold_at_least_256_bits` and `only_ids_this_store_could_have_made_are_valid` in `crates/http/src/session/`. The test in `crates/http/src/session/middleware.rs`, `tests/session_stores.rs` and `tests/views.rs` expect the new length.
- **What stops working:** sessions from before the patch end once.
- **Offered upstream:** not yet.

### 2. Cookie names are bound with HMAC-SHA-256

- **Change:** the code that ties an encrypted cookie to its name is HMAC-SHA-256 instead of HMAC-SHA-1.
- **Why:** Decision 51 of record 0001 allows no SHA-1 in our own cryptography.
- **Files:** `crates/http/src/cookie/mod.rs`, and `sha1` is gone from `crates/http/Cargo.toml` and `Cargo.lock`.
- **Tests:** `names_are_bound_with_hmac_sha256` and `refuses_cookies_whose_name_is_bound_with_sha1` in the same file.
- **What stops working:** encrypted cookies from before the patch are ignored, and so are cookies made by Laravel for PHP. Upstream reads those, so it may want this as a choice.
- **Offered upstream:** not yet.

### 3. A request says that its forwarded headers were ignored

- **Change:** when the framework removes `Forwarded` or `X-Forwarded-*` from a request because its sender isn't a trusted proxy, it marks the request with `IgnoredForwarding`.
- **Why:** behind a proxy that isn't in `TRUSTED_PROXIES`, all visitors share one rate limit (Decision 20 of record 0003). The headers are gone before any code of the app runs, so without the mark nobody can be told. Nothing more is trusted than before.
- **Files:** `crates/http/src/http/middleware/proxies.rs`, and its export in `crates/http/src/http/middleware/mod.rs` and `src/http/middleware.rs`.
- **Tests:** `a_request_says_that_its_forwarded_headers_were_ignored` in the same file.
- **What stops working:** nothing.
- **Offered upstream:** not yet.

## Test tool patches

They change only what runs in tests that use `refresh_database`. The founder approved this kind on 2026-12-22.

### 1. Tests on SQLite wait for each other

- **Change:** a test's transaction on SQLite starts with `BEGIN IMMEDIATE` instead of `BEGIN`, as every other transaction of the framework does.
- **Why:** a test gives its database file to the next test before its own connection has closed. The next test reads before it writes, and then SQLite refuses at once with "database is locked" instead of waiting. On a new file, 19 of 30 runs of the server's storage tests failed, and with the patch 0 of 60.
- **Files:** `crates/database/src/db/pools.rs`.
- **What stops working:** nothing in an app. Tests that use a second SQLite file through another connection wait for each other there.
- **Offered upstream:** not yet.

## Update patches

They let a new version of the app take over while the old one still answers. Decision 86 of `docs/decisions/0001-foundation.md` asks for that, and Decision 29 of `docs/decisions/0012-updates.md` says how. The founder hasn't seen this kind yet. Rules:

- **Only what an app can't do from outside,** and nothing changes for an app that doesn't use it.
- **Tested,** next to the code that changes.
- **List every patch below** in the same commit that makes the change.

### 1. A server can be given its socket, and leave it to another one

- **Change:** `Application::serve_handover` serves on a socket that is open already. Until it's told to begin, it only answers on a second, private one. When it's told to leave, it takes no new connections, lets every request finish, and says `Connection: close` in each answer. When a stop takes longer than it may, it ends every connection and then closes the database. **For `serve` too:** a connection is ended when nothing of its answer has arrived for five times `body_timeout`. What has arrived is what the system no longer keeps for the connection (`TIOCOUTQ` on Linux, `SO_NWRITE` on a Mac). Where it can't say that, nobody is cut off.
- **Why:** `serve` opens its own socket, begins at once, and cuts off what isn't finished 30 seconds after it was told to stop. Closing a quiet connection without a word would also lose a request that is on its way. And somebody who asks and never reads could keep a server from ending. Whether the system takes more says nothing about that: it keeps megabytes for a connection, and takes more only when a good part of them has gone.
- **Files:** `src/foundation/handover.rs` is new. `src/foundation/mod.rs` exports it. `src/foundation/console.rs` and `src/foundation/connections.rs` let it use four things of theirs, and the second one also ends such connections. `Cargo.toml` has `libc` for more than the tests.
- **Tests:** in the first and the last of these files.
- **What stops working:** nothing.
- **Offered upstream:** not yet.

### 2. PostgreSQL makes no plan to keep inside a transaction

- **Change:** a statement in a transaction isn't kept as a prepared one on its connection.
- **Why:** when another program adds a column, PostgreSQL refuses a kept plan of `select *` with "cached plan must not change result type". Outside a transaction the driver makes the plan again. Inside one it can't, because the whole transaction has failed by then, and somebody's change would be lost.
- **Files:** `crates/database/src/db/driver/postgres.rs`.
- **Tests:** `crates/server/tests/browser/updates/visitors.updates.js`, which saves all the time while a column is added.
- **What stops working:** nothing. A transaction takes one more round to the database for a statement that it would have kept.
- **Offered upstream:** not yet.

### 3. On SQLite, reading never takes a connection for writing

- **Change:** `sticky` and `use_write_connection` do nothing on SQLite when its connections for reading have the same URL as those for writing.
- **Why:** both exist for a copy that is behind the main database. These read the same file. While a long change holds the only lock for writing, those who write take all connections for that, and reading would wait with them.
- **Files:** `crates/database/src/db/connection.rs`.
- **Tests:** `crates/server/tests/browser/updates/no-gap.updates.js`, which holds the lock while people save and read. The framework's own tests have two different files, and there both still work.
- **What stops working:** nothing.
- **Offered upstream:** not yet.

### 4. SQLite's connections close one at a time

- **Change:** closing a connection waits until another one of this program has closed, and one of any other program that does the same, with a lock on the folder of the database.
- **Why:** the last connection writes the log (`-wal`) into the database and removes it. When several close at the same moment, each still sees another one, and nobody does. Nothing is lost, but whoever copies only the database then misses the last changes.
- **Files:** `crates/database/src/db/driver/sqlite.rs`.
- **Tests:** two in `crates/server/tests/all/backup.rs`, which open and close many at once, in one program and in several. `crates/server/tests/browser/updates/again.updates.js` stops a site right after its version changed.
- **What stops working:** an app that locks a folder itself (`flock`) and meanwhile closes a database in it waits for itself forever. Lock a file in the folder instead, as `crates/server/src/backup/make.rs` does.
- **Offered upstream:** not yet.

### 5. TLS is set up with a provider that is named

- **Change:** `tls::crypto_provider` gives the process's provider, and connections to PostgreSQL and the WebSocket server hand it to rustls.
- **Why:** rustls 0.23.49 deprecated the calls that find it by themselves, and every build warned about it. The provider, the TLS versions and the checks of certificates are the same as before.
- **Files:** `crates/core/src/tls.rs`, `crates/database/src/db/driver/tls.rs`, `crates/reverb/src/reverb/tls.rs` and its `tests.rs`. In `crates/http/src/session/mod.rs`, a line that only `inertia` needs says so, for the same reason: no warnings.
- **Tests:** the framework's own for TLS.
- **What stops working:** nothing.
- **Offered upstream:** not yet.

### 6. A cookie can be read where no middleware does

- **Change:** `laravel::cookie` also gives `decrypt_value`, which was public in `laravel-rust-http` already.
- **Why:** the pages of a site have no session and no cookie middleware. Where a menu has items that only some may see, the site reads the session's cookie there, and only then (record 0013, Decision 42).
- **Files:** `src/cookie.rs`.
- **Tests:** `who_sees_an_item_is_decided_for_each_visitor` in `crates/server/tests/all/menus.rs`.
- **What stops working:** nothing.
- **Offered upstream:** not yet.

### 7. A server can say that it has its address, before it answers

- **Change:** `Application::serve_when_bound` calls a function once the address is the server's own, and answers the first request after that.
- **Why:** a site remembers the port that it got, for the links that its other commands give. A tick does that at some moment after the first answer, and a port that is remembered before it's bound may be another program's.
- **Files:** `src/foundation/console.rs`.
- **Tests:** `a_site_that_answers_has_remembered_its_port` in `crates/server/tests/all/start.rs`.
- **What stops working:** nothing.
- **Offered upstream:** not yet.
