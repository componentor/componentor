# 0012: Updates

- **Status:** The founder decided the main points on 2026-12-25; the details are ours and not yet seen.
- **Date:** 2026-12-25. An independent review found faults in it on the same day, and Decisions 5, 6, 8, 10, 12 to 14, 18 and 19 were changed, and 23 to 27 added, before any version had updates. The first one with them is 0.2.0. On 2026-12-26 the founder decided that nobody may notice an update (0001, Decision 86). For that, Decisions 10, 12 to 16, 24 and 25 were changed and 29 to 34 added. They're ours, **not yet seen by the founder**, and true from 0.3.0. 0.1.0 is out without, and people go from there by hand, once.
- **Scope:** How a site hears that there is a new version, what it trusts, how it's installed, and how to go back. For the program on Mac and Linux, and what a container can do instead. Plugins get updates of their own later.

**How to read it:** **Decided** points come from the founder or from earlier records. Everything else is a recommendation with its reason, and an alternative where there is a real one. **Unverified** claims must be tested before we rely on them.

**In short:** versions are MAJOR.MINOR.PATCH. A new patch installs itself at a quiet time. A new minor or major version waits for a click. A site installs only what our own key has signed, whatever GitHub or the network says. The new version starts beside the old one and shows that it works before it gets a visitor. If it doesn't work, or ends again and again soon after, the site goes back by itself. The last three versions are kept.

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
    - *Why:* the terminal, systemd or launchd knows only the starter, which never goes away, so nothing there has to change, and the port stays the same, also while no version runs (Decision 29). systemd sends its signal to stop to every program at once. The version waits for it in one place and stops once, however many come, so that what is in progress isn't cut off. A change of the database doesn't hear it at all and runs to its end. Then the switch waits, and the next start goes on. That is no failure of the version. In a terminal, the first Ctrl+C says so, and the second one cuts the change off, for one that hangs. That counts as interrupted (Decision 13). If the starter itself is killed, Linux ends the change with it. A Mac has nothing like that: the change goes on to its end, and the next start waits for it. And somebody must be left to go back when the new version doesn't work.
    - *Alternatives:* **one program that becomes the new one** (`exec`) is simpler, but nobody is left when the new one ends or hangs. **Replacing the file that the person downloaded** breaks when it isn't ours to write, and on a Mac a program whose file changes is stopped.
    - *The price:* two programs run instead of one, and three for a moment during an update (Decision 34). The starter needs a few megabytes. It isn't updated itself (Decision 33), so it does as little as possible: it never opens the database and never talks to the internet. A program that somebody downloads by hand is a new starter.
    - **Only `serve` chooses.** Whoever downloads a newer program and starts the site with it has chosen that one. It's copied into the folder first, so that the site doesn't depend on the download. Every other command, such as `backup`, is handed to the version that the site uses already and changes nothing about it, also from a newer program. Only `--version` of one that was never chosen answers for itself.
    - **Before each run of a kept program its checksum is looked at,** also on the way back. The server does that too when it shows the page, but reads a program again only when the system says that its file has changed.
11. **The versions are in `storage/programs`,** beside the site, because the program must be able to write there anyway. If it can't, or if the disk has no locks, the page says which folder and what to do, and nothing is tried. A server with settings of its own needs `APP_BASE_PATH` for this.
12. **The steps:**
    1. *While the site runs:* look for room, download beside, compare the size and the checksum, and unpack. Only plain files with names that we expect are unpacked.
    2. Ask the new program which version it is. On a Mac, its signature must also be whole, and from the same company as the one that runs.
    3. If the database changes, wait until no backup is being made. Copy it, and change it while the old version goes on (Decision 30).
    4. Start the new version beside the old one, and ask it for three pages where no visitor comes: whether it's up, the front page and the sign-in. A page that the old version answered with an error right before isn't held against the new one.
    5. Write down that the site uses the new one. Then let it take visitors, and tell the old one to take no more. That one finishes what it has begun, which may take an hour at most (Decision 29), and ends.
    6. If anything fails before that, end the new one and say why. The old one never stopped. A patch that failed isn't tried again by itself.
    7. The new version is on trial from then on (Decision 24).

    **The old way** is for the changes that can't be made like this (Decisions 30, 31 and 33). Wait until no picture is on its way and begin no new ones, stop the site, copy and change the database, start the new version, ask it for its pages, and go back if anything fails. Then the database is changed back too, if changing it had begun.
