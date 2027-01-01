# Componentor

Componentor is a program for making and running a website, a CMS (content management system). You write and publish pages from a dashboard in your browser, or ask an AI tool such as Claude, ChatGPT or Gemini to do it. What an AI tool changes is marked, and you can undo it.

It's free and open source, written in [Rust](https://rust-lang.org), and runs on your own computer or server.

**This is an early test version.** Try it, but don't use it for a website that matters yet.

## Why Componentor

**Let AI make your site, not another CMS.** An AI that makes a website from nothing also has to make the sign-in, the rights, the history, the backup and the updates, and somebody has to check it all. Here those parts are made and tested. The AI has less to write, people can write and edit without it, and security fixes install themselves on a Mac and Linux.

What works today:

- **Your AI tool, by your rules.** Tools connect through MCP, an open standard. You choose what each one may do, what it changes is marked, and you can undo it. We've tested Claude Code so far.
- **Your fingerprint, and you're in.** A passkey takes the place of a password, and a password is there for devices that can't. Recovery codes let you back in. Changing how you sign in asks for it again, and guessing is stopped early.
- **A website builder, built in.** Drag, write code or ask an AI tool: all three change the same page.
- **It feels familiar.** Posts, pages, media, menus, users and settings are where you'd look for them.
- **Light and fast.** One program, a download of under 40 MB for Linux, and under 20 MB of memory for an idle site there. Visitors get finished pages with no caching add-on, and without scripts, but for a few lines where something slides in.
- **Hard to break into.** Safe Rust rules out whole kinds of memory mistakes. Each uploaded picture is opened in a program of its own, access for AI tools runs out, and updates need two signatures.
- **Easy to find.** Each post and page has a title, a description, a clean address, and tags for sharing and for its other languages.
- **Plugins that do what you approve.** Each one runs in a sandbox of its own, and changes what the site does through actions, filters and checks. Email, Forms, Shop and Stripe come with it, and are off until you approve them. [Make one yourself](docs/plugins/README.md). There is no marketplace yet.

**Quantum computers:** updates carry a post-quantum signature (ML-DSA-65) beside a classic one, and componentor.com adds a post-quantum key exchange (ML-KEM-768). Passkeys can't have that yet, and your own site's HTTPS depends on the program in front of it.

