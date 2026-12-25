# 0012: Updates

- **Status:** The founder decided the main points on 2026-12-25; the details are ours and not yet seen.
- **Date:** 2026-12-25. An independent review found faults in it on the same day, and Decisions 5, 6, 8, 10, 12 to 14, 18 and 19 were changed, and 23 to 27 added, before any version had updates. The first one with them is 0.2.0. 0.1.0 is out without, and people go from there by hand, once.
- **Scope:** How a site hears that there is a new version, what it trusts, how it's installed, and how to go back. For the program on Mac and Linux, and what a container can do instead. Plugins get updates of their own later.

**How to read it:** **Decided** points come from the founder or from earlier records. Everything else is a recommendation with its reason, and an alternative where there is a real one. **Unverified** claims must be tested before we rely on them.

**In short:** versions are MAJOR.MINOR.PATCH. A new patch installs itself at a quiet time. A new minor or major version waits for a click. A site installs only what our own key has signed, whatever GitHub or the network says. If the new version doesn't work, or ends again and again soon after, the site goes back by itself. The last three versions are kept.

---

## Decided

- **A patch installs itself. A minor or a major version waits for a click,** and one can go back to the version before (the founder, 2026-12-25). This changes 0001, Decision 82, which let only security fixes install themselves.
- Check, copy the database, migrate, switch, and go back by itself if something fails. Three versions are kept. A container can't replace itself (0001, Decision 82).
- Files are signed with Ed25519 and ML-DSA-65 together (0001, Decision 51).
- With SQLite the program copies the database itself. With PostgreSQL, MySQL and MariaDB a person must say that there is a copy (0010, Decisions 13 and 15).

## Finding out

1. **A site asks for one small file: the signed list of our releases.** Four times a day, each site at times of its own, chosen at random. It's `releases.json` in the release `updates` at `github.com/componentor/componentor`. The programs themselves are in the release of each version there.
   - **The request says nothing about the site:** no version, no number and no address, only "Componentor". GitHub sees the IP address of the server, as of anybody who downloads something. The page says so.
   - **It has nothing to do with the counting** (0008, Decision 17). A site that isn't counted hears about updates all the same.
   - **Nothing is asked before the site is set up,** and never by a program that was built to work on Componentor.
   - *Why not "latest" at GitHub:* that leaves out test versions, and it can't be changed in one step together with a list.
2. **Two switches on the page:** one for installing patches by themselves, and one for asking at all. Both are on from the start, and the setup says so. `COMPONENTOR_UPDATES=off` turns asking off for the whole server. `UPDATES_FROM` names another place with the same files, for a server that can't reach GitHub. That is safe, because only the signature counts.

## Trust

3. **Our key signs the list, and the list has the checksum of every file.** For each release: the version, the day, what's new, whether it's a security fix, the oldest version that can go straight to it, the release that last changed the database, and the size and SHA-256 of each file. One file holds the list and its signatures, so the two always fit.
4. **Both signatures must be right.** Both are checked by AWS-LC (the package `aws-lc-rs`), which is in the program already for HTTPS, is used very widely, and has been validated for FIPS 140-3. *Alternative:* `ed25519-dalek` and `ml-dsa`. The second hasn't been audited. *The price:* a mistake in one library could touch both.
5. **The keys are in the program, with room for the next one.** Everything in `release/keys` is built in. One list may be signed with any of them. To change the key, sign with the next one, and put another next one into the following release. A stolen key can only be taken out by a release that no longer has it, and Decision 27 says what it can do until then. The script that signs looks into each program that people will get, and stops unless it has exactly the keys in `release/keys`.
6. **An old list is refused.** Each list has a number that only rises, and a site never goes below the highest it has seen from the same key. *What that can't see:* somebody who can keep the newest list away from a site. So the page shows how old the list is and when the site last got one. A site that is counted also hears the number of the newest version from componentor.com. If it knows of one before it asks for the list, and the list then doesn't have it, the page and the menu say so.
7. **Never to a lower version by itself.** Only a person can go back, and only to a version that is kept on the disk, whose signature was checked when it came.
8. **The private key is on one Mac, in the login keychain,** and never in the repository or at GitHub. [release/sign-release.sh](../../release/sign-release.sh) signs there. The Mac asks before it hands the key out. The script builds what it needs before that, so that no package's code runs while it has the key.
   - **The order is draft, sign, publish, list.** `release/publish.sh --publish` makes a draft at GitHub. The signing takes the files *of the draft*, and stops unless they are those that were built here. A person publishes the draft. `release/publish.sh --list` looks once more, sends the list, and gives the image the tag of its minor version.
   - **A withdrawal waits for nothing.** Only versions that aren't in the list that is out are looked at first. So a list that only withdraws something goes out also when ghcr.io is down, or when another release is a draft or gone. What is wrong with the image is a warning after that. One of them is that a tag such as `0.2` stays on a withdrawn version, because no good 0.2 is left to move it to.
   - **componentor.com is told last,** with `NEWEST_VERSION`, when the list is out. The other way round, sites would hear of a version that the list doesn't have, and say that something keeps the list away (Decision 6).