13. **Each step is written down before it begins.** After a power cut the next start goes on from there. After three interrupted tries it goes back instead. The way back is also begun three times at most. After that the old version starts with the database as it is, and the page says so. Being stopped by a person or the system isn't such a try. On a full disk the site goes on with the old version, and what was fetched is deleted. What came of it is written down as soon as there is room.
14. **A quiet time** is when nobody has changed anything for 15 minutes, no file is on its way, and no backup or migration runs. A patch waits at most 24 hours for the 15 minutes, and at most one hour if something on the way to it fixes a security problem, or if the version that runs was withdrawn. After that it's installed as soon as no file is on its way and no backup or migration runs. Those are never cut off. When it still hasn't been possible after two days, for this or because it can't be downloaded, the menu has a mark and the page says since when. The site stays up. Pictures on their way only count in the old way, because the old version otherwise receives them to the end. *Why wait at all, when nobody notices:* a mistake in the new version does less harm at a quiet time, and somebody who is writing keeps the editor that they have. The editor also keeps what is typed, and saves it again if the site was ever gone.
15. **Several servers with one folder** change one after another. One of them changes the database and takes the new version, and each of the others then starts it beside its own and hands over in the same way. For some seconds, both versions answer. In the old way they stop together, one of them installs, and all start again. **Several servers with one database** each install for themselves. They follow a click on any of them. The first one migrates, and the others find it done.

## Going back

16. **`Go back` starts the version before.** What was written since stays, and nobody notices the change: it's made like an update.
    - **The database stays as the newer version left it.** The minor version before can always use such a database (0001, "add first, remove later"), and the newer one still finishes what it has begun. What only the newer one has a place for stays too, and is there again after the next upgrade. The older one passes over what it doesn't know in the log of changes.
    - *Alternative, and how it was with SQLite until 0.3.0:* `migrate:back`, which sets that aside for 30 days. It changes tables under a version that uses them, so the site must stop.
    - **That is still done in the old way:** when the older version can't use the database, and with SQLite also to a version from before 0.3.0. A copy is made first. The newest version that is kept does it, because only that one knows its own changes.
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
    - **During the trial, the starter starts the version again itself** when it ends with an error. The socket stays open, so whoever comes waits. After the third time it starts the version before. *Why:* somebody who runs it in a terminal has nobody else who would. Requests that were in progress when it ended are lost, as in any crash.
    - Otherwise the starter ends with the number that the version ended with. Whoever started it, such as systemd, decides whether to start it again. Without anybody who does, the site is gone until a person starts it, as after any crash.
    - It's for versions that the site changed to, by itself or by a click. A program that a person downloaded and started isn't left for another one, and neither is a version that somebody went back to.
25. **Going back after that loses nothing that people have written.**
    - **A patch** has no migration, so the database stays exactly as it is.
    - **A larger version that took over while the site ran:** nothing is changed back, on any database, as in Decision 16.
    - **A larger version that was installed in the old way, with SQLite:** the copy from before the update is *not* put back. The database is changed back with `migrate:back`, which keeps what was written and sets aside what only the newer version has a place for, for 30 days. Right before that, a fresh copy is made of all of it. If that fails, such as on a full disk, the database stays as the newer version left it, and the page says so. When `migrate:back` ends with 75, the start ends with 75 too, and the next start tries again. That too is tried three times at most, and doesn't count while the version before can't reach the database either.
    - **With the other databases** nothing is changed back.