| In it today | Planned, and not here yet |
| --- | --- |
| Setup in English or Norwegian, and sign-in with a passkey or a password | Themes |
| A page builder, also for the header, the footer and what is around each post, and an editor for posts: preview, publish, and go back to earlier versions | Scheduled publishing |
| Menus, and pictures with a library for them | Translation |
| A sitemap and structured data for search engines, and old addresses that lead to the new ones | Apps for the desktop, iOS and Android, and a version that runs in the browser |
| Users with different rights, and a log of who did what | Hosting on [componentor.com](https://componentor.com) |
| Plugins, with emails, forms and a shop among them | A marketplace for plugins |
| AI tools through MCP, and an API | A second step, and Google, GitHub and Apple, for signing in to a site |
| SQLite, PostgreSQL, MySQL and MariaDB | |

Each part starts as a written decision, with the reasons. They are in [docs/decisions](docs/decisions/). Do you want to help, or tell us what went wrong? [CONTRIBUTING.md](CONTRIBUTING.md) says how.

## Run it locally

With [Rust](https://rustup.rs) installed, run this from anywhere inside this folder:

```shell
cargo dev
```

Or install Componentor's own command once, from this folder:

```shell
cargo install --path crates/cli --locked
```

Then use `componentor dev`, or `com dev` for short. If another program on your computer is already called `com`, add `--bin componentor` to the install command to leave the short form out.

Open <http://localhost:8000>. The first run takes a few minutes to compile. It creates `crates/server/.env` and a SQLite database, so nothing else needs to be installed. Saving a file rebuilds and restarts the server. Use `cargo dev 8080` for another port, and set `DATABASE_URL` in `crates/server/.env` to use PostgreSQL, MySQL or MariaDB instead.

With the server running, <http://localhost:8000/dev/design> shows the design language of the dashboard: every part in every state, in both languages. It exists only while `APP_ENV` is `local`.

The service behind componentor.com (accounts and site names) is a separate app that you don't need for your own site. To work on it:

```shell
cargo dev --control-plane
```

It answers on <http://localhost:8001>, so both can run at the same time. It has its own database, and its settings come only from `crates/control-plane/.env`: a `DATABASE_URL` set in your shell reaches the server, never this app. `componentor dev --control-plane 9001` uses another port.

## Start a site

A built program needs nothing else. Start it, and it prints a link that sets up the site:

```shell
componentor-server
```

- **Everything on the site is in one folder:** `Componentor` in your home folder, or the one that `APP_BASE_PATH` names. It has a SQLite database, the pictures, and the settings in `storage/settings.env`.
- **`--port 8001` uses another port,** and is remembered.
- **Only your own computer can reach it.** For a server with an address of its own, read on.

`release/build.sh` builds the program for Mac and Linux, and the image for both kinds of processor, with checksums in `target/release-files`. `release/publish.sh` says what would be published from there, and does it only when you ask.

## Run it on a server

The [Dockerfile](Dockerfile) builds the server as one small image. All it needs is a volume, which then has the whole site:

```shell
docker run -d --name componentor -p 127.0.0.1:8000:8000 -v componentor:/app/storage -e APP_URL=https://site.example -e TRUSTED_PROXIES=gateway componentor
```

Only the server itself reaches it there. A program in front, such as Caddy or nginx, takes care of HTTPS and sends visitors on to it, with their address in `X-Forwarded-For`.

**Without a volume, the site is gone when the container is.** The site says so in its log and in the dashboard.

Its settings are environment variables, and [crates/server/.env.example](crates/server/.env.example) explains each one. These matter most:

- **`APP_URL`** is the site's own address. At any other one, it only says that it isn't there. Signing in needs `https://`. In production, browsers then remember for a year to use only HTTPS, unless `STRICT_TRANSPORT_SECURITY` is `false`.
- **`DATABASE_URL`** uses another database. Then you set up the rest too: an `APP_KEY`, and `componentor-server migrate` before the first start and after each upgrade. `MIGRATE_ON_START=true` does the last by itself.
- **`APP_KEY`** encrypts what the server keeps secret. `componentor-server key:generate --show` prints a new one. Keep it safe, and the same for every copy. Without `DATABASE_URL`, the program makes one and keeps it with the site.
- **`TRUSTED_PROXIES`** is the address of the proxy in front of the server, if there is one. Without it, all visitors share one limit for signing in, and one stranger can block it for everyone. Put in only your own proxies. In a container whose port is published on `127.0.0.1`, as above, the word `gateway` is enough: everything comes through the container's gateway then, and the program finds its address. Never use it with a port that the internet reaches, because strangers can come from that address too. If a proxy seems to be missing, the server says so once in its log, and to administrators in the dashboard.
- **`COMPONENTOR_UPDATES=off`** stops the site from asking GitHub for new versions. What it asks for says nothing about the site.
- **`COMPONENTOR_CONTACT=off`** stops the site from telling componentor.com once a day that it's there. It sends a random number and its version, and nothing else. Whoever sets up the site can turn it off too.

A new site is set up with a link. A server that runs in a terminal prints it. Anywhere else what it prints is kept as a log, so there you ask for the link yourself:

```shell
docker exec <container> /app/componentor-server setup
```

Each new link replaces the one before it.

## Connect an AI tool

In the dashboard, Settings → AI connections shows an address to paste into the AI tool. You then sign in to your own site and choose what the tool may do. From the start it can read, and write drafts. Uploading pictures, moving things to the trash and publishing are off until you turn them on, and only people can delete something for good.

With pictures, a tool can search the library, look at a small copy, write descriptions, and put pictures in drafts. If you allow it to upload, it can send a small file directly, ask for an address that takes one file within 10 minutes, or have the site fetch a picture from a public `https` address. The server therefore needs to reach the web itself for that last way. What a tool did is marked, and can be undone. The details are in [0006](docs/decisions/0006-dashboard-and-ai-editing.md) and [0009](docs/decisions/0009-pictures.md).

## Back up, restore and upgrade

With SQLite, one command puts the database and all pictures into one file, while the site runs:

```shell
componentor-server backup /safe/place/site.tar
```

- **Keep the file somewhere else than on the server, and keep it private.** It has everything on the site. It's an ordinary tar file.
- **Read what it says about pictures.** If some are missing, damaged or can't be read, it names them. Then keep an older backup too.
- **`--overwrite` replaces an earlier backup of the same site.** It never replaces another file. If the site is suddenly empty or another one, the earlier backup stays, the new one goes beside it, and the command ends with an error. So let your schedule tell you when it fails.
- **An earlier backup with something that the new one doesn't have, or has only in an older version, is kept** beside it, as `site.tar.older-<time>`. The answer says when you may delete it, such as after you deleted that yourself. Nothing deletes these files for you, and people you removed are still in them.
- **Keep your settings too,** in another place: above all `APP_KEY` and `APP_URL`. They aren't in the backup. Without `DATABASE_URL`, they are in `storage/settings.env`.

To restore, stop the site first:

```shell
componentor-server restore /safe/place/site.tar
```

- **Everything in the file is checked before anything changes.** If it's stopped halfway, you still have the old site.
- **Everyone is signed out.** `componentor-server login` makes a link to sign in with.
- **The site that was there is kept,** and the answer says where. `componentor-server restore:clean-up` deletes it. After 90 days the server deletes it by itself, but only when the site has everything that is in it and there is another copy. Most have something of their own, such as a text from after the backup, and stay until you delete them.
- **Restore before you start a site whose database is gone.** Starting it makes a new, empty database.

To go back to the site that was replaced:

1. Stop the site.
2. Move `database.sqlite` away, with `database.sqlite-wal`, `-shm` and `-journal` if they are there.
3. Rename `database.sqlite.replaced-<time>` to `database.sqlite`. If it has files with `-wal`, `-shm` or `-journal` at the end, rename them in the same way.
4. Start the site. Don't run `restore:clean-up` before you have done this.

**If you try a backup on another computer, give it its own S3 bucket,** or none. With the same bucket, both sites share the pictures. Only the site that had it first deletes any. If that site is gone for good, run `componentor-server pictures:take-over` on the new one.

In a container, send the files to the program. A file that you copy into the volume belongs to another user, so it can't be read there. Without `DATABASE_URL`, a lost server comes back like this, into a volume that is new or empty:

```shell
docker run -i --rm -v componentor:/app/storage componentor restore:settings - < site-settings.env
docker run -i --rm -v componentor:/app/storage componentor restore - < site.tar
```

The first command puts back your copy of `storage/settings.env`, with the key. Settings that were there already stay beside it, in a file whose name ends with the time. Leave it out if you have none: then only people's recovery codes are lost. After that, start the site as usual. If the volume has a site, stop its container, leave out the first command, and add `--force` after `restore -`, because nobody can answer. The site that was there is kept, as above. The disk needs room for the backup twice for a while.

Inside a container, `backup` can only write to `/app/storage/backups`. A backup that is there already is restored by its name.

**A program on Mac or Linux updates itself** ([record 0012](docs/decisions/0012-updates.md)). Patches, such as from 0.1.2 to 0.1.3, install themselves when nobody is changing anything. Larger versions wait for a click in the dashboard under Updates, or for `componentor-server update`. From 0.3.0 on, the site stays up meanwhile, if the program that you start it with is 0.3.0 or newer. `componentor-server rollback` goes back to the version before. It installs only what our release key has signed. `COMPONENTOR_UPDATES=off` stops it from asking for new versions.

**A container is replaced as a whole.** The image's tag `0.1` always has the newest patch of 0.1, so this gets it, with the same `docker run` as before at the end:

```shell
docker pull ghcr.io/componentor/componentor:0.1
docker stop componentor && docker rm componentor
```

To upgrade by hand, back up and start the new version. A program that made its own folder upgrades the database by itself. For any other, run `componentor-server migrate`:

- **With SQLite,** a copy of the database is made first, in the folder `backups` beside it. `restore` takes it, also with the older version. After 90 days the server deletes older copies, but never the newest, and none with something that the site doesn't have any more, such as a page or a person you removed. That is usual, so look into the folder now and then, and delete those yourself.
- **With PostgreSQL, MySQL or MariaDB,** make a copy with the database's own tool. In production, and when the site has content, the program asks whether you have one. Where nobody can answer, add `--copy-exists`, or set `DATABASE_COPY_EXISTS=true` if copies are always made. `backup pictures.tar --pictures` copies the pictures. After restoring such a database, run `logout`, because it brings old logins back.

[Record 0010](docs/decisions/0010-backup-and-upgrade.md) explains what is in the file and why it works this way.

## Test it

Every test must pass on every database. With Docker running, this starts throwaway servers, runs the tests on SQLite, PostgreSQL, MySQL and MariaDB, and removes the servers again:

```shell
./test-databases.sh
```

Name one or more databases to test only on those, such as `./test-databases.sh sqlite`, which needs no Docker. The files that `release/build.sh` makes have [a test of their own](crates/server/tests/browser/program/program.config.js). The browser tests are in [crates/server/tests/browser](crates/server/tests/browser/playwright.config.js) and [crates/control-plane/tests/browser](crates/control-plane/tests/browser/playwright.config.js).

## License

Componentor is under the [MIT License](LICENSE): use it for anything, also to earn money, and keep the license text with it.

**The name "Componentor" and the logo aren't under the MIT License,** and neither are the files here that have the logo: `mark.html` and `wordmark.html` in both apps, `icon.svg` in the dashboard, and `favicon.svg` and `social.png` on componentor.com. [TRADEMARK.md](TRADEMARK.md) says what you're welcome to do with them.

It's built with the work of others, which keeps its own licenses. [Laravel for Rust](vendor/laravel-rust/LICENSE.md) is included here under the MIT License, and the font [Instrument Sans](crates/server/public/fonts/OFL.txt) under the SIL Open Font License. The [list of common passwords](crates/server/src/people/passwords/common.txt) comes from [SecLists](crates/server/src/people/passwords/LICENSE-common.txt), under the MIT License. This writes the licenses of everything that ends up in the program, for the kind of computer you name:

```shell
python3 release/notices.py licenses x86_64-unknown-linux-gnu
```

## Security

If you find a security hole, please [tell us in private](SECURITY.md).
