# Contribute to Componentor

Thank you for wanting to help. You don't have to write code: telling us what confused you is just as useful.

- **Something doesn't work, or you have an idea?** [Open an issue](https://github.com/componentor/componentor/issues/new/choose). The form is short.
- **You found a security hole?** Don't open an issue. [SECURITY.md](SECURITY.md) says how to tell us in private.
- **You want to change the code or the text?** Read on.

By taking part, you agree to [how we treat each other](CODE_OF_CONDUCT.md).

## Before you start on something big

Componentor is an early test version, and is built one piece at a time. Each piece starts as a written decision in [docs/decisions](docs/decisions/), with the reasons. So:

- **A small fix** needs no talk first: a bug, a typo, a clearer sentence, a missing test. Send it.
- **Anything larger** starts with an issue. It may already be decided or under way, and it's no fun to throw away good work.

## Get it running

You need [Rust](https://rustup.rs) and nothing else:

```shell
cargo dev
```

It opens on <http://localhost:8000>. The first time takes a few minutes. The [README](README.md) has the details.

## Where things are

| Folder | What is in it |
| --- | --- |
| `crates/core` | What a site is made of, and its rules. It knows nothing of the web or of a database |
| `crates/server` | The CMS that people install: the dashboard, the website, the API, and access for AI tools |
| `crates/pictures` | Reads pictures from strangers, and makes safe copies |
| `crates/plugin-host` | Runs plugins in programs of their own, and holds them to their limits |
| `crates/plugin-kit` | The program `componentor-plugin`, for people who make plugins. [Its documentation](docs/plugins/README.md) begins with a first plugin. |
| `crates/plugin-package` | The package of a plugin: its folder, `plugin.json`, permissions and signature |
| `crates/plugin-sdk` | What a plugin written in Rust is made with |
| `crates/accounts` | Sign-in, shared by the server and componentor.com |
| `crates/design` | Colors, parts, icons and the frame with the menu, shared by the server and componentor.com |
| `crates/migrations` | Changes to the database, both ways |
| `crates/control-plane` | The service behind componentor.com. You don't need it for your own site |
| `crates/hosting-worker`, `crates/hosting-wire` | Makes the sites that componentor.com runs, and what the two say to each other. You don't need them either |
| `plugins` | Our own plugins |
| `vendor/laravel-rust` | The framework we build on, with a few small [patches](vendor/laravel-rust/COMPONENTOR_PATCHES.md) |

## Test it

These are what most changes need:

```shell
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
./test-databases.sh sqlite
```

- **Every test must pass on SQLite, PostgreSQL, MySQL and MariaDB.** `./test-databases.sh` runs them all, and needs Docker. If you can't, GitHub does it when you open a pull request.
- **A fixed bug gets a test** that fails without the fix. New behaviour gets tests too.
- **What people see** is tested in three browsers. [The top of this file](crates/server/tests/browser/playwright.config.js) says how. It needs [Node](https://nodejs.org).
- **A change to the database** needs a way back. See [docs/migrations.md](docs/migrations.md).

## How we write

- **Plain words,** in the dashboard, the documentation and the code. Short sentences. Say what happens and what to do.
- **English and Norwegian.** Every text in the dashboard is in both `crates/server/languages/en.ftl` and `nb.ftl`. If you don't know Norwegian, write the English one in both, and say so in the pull request. We translate it.
- **Comments say why,** when the code can't.
- **Every icon is a drawing.** No emoji.
- **It works for everyone:** with a keyboard, with a screen reader, and with large text.

## Send your change

1. Make a copy of the repository on GitHub (a fork) and a branch in it.
2. Make one change at a time. Two small pull requests are easier to read than one large one.
3. Open a pull request and say what changes for the person who uses Componentor, and why.

GitHub then runs the tests. The first time, one of us must start them, so it can take a while. A person reads every change before it goes in, and may ask for something else.

**With an AI tool?** That's fine. You are still the one who sends it: read it, try it, and be ready to explain it.

**New packages:** we would rather have fewer. If you need one, say why. Its license must be on the list in [deny.toml](deny.toml).

## The license of what you send

Componentor is under the [MIT License](LICENSE). What you send is under the same license, and you keep the copyright to it. Send only what you have the right to give away. If a part comes from somebody else, say where from and under which license.
