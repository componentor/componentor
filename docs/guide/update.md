# *Update* your site

Small updates come by themselves. Larger ones wait until you choose them, and you can go back.

## Small updates

<!-- before 0.3.0 -->
They fix mistakes and security problems, such as from 0.2.0 to 0.2.1. They install themselves when nobody has changed anything for 15 minutes. If that never happens, they wait at most a day, and at most an hour when they fix a security problem. The site is gone for a few seconds, and what somebody is writing is kept.
<!-- from 0.3.0 -->
They fix mistakes and security problems, such as from 0.2.0 to 0.2.1. They install themselves when nobody has changed anything for 15 minutes. If that never happens, they wait at most a day, and at most an hour when they fix a security problem. The site stays up meanwhile: the new version starts beside the old one, and takes over when it has shown that it works. What somebody is writing is saved as always.
<!-- always -->

A small update never changes your database. With Docker, you [do it yourself](#with-docker).

## Larger versions

The dashboard tells you when there's one, such as 0.3.0.

1. [Make a backup](backup-and-upgrade.md#make-a-backup), and keep it.

2. Open **Updates** in the dashboard, and read what's new.

3. Choose **Update to** with the new version. The page follows along and comes back by itself.

<!-- from 0.3.0 -->
The site stays up here too. With SQLite, which most have, saving waits while the database is changed. That is usually less than a second. If it takes more than about two minutes, the editor says that it couldn't save, keeps what you wrote and tries again. Now and then a version needs the site to stop for that. Then visitors wait for some seconds, and the page **Updates** says that they may.
<!-- always -->

Componentor makes a copy of the database first. If you use PostgreSQL, MySQL or MariaDB, you must make one yourself, and it asks whether you have.

You can also do it in a terminal window, while the site runs:

```sh mac linux
~/componentor-{version}/componentor-server update
```

It says that a new version is out and installs it, or:

```text
is the newest version
```

## If the new version doesn't work

The site goes back to the version before by itself, and the page **Updates** says why. It also does that if the new version runs at first, and then ends with an error three times before it has run for ten minutes in all. If only the new version can’t reach your database, it goes back too, and tries a small update again a day later.

<!-- before 0.3.0 -->
What was written meanwhile isn't lost. What only the new version has a place for is put aside for 30 days, and comes back when you update again. With SQLite, which most have, there's also a copy of the whole database from right before it went back, in `Componentor/storage/app/backups`.
<!-- from 0.3.0 -->
What was written meanwhile isn't lost. What only the new version has a place for stays in the database, and is there again when you update. If the older version can't use the database like that, it's put aside for 30 days instead, and visitors wait for some seconds while that is done.
<!-- always -->

## Go back yourself

Open **Updates**, and choose **Go back to** with the version before. The last three versions are kept. In a terminal window, it's `rollback` instead of `update`.

Before version 1.0 we can't promise that this always works, so make a backup first.

<!-- from 0.3.0 -->
## If you started with version 0.2

Your site is gone for a few seconds at each update, also the newest ones. The program that you start watches over the update, and that one is still the one that you downloaded. It never replaces itself. To have a site that stays up, do this once:

1. Stop your site: press Ctrl and C in the window where it runs.

2. [Download the newest version and start it](install.md). It finds your site by itself.

If your computer starts Componentor by itself, [change the path in your own file](#from-version-010) too.
<!-- always -->

## From version 0.1.0

It can't update itself yet, so do this once by hand. After that, new versions come as above.

1. [Make a backup](backup-and-upgrade.md#make-a-backup).

2. Stop your site: press Ctrl and C in the window where it runs.

3. [Download the new version and start it](install.md), as you did the first time. It finds your site by itself, makes a copy of the database, and brings it up to date.

You can delete the folder of 0.1.0 when everything works.

**If your computer starts Componentor by itself,** with systemd on Linux or launchd on a Mac, it still starts the old file. Change the path in your own file to the new one, `componentor-{version}/componentor-server`, and let the system read it again. You only do this now: the program that you start then runs whichever version the site uses.

- **systemd:** change the line `ExecStart=`. Then run `systemctl daemon-reload` and `systemctl restart` with the name of the service. Let `User=` be the user that the folder with the site belongs to, and not root. Leave `Restart=on-failure` or `Restart=always` there, so that the site starts again after a crash.
- **launchd:** change the path under `ProgramArguments`. Then run `launchctl bootout` and `launchctl bootstrap` for the file.

## With Docker

A container can't replace itself. The tag `0.2` always has the newest small update of 0.2, and a tag such as `0.2.0` never changes. The page **Updates** tells you when there's something new, and has the commands. Get the new image, remove the old container, and start it again with the same volume and settings:

```sh docker
docker pull {image}:{version}
```

```sh docker
docker stop componentor
docker rm componentor
docker run -d --name componentor --restart unless-stopped -p 127.0.0.1:8000:8000 -v componentor:/app/storage -e APP_URL=http://localhost:8000 {image}:{version}
```

If you changed the last line when you installed, change it in the same way here.

## Turn it off

On the page **Updates** there are two switches: one for installing small updates by themselves, and one for asking whether there are new versions. Then you don't hear about security problems either, so look at componentor.com now and then.

To turn the asking off for everything on a server, start Componentor with the setting `COMPONENTOR_UPDATES=off`.

## What GitHub sees

About four times a day, your site gets a small signed list of our versions from GitHub. The request says nothing about your site. When the site downloads a new version, the address says which version and which kind of computer. As with every download, GitHub sees the IP address of the server. Nothing is asked before your site is set up.

## If something doesn't work

### It says that root doesn't run the programs there

The folder of the site belongs to another user, and that user could have root run anything. Start Componentor as the user that it names, or change `User=` in the file for systemd.

### The page says that a version was withdrawn

We found something bad in it after it came out. The page says what, and which version to use instead. If there's a small update without it, that installs itself within about an hour.

### The page says that it doesn't get to see a new version

Something between your server and GitHub gives it an old list. Ask whoever runs the network, or [download the new version](install.md) and start that.