26. **A version can be withdrawn.** `release/sign-release.sh --withdraw` puts that into the list, with the reason. No site installs it any more, neither by itself nor by a click or a command. A site that runs it says so in the menu and on the page, and goes to the newest good patch by itself, as fast as for a security problem. If there's nothing newer, the page offers to go back, and nobody is moved back without wanting it: the older one may have the mistake that this one fixed.
27. **A stolen key can't block updates for good.** Whoever has one could sign a list with the highest number there is, and every later list of ours would look old. So each key has numbers of its own. A list may be at most 1000 numbers above the last one from the same key, and never above a million. As soon as a site has heard a list from the next key, it doesn't listen to the one before any more, and a program without the stolen key forgets its numbers. *What stays true:* until a site has the new list, whoever has a stolen key and can answer in GitHub's place can have it install anything.
    - **A clock that was wrong** can't stop the asking either: a next time that is further ahead than any site ever waits counts as now.

## What people are told

28. **The privacy policy says that the software asks GitHub,** from the day in the setting `UPDATE_WORDS_FROM` on componentor.com. That day must have come when 0.2.0 can be downloaded. The terms don't change. The policy that applied before stays readable, at an address with its date. What the download page and the guide say follows the newest version instead.

## Nobody notices

**Not yet seen by the founder.** Decision 86 of 0001 says what must be true. These say how.

29. **The starter opens the socket, and every version gets the same one.** Visitors who come while no version takes them wait in its line instead of being refused.
    - **The new version answers on a private address first,** which only this computer can reach. It takes visitors only when the starter says so. For a moment both take them, as two servers do.
    - **The old one leaves without cutting anybody off.** It says in each answer that the connection ends after it, so no browser sends a request into a connection that is just closing. A quiet connection ends by itself after 75 seconds. Live connections of the dashboard end at once, and the browser comes back with the last thing that it heard, so it misses nothing.
    - **It takes one more request at most on each connection that is open.** Its answer says that the connection ends. Closing without a word would lose a request that is on its way.
    - **Work that moves is waited for:** a save, an upload whose bytes come in, a picture over a slow line. All of that has an end: a page or a save gets 30 seconds (two and a half minutes with SQLite, where it may wait for a change), an AI tool some minutes, and an upload must keep a certain pace.
    - **Somebody who gets something, however slowly, gets all of it.** An answer is only given up when nothing of it has arrived for five minutes. That holds always, not only during updates. The system is asked how much of it is still on its way, on Linux and on a Mac. That it takes no more from the program says nothing: it keeps megabytes for a line that was fast, and one that has become slow takes minutes to empty them. *Why five:* somebody whose program reads slowly has megabytes waiting on their own computer first, and that asks for more only when a good part of them is read. With a few KB a second, that is more than a minute without a sign. *What that can't do:* whoever stops a download for five minutes, or has a line that is dead for that long, has to fetch it again.
    - **An old version has an hour for that,** from when it left. Then it's stopped, and an answer still on its way is cut off after 30 seconds more. In an hour, a line with 28 KB a second brings 100 MB, which is more than any picture that the site takes. *Why there's a limit at all:* somebody could read a little now and then for days. The old version needs memory meanwhile, it may have the mistake that the new one fixes, and the next change waits for it.
    - **The next change waits for the old version to be gone if it changes the database,** or if no person asked for it. Two changes within an hour are rare, and mostly nobody is still there. The page says that what is under way finishes first, and the command says how long that can take. Any other change that a person asks for goes ahead while one old version is still there. A third one waits, because each needs memory. *Alternative:* cut off whoever still gets something. That was so at first, and it cut off ordinary lines at the second of two quick changes.
    - *Alternatives:* **two sockets on one port** (`SO_REUSEPORT`): when one of them closes, Linux throws away those who wait in its line. **Handing over the socket from version to version:** then nobody has it while neither runs. **A proxy in the starter:** everything would go through a part that never updates.
    - *The price:* a starter keeps the address that its first version chose. A new host or port in the settings counts when the starter starts again.