## A patch never changes the database

9. **A release with a patch number may not have a migration.** So a patch needs no copy of the database, can always be undone by starting the version before, and can install itself also with PostgreSQL, MySQL and MariaDB. Checked three times: by a test, by the script that signs, and by the site, which installs no patch by itself that says otherwise. *The price:* a fix that needs a migration must come as a minor version.

## Installing

10. **A small part of the program starts the chosen version and watches it.** The program that a person starts is the *starter*. It runs the version that the site uses, as a program of its own.
    - *Why:* the terminal, systemd or launchd knows only the starter, which never goes away, so nothing there has to change, and the port stays the same. systemd sends its signal to stop to every program at once. The version waits for it in one place and stops once, however many come, so that what is in progress isn't cut off. A change of the database doesn't hear it at all and runs to its end. Then the switch waits, and the next start goes on. That is no failure of the version. In a terminal, the first Ctrl+C says so, and the second one cuts the change off, for one that hangs. That counts as interrupted (Decision 13). If the starter itself is killed, Linux ends the change with it. A Mac has nothing like that: the change goes on to its end, and the next start waits for it. And somebody must be left to go back when the new version doesn't work.
    - *Alternatives:* **one program that becomes the new one** (`exec`) is simpler, but nobody is left when the new one ends or hangs. **Replacing the file that the person downloaded** breaks when it isn't ours to write, and on a Mac a program whose file changes is stopped.
    - *The price:* two programs run instead of one. The starter needs a few megabytes. It isn't updated itself, so it does as little as possible: it never opens the database and never talks to the internet. A program that somebody downloads by hand is a new starter.
    - **Only `serve` chooses.** Whoever downloads a newer program and starts the site with it has chosen that one. It's copied into the folder first, so that the site doesn't depend on the download. Every other command, such as `backup`, is handed to the version that the site uses already and changes nothing about it, also from a newer program. Only `--version` of one that was never chosen answers for itself.
    - **Before each run of a kept program its checksum is looked at,** also on the way back. The server does that too when it shows the page, but reads a program again only when the system says that its file has changed.
11. **The versions are in `storage/programs`,** beside the site, because the program must be able to write there anyway. If it can't, or if the disk has no locks, the page says which folder and what to do, and nothing is tried. A server with settings of its own needs `APP_BASE_PATH` for this.
12. **The steps:**
    1. *While the site runs:* look for room, download beside, compare the size and the checksum, and unpack. Only plain files with names that we expect are unpacked.
    2. Ask the new program which version it is. On a Mac, its signature must also be whole, and from the same company as the one that runs.
    3. Wait until no picture is on its way and no backup is being made. From then on no new ones begin.
    4. Stop the site. Copy the database and migrate it, if the release changes it.
    5. Start the new version, and ask it for three pages: whether it's up, the front page and the sign-in. A page that the old version answered with an error right before isn't held against the new one.
    6. If anything fails, go back and say why. The database is only changed back if changing it had begun. A patch that failed isn't tried again by itself.
    7. The new version is on trial from then on (Decision 24).
