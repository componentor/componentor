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

There are three kinds of patches, with a list for each.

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