30. **The old version goes on while the database changes.**
    - **PostgreSQL, MySQL and MariaDB:** only additions, and removing what the old version doesn't use any more. On PostgreSQL, a change that waits for a long reader gives up after 0.8 seconds, lets everybody go first and begins again. Otherwise all others would wait behind it.
    - **SQLite:** reading goes on, on connections that those who save can never take. Saving waits until the change is done, for up to about two minutes. After that it gets an honest answer that it wasn't saved, and the editor keeps what was typed and saves it again (0006). A proxy in front that waits for a shorter time answers earlier, with the same outcome. AI tools wait too, because each call is counted in the database. When somebody was last there, and that they read something, is written down afterwards. So no page waits for that. Usually that is less than a second. Until it's written, the server that they used knows it by itself, so nobody is signed out right after using the site, and no AI tool loses its connection. Another server may not know it yet: a session whose 24 hours without use end in just that moment can end there. Nothing is lost between the copy and the change, because nothing is ever put back from the copy. It's only a safety net.
    - **Each migration that needs the site to stop says so itself.** One that writes existing rows does, unless its author promises that the version before can go on writing meanwhile. So does one that only newer versions can use. Then the change is made in the old way. The new program says which versions can go on beside it, and the site reads that before it begins. The page says beforehand that visitors may wait. [docs/migrations.md](../migrations.md) has the rules for authors.
    - *Alternative:* never allow such a migration. But some changes need it, and a rule that can't be kept is broken in secret.
31. **Two versions at once are like two servers with one database,** which the site could do already. What that means for each part:
    - **Locks** of the backup and of changes to the database are held by whoever does it, for both. Two new locks in `storage/programs` have one starter at a time change the version.
    - **Work at set times** begins in the new version only when it takes visitors, and ends in the old one when it's done. Both may do it for a while. Each such job takes its turn in the database, or does nothing the second time.
    - **What is kept in memory** is only what can be read again. Changes are noticed through the log in the database, so an open page hears what somebody does in the other version.
    - **Sessions, limits for each person and counters** are in the database. So signing out, taking away a role and disconnecting an AI tool count at once in both versions, and no limit is doubled. What somebody reads in the dashboard is counted in the other version a moment later. The limit for how many pictures are worked on at once is for each version, so for a moment there can be twice as many.
    - **Email:** the CMS sends none yet. When it does, each email must be taken by one server in the database before it's sent.
    - **The quiet time** stays as it is (Decision 14).
32. **When something goes wrong,** this is what visitors notice.

    | What happens | What visitors notice |
    |---|---|
    | The new version doesn't start, doesn't answer or can't change the database | Nothing |
    | Somebody clicks Go back | Nothing |
    | The new version crashes on trial | The requests that it was working on are lost. Others wait for the next start. What the version before is still doing goes on, also after the third time |
    | It ends with 75 (Decision 24) while on trial | They wait while the starter looks for the reason |
    | The power goes, at any step | The site is gone until the computer is back. Then the version that was used last starts first, and the change goes on beside it |
    | An older starter with the same folder changes the version | They wait until it's done |
    | A change in the old way, to 0.3.0 or newer | They wait until the database is changed, mostly some seconds. A request that is just arriving when the site stops can be lost, as at any stop |
    | A change to or from a version before 0.3.0, or with a starter from before 0.3.0 | The site is gone until the database is changed: mostly some seconds, and longer with a long Event log |

    **The starter watches what serves, at every moment:** also while it tries a new version, while a long change runs, and while another starter with the same folder leads. If the site ends with an error, it's started again, and the change goes on beside it. The first time that happens at once, also when it hadn't come as far as listening. If it ends again soon, the starter waits a second, then twice as long each time, up to a minute, and says in the log how the site ended. After the site has run for a minute, the next time is the first again. Only one that was stopped on purpose stays away until the change is over. **A server that couldn't follow the others** tries again after 5 seconds, then after twice as long each time, up to 5 minutes. Nothing tells it that the reason is gone, so it has to look. While its database is gone, it doesn't try. **A signal to stop** counts at once, also while another starter leads.

    A container is still replaced by hand, with a gap, unless its owner runs two.