13. **Each step is written down before it begins.** After a power cut the next start goes on from there. After three interrupted tries it goes back instead. The way back is also begun three times at most. After that the old version starts with the database as it is, and the page says so. Being stopped by a person or the system isn't such a try. On a full disk the site goes on with the old version, and what was fetched is deleted. What came of it is written down as soon as there is room.
14. **A quiet time** is when nobody has changed anything for 15 minutes, no file is on its way, and no backup or migration runs. A patch waits at most 24 hours for the 15 minutes, and at most one hour if something on the way to it fixes a security problem, or if the version that runs was withdrawn. After that it's installed as soon as no file is on its way and no backup or migration runs. Those are never cut off. When it still hasn't been possible after two days, for this or because it can't be downloaded, the menu has a mark and the page says since when. The site is gone for a few seconds. The editor keeps what is typed and saves it again when the site is back.
15. **Several servers with one folder** stop together, one of them installs, and all start again. **Several servers with one database** each install for themselves. They follow a click on any of them. The first one migrates, and the others find it done.

## Going back

16. **`Go back` starts the version before.** What was written since stays. What only the newer version has a place for is set aside for 30 days, and comes back with the next upgrade.
    - **With SQLite** the changes of the database are undone, after a copy.
    - **With the other databases they stay.** The minor version before can always use such a database (0001, "add first, remove later"), and another server may still run the newer one. *Alternative:* `migrate:back`, with all servers stopped.
    - **After going back, that patch doesn't install itself again.** A later one does.
17. **Before 1.0, going back isn't promised,** only built and tested (0001, Decision 82). The page says to make a backup first.

## Containers

18. **The page shows the new version and the commands,** and has no button. The image gets the tag of its minor version too, such as `0.2`. Whoever pulls `0.2` again gets the newest patch of 0.2, and never 0.3. That tag moves when a version is out, together with the list, and back when one is withdrawn. `rollback 0.2.1` in a container changes nothing. It says the two steps: `migrate:back 0.2.1` with the image that is there now, and then the image `0.2.1`. *Why not do the first one:* the site that runs in the container would go on writing to a database that is older than it is.

## Who and where

19. **Whoever may change the site's settings** may update and go back, after confirming who they are. Turning off the asking or the patches takes the same confirmation, because it leaves the site without what fixes it. Turning them on doesn't. An AI tool can read which version runs and whether another waits, in `get_site`, and has no way to start anything.
20. **Everything is in the Event log:** who started it, what came of it, and the switches.
21. **On the server:** `update`, `update --check` and `rollback`. 0001 called the first one `upgrade`.
22. **What's new is plain text,** in English and, if we write it, in Norwegian. It's never read as HTML.

## Whom it runs, and what counts as proof

23. **Root never runs a program that somebody else can change.** `storage/programs` belongs to the user of the site. If root started a program from there, such as with `sudo componentor-server backup`, whoever gets hold of the site would have the whole server. A checksum doesn't help, because the same user writes the file with the checksums. So when it runs as root, it looks at the program, its folder and every folder above. All must belong to root, and nobody else may write in them, except where only the owner of a file may replace it, as in `/tmp`. Otherwise it refuses, and says which user to run it as. A server that runs as root in such a folder doesn't update itself.
24. **A version has proved itself after it has run for ten minutes in all.** Not when it has answered once: some mistakes come a little later. The time is counted by a clock that only goes forward, and it's written down each minute, so it goes on after a restart. If the version ends by itself with an error three times before that, the site goes back, and never installs that version by itself again.
    - *What doesn't count:* being stopped, a power cut, an ending without an error, and the time before the site listens. They say nothing about the version.
    - **Neither does what is outside the version:** a database that can't be reached or lets nobody in, an address or a port that can't be used, a folder that can't be written, and a full disk. A site that ends because of one of them ends with the number 75, and that is neither an error nor proof. So a database that starts later than the site costs no good version.
    - **But a version can break its own way to the database,** and then it says the same. So the starter looks further when a version on trial ends with 75. It starts the version before on the same settings. If that one doesn't answer either, the trouble is outside, and nothing changes. If it does, the new one is asked once more, because the database may have come back meanwhile. Only if that ends with 75 again does the site go back. The new version isn't given up for that: a patch tries again by itself, at most once a day. The same goes for a version that ends with 75 while it's installed.
    - *What that can't do:* while another server with the same folder runs, nobody looks, because that server would have to stop. And if the new version changed the database so that the older one can't use it, the older one doesn't start, so the site stays with the new one until a person helps.
    - The starter ends each time with the number that the version ended with. Whoever started it, such as systemd, decides whether to start it again. Without anybody who does, the site is gone until a person starts it, as after any crash.
    - It's for versions that the site changed to, by itself or by a click. A program that a person downloaded and started isn't left for another one, and neither is a version that somebody went back to.
