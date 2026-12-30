# 0008: The first test version

- **Status:** Approved by the founder on 2026-12-23, with three changes: pictures are built before the release, the source code opens on a date of its own, and installations contact us so that we can count them. The details of the third (Decision 17) were approved the same day, and its words on 2026-12-24, together with a plan for the source code (Decision 8) and a certificate for the Mac program (Decision 5). On 2026-12-25 the founder approved opening before the rest of the list in Decision 20 is done, the source code as one commit (Decisions 9 and 10), and the text about the name and the logo.
- **Date:** 2026-12-23
- **Scope:** The first version of the CMS that people can download, install and try: what it has, how they get it, what we promise about it, and what must be done first. It is step 7 in 0006. Accounts on componentor.com (0003) are separate, and nobody needs one to download.

**How to read it:** **Decided** points come from earlier records. Everything else is a recommendation with its reason, and an alternative where there is a real one. **Unverified** claims must be tested or looked up before we rely on them. The founder's answers to the six choices are at the end.

**In short:** the CMS can already set up a site, write and publish pages, and let an AI tool edit them. The test version makes that something other people can install. Pictures come first, because people would miss them at once (the founder's decision). The rest of the work is trying it with real AI tools, packaging, backup, a guide, and preparing the source code.

---

## Decided earlier

- A public test version comes after a security review (0006, step 7). The reviews of sign-in and of AI and content are done, and their findings are fixed.
- Everything is MIT (0001, Decision 2), except the name and the logo ([TRADEMARK.md](../../TRADEMARK.md)). The download page says that the source code isn't public yet, and that it will be linked from there when it is.
- Test versions can upgrade. Going back isn't promised before 1.0 (0001, Decision 82).
- What people see on componentor.com is shown to the founder first.

## What it is

1. **For people who are curious, not for real websites yet.** The download page, the guide and the dashboard all call it a test version. *Why:* it has no menus, themes or plugins, and we want honest first impressions.
2. **It has what is built today, and pictures (decided by the founder).** Pictures get a record of their own before they are built.

   | In the test version | Not yet |
   |---|---|
   | Setup in English or Norwegian, sign-in with a passkey, users and roles | Google, GitHub and Apple sign-in to a site |
   | Posts and pages: write, preview, publish, history, undo | Scheduled publishing |
   | Pictures in pages, and a media library | Video, and editing pictures beyond what their record says |
   | Connecting AI tools, marked AI changes, the live view | Menus and categories in the dashboard |
   | The Event log and the API | The website builder, themes and plugins |
   | SQLite, PostgreSQL, MySQL and MariaDB | Translation buttons, statistics, emails from a site |

   *Why pictures first:* they are the first thing people would miss. *The price:* the release comes later. We had recommended the other order.
3. **The number is 0.1.0,** then 0.2.0 and so on. Each has a list of what changed, written for people.

## How people get it

4. **Two ways, both free and without an account:**

   | Way | For | Works on |
   |---|---|---|
   | One program to download and start | Trying it on your own computer | Mac and Linux |
   | A container image | A server with its own address, and Windows through Docker | Intel/AMD and ARM |

   The program keeps everything in one folder and uses SQLite, so nothing else must be installed. It prints the setup link when it starts.

   *Why not a Windows program:* the CMS has never been tested on Windows. It can come later. The desktop app (0001, Decision 15) is something else and stays planned.
5. **On a Mac the program must be signed and approved by Apple,** or the Mac warns against opening it. It takes a certificate from the company's Apple developer account. The founder approved on 2026-12-24 that a certificate of the kind "Developer ID" is made. *Alternative:* only the container image for the first version.
6. **The files and the image are published on GitHub.** *Why:* people look for open-source software there, and it can hold both. Looked up on 2026-12-24, in GitHub's own documentation:
   - **Testing is free** for public projects on GitHub's usual machines: Linux on both kinds of processor, and Mac. The free plan runs 20 jobs at once, and 5 of them on a Mac. A job can take 6 hours.
   - **Files can be large.** Each must be under 2 GiB, a release can have 1,000, and there is no limit on how much people download.
   - **The image is free** as a public package. GitHub says that the container registry is "currently free", and promises a month's notice before that changes. A new package starts as private, and a public one can't be made private again.
   - *Not found:* whether space for files that one job leaves to the next is free for public projects. The free plan has 500 MB.
   - **How the first ones get there (changed on 2026-12-25, not yet seen by the founder):** they are built and signed on our own Mac, and [release/publish.sh](../../release/publish.sh) puts them there. *Why:* `.github/workflows/release.yml` has never run, and would need the certificate as a secret on GitHub. The script says what it would do, and does it only when asked. It refuses files that aren't from the commit of the tag, or a Mac program that Apple hasn't approved. It ends with a draft that a person publishes. `.github/workflows/image.yml` then puts the image in its place, from the same files, with a key that GitHub gives that job alone.
7. **Every file has a checksum. A proof of which source code it was made from comes later (changed on 2026-12-25, not yet seen by the founder).** The files of the first version have only checksums, because GitHub makes a proof only for what is built there. The guide and the download page promise none. The rest of this point is for when the files are built on GitHub. GitHub can make such a proof, for files and for images (looked up on 2026-12-24). For a public project it stands in a public log that can't be changed, and anybody can check it with GitHub's own tool. It proves where a file comes from, not that it's safe to use. It isn't safe against quantum computers. Our own signature, which is (0001, Decision 51), comes together with updates from the dashboard. Until then nothing updates itself, so no site trusts a signature on its own. The guide has the checksum as a step that people can leave out.

## The source code

8. **The source code opens on a date that the founder sets (decided by the founder).** It doesn't follow from the release by itself. We prepare everything beforehand, so that the date only takes a yes. **On 2026-12-24 the founder decided to plan for the same day as the download.** The founder is asked again before anything is published. **On 2026-12-25 the founder approved that it opens** on the same day, at the address in Decision 10 and with one commit.
   - **If the download comes first,** the download page says that the source code isn't public yet, and gives the date once there is one. The proof in Decision 7 then can't point to code that people can read, so the files have only checksums until it opens.
   - The files must then be published somewhere people can reach while the repository is closed. That is settled in step 4.
9. **The public repository starts with a fresh history:** one first commit with everything as it is that day. The old history stays private. *Why:* four early commits have details about our own servers. Going through 280 commits is slower and less safe than starting over. *Alternative:* rewrite the old history and check every commit.
10. **It lives at `componentor/componentor` (approved by the founder on 2026-12-25),** and the old project there is renamed and archived, not deleted. **Done:** the old one has another name and is archived, and a new one, empty and private, has the address.
11. **Other people's code never runs on our own machines.** Suggested changes are tested on GitHub's machines, without any of our secrets.
12. **Before it opens:** search all files for secrets and private addresses, check the licenses of everything we include, and add how to report a security hole and how to contribute.

## What we promise

13. **Your content can always move to the next test version.** Every release is tested by upgrading from each earlier test version, on all four databases, and comparing the content.
14. **A copy of the database is made before every upgrade** when the site uses SQLite. With the other databases, the guide shows how, and the program asks for a confirmation that a copy exists. *Why the difference:* a SQLite database is one file. The others need their own tools.
15. **There is a command to back up and a command to restore a SQLite site,** with its pictures. They are tested together. *Why:* a backup nobody has restored may not work.
16. **Only the newest test version gets security fixes.**
17. **An installation contacts us once a day, so that we can count it (decided by the founder).** *Why:* otherwise we don't know whether anybody uses it, or how many have an old version. **Details (Approved on 2026-12-23):**
    - **It sends two things:** a random number made for this only, and the version. Never the site's address, title, content, users or settings.
    - **It gets one thing back:** the number of the newest version. The dashboard then tells administrators when there is a newer one. Nothing is installed by itself.
    - **We don't store the IP address** the call comes from, as for visitors to componentor.com. We keep each number with the day we first and last heard from it, and its version. It's deleted 90 days after the last call. Totals are kept.
    - **It's on from the start, but nobody is surprised.** Setup has a switch for it, and nothing is sent before setup is finished. **On 2026-12-27 the founder asked for a shorter and more general text,** so the switch says “Share basic usage data”, and exactly what that is stands behind a link, in the guide, and in the settings. The same switch is in the settings. `COMPONENTOR_CONTACT=off` turns it off for the whole server. *Alternative:* off until somebody turns it on. That asks less of people's trust, but few would turn it on, so the count would say little.
    - **Never** from `cargo dev`, tests or a restored copy that hasn't been started as a site.
    - **If we can't be reached,** nothing on the site is slower, and nobody sees an error.
    - **The count is a floor, not the truth:** some turn it off, and a site that is moved without its database counts twice.
    - **The privacy policy and the guide say all this.** The founder approved the words in both languages on 2026-12-24, and that it's on from the start with the switch in the setup. They are built in, and not published yet: they show from the day in `COUNTING_WORDS_FROM`, which also becomes their date.
    - **The order:** on the day of the download the words are published, with a notice to account holders. Then `INSTALLATIONS_OPEN` is turned on, and then the program can be downloaded. `INSTALLATIONS_OPEN` does nothing before the day of the words.

## Telling us what's wrong

18. **Problems and ideas go to GitHub,** with a short form. Security holes go to a private channel there, or to the contact address, never to the public list.
19. **The Event log and the version number can be copied from the dashboard,** without content, names or addresses, so that a report is useful and safe to share.

## Trying it for real first

20. **A person goes through one fixed list.** Nothing was to be released before it passed. **Changed by the founder on 2026-12-25:** the download opens before the rest is done, as long as the download page says what hasn't been tested. The rest is tested afterwards, and a line on the page moves when it is.

    **Done:** Claude Code. **Not yet:** everything else here.
    - **Claude, ChatGPT and Gemini:** connect each to a site with a public HTTPS address and make the same ten changes, such as "close at 14 on Saturdays". Undo them. Gemini needs an account in the US, so it may have to wait. The website then says so.
    - **Claude Code** with a site on the same computer.
    - **Devices:** a real iPhone and an Android phone, a security key, and an authenticator app.
    - **A screen reader:** set up a site and publish a page.
    - **Behind a real proxy with HTTPS,** which has never been tried.
    - **Somebody who hasn't seen it before** installs it with only the guide. What they stumble on is fixed.
21. **The test site is ours, separate from customers and accounts,** at an address of its own. It's used for these tests only and isn't open to others. *Alternative later:* a public site that anybody can play with and that is reset every hour. It needs its own protection against misuse.

## The guide

22. **Four short pages on componentor.com:** install it, publish your first page, connect an AI tool, and back up and upgrade. In English first. Every command is run by a test, so the pages can't go out of date. The larger documentation (0001, Decision 81) comes later.

## Testing

23. As everywhere: all four databases, three browsers and accessibility checks. In addition:
    - **The files that people download** are the ones tested, on a clean Mac and a clean Linux machine, and with the image on both kinds of processor.
    - **From nothing to a published page,** automatically, for every release.
    - **Upgrade, back up and restore,** also when it's stopped halfway or the disk is full.
    - **A security review** of installing, upgrading and restoring, because those parts are new.

## Build steps

Each step ends with something the founder can see or try.

1. **Pictures,** after a record of their own. *You can:* put a picture in a page.
2. **Try the real AI tools** on our own test site. *You see:* Claude changing a page on a real site. This starts early, because it can show that something must be rebuilt.
3. **Backup, restore and upgrade,** pictures included. *You can:* break a test site and get it back. Built; [record 0010](0010-backup-and-upgrade.md) has the choices and the founder's answers.
4. **The program and the image,** and the daily call that counts installations. *You can:* download it on your Mac and publish a page. Built, and Apple accepted the signed Mac program on 2026-12-25; see "What step 4 became".
5. **The guide.** *You can:* follow it. Built, and closed until the download opens; see "What step 5 became".
6. **The public repository,** prepared but not open. *You see:* exactly what will become public, and you set the date.
7. **The security review,** and what there was time for of the list in Decision 20. The rest comes after the opening.
8. **The new download page,** shown first. The download and the source code open on the same day, on the founder's yes. Built, and closed.

Steps 1 and 2 can be done at the same time, and so can 5 and 6. None of them stands in the way of opening registration on componentor.com.

## What step 4 became

24. **Whoever starts the program with nothing set up gets a site.** It makes the folder `Componentor` in the person's home folder, or uses the one that `APP_BASE_PATH` names, as in the image.
    - **Everything is in `storage/` there:** the database, the pictures, and `settings.env` with the site's key, which only its owner can read. So one volume is enough for a container. Environment variables count for more than that file.
    - **It brings its own database up to date when it starts,** after the copy that Decision 14 asks for. *Why:* whoever downloads a new version starts it, and shouldn't need to know a second command. With another kind of database it stops and asks for the copy first.
    - **It's reachable only from the same computer** until somebody sets `SERVER_HOST`.
    - **`--port` is remembered** once the port is the site's and before the first request is answered, or links from `login` would lead to the wrong port. One that another program has is never remembered. *(Until 0.7.0 it was remembered a moment after the first answer.)*
    - **`--help` shows Componentor and the commands that people need.** `list` has all of them, also the framework's own for developers.
    - **A lost key is never replaced by itself.** The program says which file it belongs in.
    - **None of this happens when `DATABASE_URL` is in the environment.** Then the server is set up as before, and nothing changes for those that run already. Settings in a `.env` where somebody happens to stand are never read otherwise, because the file could belong to another project.
25. **The number for counting belongs to the place, not to the content.** A restore never takes it from the backup.
    - *On a site that is there,* the number and the choice of that site stay. Going back to a backup doesn't make a new installation, and can't turn on again what somebody turned off.
    - *Where there was no site,* the choice in the backup stays, and it gets a new number when it's started as a site. The old site may go on elsewhere, and one number for both would count two as one. *The price:* a site that moves to a new server is counted twice until 90 days have gone.
    - *A copy of the whole folder* has the same number, and is counted as the same one.
    - *A site from before there was a choice* isn't counted until somebody turns it on. Nobody there has seen the words. A yes in a backup that it restores doesn't change that. The same goes for a site that was too damaged to say what was chosen.
    - *Turning it off and on again* keeps the number.
26. **How it's sent:** within an hour after the choice, and then at that time each day, so that the calls are spread out. Of several copies of a server, one calls. It takes at most ten seconds in the background, over HTTPS, follows no redirects, and reads at most 200 bytes. The answer must be three numbers with dots, or it's ignored.
27. **How it's received on componentor.com:** an address that answers like any other that doesn't exist, until `INSTALLATIONS_OPEN` is true. `NEWEST_VERSION` is what installations hear, and is set after a version can be downloaded.
    - *Limits:* 300 calls an hour and 50 new numbers a day from one IP address, and 20,000 new numbers a day altogether. The address is counted as a keyed hash for a day, as for signing in (0003, Decisions 29 and 31).
    - *A limit only ends the counting (changed after a security review on 2026-12-25).* Whoever is over one still hears the newest version. *Why:* a stranger could otherwise use up a limit, and keep other sites from hearing about security updates. Each copy of the app remembers in its memory who is over a limit, and until when. So a flood from one address costs the database nothing after its 300 calls in an hour.
    - *Only days are stored,* never the time of a call.
    - *Anybody can make up calls,* so the numbers can be too high as well as too low.
    - Staff see the numbers at `/staff/installations`.
28. **What can be copied for a report (Decision 19)** has the version, the kind of database, the operating system and processor, and the last 200 events. People, tools and entries are numbered in the order they come. Only words that the program itself uses for what happened are let through. It's in English, because we read it.
29. **The image says so when it has no volume:** in the log at each start, during the setup, and to administrators. It also notices a folder in Kubernetes that is deleted with the pod. *Why it starts anyway:* somebody who only wants to look needs no volume. *Why there is no `VOLUME` line in the Dockerfile:* Docker would make one without a name, which looks as if it lasts and is left behind after the next upgrade. Everything but `storage/` can be read-only.
30. **[release/build.sh](../../release/build.sh) builds everything from one commit:** one program for both kinds of Mac (from macOS 11), one for each Linux processor (from glibc 2.28, so Debian 10, Ubuntu 20.04 and RHEL 8), and an image for each processor. The image has the same program as the Linux file. With them come checksums, and the licenses of everything that is built in. It publishes nothing and signs nothing.
31. **The files themselves are tested,** by [a test that uses them as people do](../../crates/server/tests/browser/program/program.config.js): from an empty folder to a published page with a picture, backup, restore, and an upgrade from an older database. With the image also a lost server that comes back from the two files that somebody kept. On a Mac with both processors, in Debian 10 and 13 with nothing else installed, and with the image, for both processors.

32. **At another address than `APP_URL`, a page says what is wrong.** The framework refuses such requests, so that a false address never ends up in an email, and said only "Bad request". When `APP_URL` is on the same computer, the page shows it. When it's a public address, only the log does: a server's number could otherwise tell a stranger which site is on it. What was asked for is never repeated.
33. **With the program and the image come all licenses,** written by [release/notices.py](../../release/notices.py), also of the font and of the code in C.

**What the founder must decide or supply for step 4:**

| | What | Why |
|---|---|---|
| 1 | The words about counting, in the draft for the policy and the terms | **Approved on 2026-12-24.** Nothing is counted before they are published, on the day of the download |
| 2 | A certificate of the kind "Developer ID Application", from the company's Apple developer account | Decision 5. **Approved on 2026-12-24, and made.** [release/sign-for-mac.sh](../../release/sign-for-mac.sh) was run with it on 2026-12-25. Apple accepted the program, and the signed one passed the whole program test. Since 0.6.0 the program needs one exception from Apple's rules, for plugins (0018, Decision 2) |
| 3 | Where people download from while the source code is closed | Decision 8. Only needed if the source code doesn't open on the same day after all. A private repository on GitHub can't give files to everyone. *Suggestion:* a separate public repository there with only the files, or componentor.com |
| 4 | A last yes before the source code, the files and the words are published | Decisions 8 and 17. The founder approved opening on 2026-12-25, and says when. `INSTALLATIONS_OPEN` is turned on after the words and before the first download |

## What step 5 became

34. **The guide is four Markdown files in [docs/guide](../guide/),** built into componentor.com like the terms. Another language is one more file for each page. Its pages are at `/guide/install`, `/guide/first-page`, `/guide/ai-tools` and `/guide/backup-and-upgrade`.
    - **They answer like addresses that don't exist** until `GUIDE_OPEN` is true, and until `DOWNLOADS_FROM`, `IMAGE_FROM` and `NEWEST_VERSION` say where to download from and what. Those settings are the only place that knows. The download page changes together with them, and so do the sentences on the front page and in `llms.txt` that would no longer be true (not yet seen by the founder).
    - **People download with a command, also on a Mac.** *Why:* it's the same for everyone, and doesn't depend on what a browser does with the file. *Alternative:* a button, once the file is approved by Apple.
    - **Every command is run by [a test that follows the guide](../../crates/server/tests/browser/guide/guide.config.js),** in a real terminal, with the files that people download: on a Mac, on Linux and with the image. What the guide says that people see must come up, every name of a button must be on the screen, and Claude Code itself is connected.

## What the last review before the release changed

From a security review on 2026-12-25, not yet seen by the founder. See also Decisions 7 and 27.

35. **What the program makes, only its own user can read:** the database, the pictures and every folder (a umask of 077). *Why:* the database has everyone's email address and all drafts, and other people can have a user on the same computer. Files that are there already keep their rights. Docker, and a program that runs as root, can still copy them.
36. **Both Dockerfiles name the images they start from by digest,** so the same commit is always built from the same parts, and nobody can put another image under the same name. *The price:* somebody must renew them to get fixes, and at the latest before each release. Each file says how.
37. **Known advisories about the packages we use.** `cargo audit` compares them for every change, and fails on a security hole. That a package has no maintainer any more is a warning, and is listed here:

    | Advisory | Package | Who needs it | What we do |
    |---|---|---|---|
    | RUSTSEC-2026-0543 | `chrono` | `s3s` and `s3s-fs`, the S3 server that runs inside the tests. It isn't in the program or in the framework | Nothing until they replace it |

## What this doesn't include

Menus, the builder, plugins, the marketplace, hosting, updates from the dashboard, a Windows program, and the desktop and phone apps. After this version we recommend this order: **menus and themes, then updates from the dashboard.** What testers ask for may change it.

## The founder's answers

On 2026-12-23. Those of 2026-12-24 are in Decisions 5, 8 and 17:

| | Question | Answer |
|---|---|---|
| 1 | Release without pictures? | **No.** Pictures are built first (Decision 2) |
| 2 | A Mac and Linux program as well as the image? | Yes (Decisions 4 and 5) |
| 3 | Open the source code the same day? | **On GitHub, on a date of its own** (Decision 8) |
| 4 | Start the public history fresh? | Yes (Decision 9) |
| 5 | Never contact us? | **No.** Installations contact us, so that we can count them (Decision 17) |
| 6 | A test site of our own with a public address? | Yes, closed to others (Decision 21) |