33. **A starter from before 0.3.0 isn't replaced.** With it, everything goes on as before, with a short gap. The page **Updates** says why, and what to do: download the newest version once and start the site with it. *Why not replace it:* it's a file that somebody put somewhere, often one that the site can't write to, and systemd or a terminal waits for that very process. A mistake there would leave nobody to go back (Decision 10). **It can also go back after a newer starter has changed the site:** it asks the version that runs to undo the change of the database, and that one leaves it to the newest version on the disk that knows the change. *Alternative:* have it become the new program (`exec`). But the one from 0.2.0 doesn't know how, so it wouldn't help those who have it.
34. **The computer needs room for two.** Measured on a Mac with 0.3.0, built as people get it, and a small SQLite site: the version uses 30 MB when it's quiet and 36 after 2,000 pages, and the starter 9. So an update needs some 30 to 40 MB more for a few seconds, for as long as somebody on a slow line still gets something from the old version (an hour at most, Decision 29), and more on a busy site, or while large pictures are made. When a small server has too little, Linux may end the new version, and then the site stays with the old one. At worst it ends the old one, and then the change goes on without it. *Alternative:* look at the free memory first. But what a system calls free says little, and a wrong guess would keep a site from its updates.
    - **It's the same on Linux and on a Mac:** a program that starts another one can leave it its open files. systemd and launchd know only the starter, so nothing changes for them. A socket that systemd itself opens isn't used.

## What this doesn't do

- **Hosted sites** aren't updated here. We do that for them (0011).
- **The starter's own mistakes** can only be fixed by downloading a new program.
- **Someone who has the server's user** can change the programs on the disk. They could before, too.
- **Windows** has never been tried.

## What was tested

**With visitors (2026-12-26),** on a Mac, with programs made for testing. Nine visitors at once ask for pages, open the dashboard, save, use an AI tool, send a slow picture and hold a live connection. Each asks again within moments, the AI tool about once a second. No request is tried again. Meanwhile the site goes from 0.3.0 to 0.3.1, to 0.4.0 with a new column and an index on the table that all of them use, back to 0.3.1, to 0.4.0 again, and to a stand-in for a version that answers with errors.

| | Requests | Failed | Saves | Lost or doubled | Longest wait for a page | For a save |
|---|---|---|---|---|---|---|
| SQLite | 46,649 | 0 | 900 | 0 | 0.3 s | 0.1 s |
| PostgreSQL | 31,818 | 0 | 755 | 0 | 0.3 s | 0.2 s |
| MySQL | 34,005 | 0 | 812 | 0 | 0.3 s | 0.3 s |
| MariaDB | 34,254 | 0 | 811 | 0 | 0.1 s | 0.3 s |