25. **Going back after that loses nothing that people have written.**
    - **A patch** has no migration, so the database stays exactly as it is.
    - **A larger version with SQLite:** the copy from before the update is *not* put back. The database is changed back with `migrate:back`, which keeps what was written and sets aside what only the newer version has a place for, for 30 days. Right before that, a fresh copy is made of all of it. If that fails, such as on a full disk, the database stays as the newer version left it, and the page says so. When `migrate:back` ends with 75, the start ends with 75 too, and the next start tries again. That too is tried three times at most, and doesn't count while the version before can't reach the database either.
    - **With the other databases** nothing is changed back, as in Decision 16.
26. **A version can be withdrawn.** `release/sign-release.sh --withdraw` puts that into the list, with the reason. No site installs it any more, neither by itself nor by a click or a command. A site that runs it says so in the menu and on the page, and goes to the newest good patch by itself, as fast as for a security problem. If there's nothing newer, the page offers to go back, and nobody is moved back without wanting it: the older one may have the mistake that this one fixed.
27. **A stolen key can't block updates for good.** Whoever has one could sign a list with the highest number there is, and every later list of ours would look old. So each key has numbers of its own. A list may be at most 1000 numbers above the last one from the same key, and never above a million. As soon as a site has heard a list from the next key, it doesn't listen to the one before any more, and a program without the stolen key forgets its numbers. *What stays true:* until a site has the new list, whoever has a stolen key and can answer in GitHub's place can have it install anything.
    - **A clock that was wrong** can't stop the asking either: a next time that is further ahead than any site ever waits counts as now.

## What people are told

28. **The privacy policy says that the software asks GitHub,** from the day in the setting `UPDATE_WORDS_FROM` on componentor.com. That day must have come when 0.2.0 can be downloaded. The terms don't change. The policy that applied before stays readable, at an address with its date. What the download page and the guide say follows the newest version instead.

## What this doesn't do

- **Hosted sites** aren't updated here. We do that for them (0011).
- **The starter's own mistakes** can only be fixed by downloading a new program.
- **Someone who has the server's user** can change the programs on the disk. They could before, too.
- **Windows** has never been tried.

## What was tested (2026-12-25)

- **With real programs and a release server on the same computer,** on a Mac and on Linux arm64 in Docker: 0.2.0 to 0.2.1 by itself, to 0.3.0 by a click and by a command, and back. The page in Chromium, Firefox and WebKit. `crates/server/tests/browser/updates` has all of it.
- **From the real 0.1.0,** the program for the Mac that was published, to 0.2.1 by hand, back to 0.1.0, and on to 0.3.0.
- **What goes wrong:** a power cut in each step, a stop in the middle of a change of the database, a full disk, a failed change of the database, a version that ends, answers with an error, or ends again and again after it worked, a program that somebody changed, two servers with one folder, one of which ends the trial, a database, an address and a file that can't be reached, a version that broke its own way to the database, a change of the database that hangs, a starter that is killed meanwhile, and a folder that belongs to another user than root.
- **The ten minutes** with a clock that the test controls.
- **The scripts that sign and publish,** from start to finish, with stand-ins for GitHub, Apple and the keychain, and keys that were thrown away.
- **Not tested:** the real GitHub, `image.yml` with a tag for a minor version, a program that Apple has approved, and Linux on x86-64. **systemd and launchd themselves** aren't either. systemd doesn't start in a container without extra rights. The tests send the same signals to the same programs instead.
- **On Linux a site needs the system's list of certificates** (the package `ca-certificates`), as every program does that uses HTTPS. Without it, the log and `update` say so.