- **Once more after the review,** while the computer was very busy with other work (18,100, 11,258, 5,799 and 8,780 requests): again nothing failed and nothing was lost. The longest wait was 2.8 s, for a save on MariaDB.
- **A SQLite database that changes for 45 seconds,** made by holding its lock: three saves waited until it was done and were kept once each. 1,132 pages were read meanwhile, also in the dashboard, each within half a second. With 25 saves at once and 10 seconds, the same.
- **What the review found,** each with a test in `no-gap.updates.js`: a visitor who never reads an answer, a site that is killed while its starter tries a slow version, changes the database for long, or waits for another starter, a stop meanwhile, and a server that couldn't follow at first.
- **What somebody loses** counts at once in the version that is leaving: a disconnected tool, a role and a sign-out. The limit for a tool is one for both versions. Of two copies of the server, one calls home, asks for versions and sends each email of componentor.com.
- **The real 0.2.0, 0.2.1 and 0.2.2 as the starter,** with the files that people downloaded, to 0.3.1 and 0.4.0 and back again, also after a newer starter had changed the site. Two servers with one folder were only tested without visitors for these.
- **What the second review found,** each with a test in `again.updates.js`: slow downloads that were cut off, a site that ends again before it listens, a version that crashes three times while the one before still gets an upload, and the two ways in which changes stayed in SQLite's log. On Linux, downloads with 60, 20, 10 and 4 KB a second arrived whole, also after some megabytes at full speed, and from far away (25 MB in 17 minutes). On a Mac, one with 100 KB a second arrived whole while the version changed four times. After each of three crashes, the site was back within half a second, and the upload went on.
- **From 0.2.2 to 0.3.0 with a long Event log (2026-12-27),** which gets its marks then (0006). With SQLite the site is gone for 13 s with 100,000 lines, and for 103 s with a million, with programs that weren't optimized and on a very busy computer. **Two servers with one database,** where one goes on with 0.2.2 while the other changes a million lines: no visitor waited longer than 0.4 s, and nothing failed or was lost. A save waited for up to 27 s on PostgreSQL, 18 on MySQL and 11 on MariaDB, and on PostgreSQL a page of the dashboard did too. A request has 30 seconds there, so with a much longer log, saves would be refused, and the editor would try them again.
- **An hour of leaving** was only tested with a shorter time, in the starter's own tests.
- **A Mac looks through each new program before its first start,** one after another, which took 2 to 7 s each for the large ones of these tests. So a new version starts a little later there, while the one before goes on.
- **A site that stops leaves all of its SQLite database in one file,** also when two versions of it stop at the same moment. SQLite empties its log (`-wal`) when the last program closes the database, and of two that close at once, neither is the last. So they close one after another, with a lock on the folder. A visitor who doesn't read is cut off when the time for a stop is over, and then the database is closed. Before, it stayed open. Until 0.3.0, the last changes could stay in the log, which whoever copied only the database missed. After a program was killed they still can, until the site starts again. Tested with 280 stops right after a change on Linux, and 240 on a Mac.
- **In an earlier run** nothing failed or was lost either, but the longest wait was 0.9 s, on PostgreSQL.
- **The database was small,** so its changes were quick. A large one takes longer, and saving waits as long. The computer was busy with other work.
- **Once more with everything that 0.3.0 has (2026-12-27),** the same nine visitors: 31,159 requests on SQLite, 29,493 on PostgreSQL, 23,971 on MySQL and 24,851 on MariaDB. None failed, and nothing was lost. The computer was very busy, and the longest wait for a page was 1.9 s and for a save 3.0 s.
- **On Linux arm64** in Docker, the same with SQLite: 34,384 requests, none failed, and the longest wait was 0.9 s. The other databases weren't tested with a program on Linux.
- **What the last tests found (2026-12-27),** each with a test: a new version that couldn't reach its database made a starter wait for itself, so the site stayed away until somebody started it again. A backup that replaces an earlier one did the same. And somebody who used their session just when its 24 hours were over could be signed out. So could somebody who used it again while an earlier use still waited to be written down, about 24 hours after that earlier one: the later use was forgotten.
- **In the old way** with SQLite, some hundred visitors came one after another, several times. None was refused, and the longest wait was 1.6 s. In one run, two requests that were just arriving when the site stopped were lost (Decision 32).
- **Not tested:** a computer with too little memory, a long line of visitors on a site with very many, and a proxy in front while the version changes.

**Before that (2026-12-25):**

- **With real programs and a release server on the same computer,** on a Mac and on Linux arm64 in Docker: 0.2.0 to 0.2.1 by itself, to 0.3.0 by a click and by a command, and back. The page in Chromium, Firefox and WebKit. `crates/server/tests/browser/updates` has all of it.
- **From the real 0.1.0,** the program for the Mac that was published, to 0.2.1 by hand, back to 0.1.0, and on to 0.3.0.
- **What goes wrong:** a power cut in each step, a stop in the middle of a change of the database, a full disk, a failed change of the database, a version that ends, answers with an error, or ends again and again after it worked, a program that somebody changed, two servers with one folder, one of which ends the trial, a database, an address and a file that can't be reached, a version that broke its own way to the database, a change of the database that hangs, a starter that is killed meanwhile, and a folder that belongs to another user than root.
- **The ten minutes** with a clock that the test controls.
- **The scripts that sign and publish,** from start to finish, with stand-ins for GitHub, Apple and the keychain, and keys that were thrown away.
- **Not tested:** the real GitHub, `image.yml` with a tag for a minor version, a program that Apple has approved, and Linux on x86-64. **systemd and launchd themselves** aren't either. systemd doesn't start in a container without extra rights. The tests send the same signals to the same programs instead.
- **On Linux a site needs the system's list of certificates** (the package `ca-certificates`), as every program does that uses HTTPS. Without it, the log and `update` say so.
