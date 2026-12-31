# 0010: Backup, restore and upgrade

- **Status:** Approved by the founder on 2026-12-24, with the answers to four questions as recommended. What was added after that is **Proposed**, and listed under "Added later". Everything is built as described, except what is marked as not built.
- **Date:** 2026-12-23
- **Scope:** Step 3 in 0008: a command that backs up a SQLite site with its pictures, one that restores it, and a copy of the database before every upgrade. Backups from the dashboard and backups on a schedule are not part of it.

**How to read it:** **Decided** points come from earlier records. Everything else is a recommendation with its reason, and an alternative where there is a real one. The founder's answers are at the end.

**In short:** `backup` puts the whole site into one file while it runs. `restore` checks all of that file first, and then puts it in the site's place in one step. The site that was there is kept until you say that it can go. Before an upgrade, a SQLite site copies its own database. With other databases, the program asks whether you have a copy.

---

## Decided earlier

- A copy of a SQLite database is made before every upgrade. For other databases, the program asks for a confirmation that a copy exists (0008, Decision 14).
- One command backs up a SQLite site with its pictures, one restores it, and they are tested together (0008, Decision 15).
- Going back a version isn't promised before 1.0, but every migration has a way back (0001, Decision 82).
- What is stored under a picture's key never changes, and every key is long and random (0009, Decision 18).

## Backing up

1. **`backup` makes one file, while the site runs.** Without a name it goes into the folder `backups` beside the database. `backup /safe/place/site.tar` puts it elsewhere. Inside the site's own folders it can only be there or in `storage/backups`, and both are made when they're missing. Any other folder must be there already, because a missing one is more likely a disk that isn't connected. It never replaces a file unless you add `--overwrite`, and even then only an earlier backup of the same site (Decisions 19 and 20).
2. **The file is an ordinary tar file,** so nobody needs Componentor to get at what is theirs:

   | Name | What |
   |---|---|
   | `backup.json` | what it is: the version of the format (1), what it holds, which version of Componentor it's from, when it was made, and the number of a SQLite site (Decision 21) |
   | `database.sqlite` | the database |
   | `media/<key>/<name>` | every picture: the original and its copies |
   | `checksums.sha256` | the SHA-256 of each file, in the form that `shasum -a 256 -c` reads |

   *Why not packed smaller:* pictures are packed already, and a plain file can still be read when part of it is damaged. *Alternative:* zip. It opens with a double-click on Windows too, but keeps its list of files at the end, so one that is cut off is harder to rescue.
3. **It's one moment of the site.** SQLite copies the database itself. Copying the file of a database in use can give half of one moment and half of another. While the pictures are copied, none is deleted for good: the clean-up waits for its next hour. Two backups at the same time are made one after the other.
4. **A file with the name of a backup is a whole one.** It's written under a hidden name that no other run has, read back from the disk and compared with its checksums. Only then does it get its real name. If it's stopped or the disk is full, there is no backup, and an earlier one is as it was. If you stop it, the hidden file is removed. If it's killed, that can't happen. The next backup with the same name removes it, and one with another name says where it is. A lock tells that no run has it any more. On a disk without locks nothing is removed, and people are asked to look.

   **A missing or damaged picture doesn't stop the backup, but is named in the answer.** The database knows the checksum of every original and the size of every copy, so damage is noticed. A damaged file is in the backup as it is, because there is nothing better.

   **Neither does one that can't be read,** such as after wrong permissions or on a bad place of the disk. It isn't in the backup, because half of a file would look like a whole one, and the answer names it. `restore` treats such a file in the storage as damaged: it puts the good one in its place where it can, and otherwise names it. When the storage itself can't be read, or no file of any of several pictures, both stop.
5. **Only the owner of the file can read it.** It has everyone's email address, drafts, and the originals of pictures with where they were taken. It isn't encrypted, and no password can be set (the founder's answer 1).
6. **Your settings aren't in it, and it says so each time.** The most important are:
   - **`APP_KEY`.** Without the same one, **people's recovery codes** can't work. Nothing else is lost: passkeys and passwords don't depend on it, and sessions are ended anyway (Decision 8). `restore` notices another key, says what it costs before it asks, and deletes the codes that can never work. To keep them, set the old key, or add it to `APP_PREVIOUS_KEYS`, and restore again.
   - **`APP_URL`.** Passkeys belong to an address. At another one nobody's work. Passwords do, and for everyone else `login` makes a link to get in.

   *Why the key isn't in the file:* a key that lies beside what it protects protects nothing. The backup has only a fingerprint, to recognize the key. Nobody can work out the key from it.

## Restoring

7. **`restore site.tar` checks everything before it changes anything.** The file is read as if a stranger had made it. Refused are: other names than those in the table, links, folders, sizes that aren't true, anything twice or after the end, a wrong checksum, a damaged database, and a database with triggers or views, which would be somebody else's code inside the site. No name from the file ever becomes a path.
8. **Everyone is signed out, and AI tools must be connected again.** Sessions, links and connections are taken out before the site is in place. *Why:* an old backup would otherwise bring back a login that somebody had ended, such as that of a lost phone. *The price:* each person signs in once, with the passkey or the password they have. The backup has the hashes of the passwords, as it has the passkeys: without them, people with only a password couldn't get in after a restore. A hash can't be turned back into a password, but whoever has the file can try guesses, so it's one more reason to keep the file safe.
9. **The site must be stopped.** Every program that uses the database holds a lock, which the operating system gives back however the program ends. While the lock is held, `restore` refuses. While `restore` runs, nothing can start. SQLite's own locks are asked as well, so another program or an older version is noticed too, also when the database is damaged. *What that can't see:* a program that has a database open without SQLite's log beside it (WAL), and does nothing at that moment. Every Componentor program uses the log.
10. **The site is replaced in one step, and the old one is kept.**
    - The new database is made ready beside the old one. Then the pictures that are missing are put into the storage. They don't touch the old site's, because their keys are different. Last, the new database gets the old one's name. That is one operation of the disk. Stopped before it, you have the old site. After it, the new one.
    - The old database stays as `database.sqlite.replaced-<time>`, and its pictures stay in the storage. What SQLite had beside it (`-wal`, `-shm` and `-journal`) moves along, also when the database itself was gone: it can be all that is left, and would spoil the new one. `restore:clean-up` deletes all of it, when you ask. After 90 days it goes by itself, but only if the site has everything that is in it (Decision 24). Most have something of their own, and stay until you delete them.
    - The new database is opened and checked once more at its final place. If that fails, the old one gets its place back.
    - An old database that is damaged, wholly or in part, doesn't stand in the way once nobody has it open. It's kept as it is. Where the disk can't tell who has it open, a person must say it, and `--force` is refused.
    - If it's stopped halfway, the old site's clean-up deletes the pictures that came for nothing, after a day. The database that was made ready has everyone's data in it. The next program that starts there removes it.
    - It asks before it replaces a site with content. Where nobody can answer, it needs `--force`.
    - A picture in the storage is only replaced when it's damaged and the one in the backup isn't known to be. The damaged file is kept with the old site. Copies have no checksum in the database, so when two of the right size differ, the one from the backup is taken.
11. **A backup from a newer version is refused, and one from an older version is brought up to date** before it's put in place. If that fails, nothing has changed. The disk needs room for the new database, and for it once more only when there is something to bring up to date. *Changed on 2026-12-31:* it always asked for twice as much, so a hosted site (0011) that nearly filled its disk couldn't be brought back to a disk of the same size.
12. **What was removed since the backup is there again:** people, roles, passkeys, passwords as they were then, and pictures. `restore` says so before it asks. Before 1.0, it should also list who came back (the founder's answer 2).

    **The 30 days of the trash start again at the restore.** Otherwise the first clean-up would empty the trash of an old backup before anybody could look into it.

    It also works to **move a site:** to another server, or between the server's disk and S3. The pictures go where the settings say.

## Upgrading

13. **Before a SQLite database is migrated, its copy is put into `backups`,** and the answer says where. Three are kept (Decision 14), and more when one of them has something that would be lost (Decision 19). After 90 days, those that have nothing of their own go, but never the newest (Decision 24). It happens in both directions, only when there is something to migrate, and only if the site has content. Without enough room, nothing is migrated. The copy is a backup without pictures, and `restore` takes it.
    - `--copy-exists` says that you have a copy yourself. Then none is made, so somebody with a full disk can go on.
    - When several copies of the server start at once, one makes the copy and migrates, and the others wait.
14. **An upgrade that fails again and again doesn't push out the good copy.** If the database is as it was at the last copy, no other is made. And the oldest copy since the last upgrade that was finished is never deleted, because a failed upgrade can leave the database halfway. An upgrade is finished when a migration has run and none is left, also none that a newer version began. So starting the older version again in between doesn't end this. Copies are ordered by a number in their names that only rises, and not by the time, because a clock can be set back. *Why:* a container that restarts all night would otherwise leave only copies from after the failure.
15. **With PostgreSQL, MySQL and MariaDB the program asks,** in production and when the site has content. Without a yes, it stops before it changes anything. A server where nobody can answer never hangs. It stops with an error that names both ways to say yes:
    - `migrate --copy-exists`, for once
    - the setting `DATABASE_COPY_EXISTS=true`, for a server that makes copies on its own

    `--force` alone isn't enough, because it's in many people's scripts already. *The price:* the first upgrade of an unattended server stops until somebody has decided about copies. That is the point of it, and the founder agreed (answer 4).
16. **A program that is too old for its database refuses to start,** and says which version is needed. This was built with the migrations, and `restore` is the only command that still works then. It's needed most in just that case.

## Other databases

17. **`backup --pictures` packs only the pictures,** and works with every database. `backup` alone explains the order: the pictures first, then the database with its own tool. `restore` puts such a file's pictures back into a site that has its database again. The site can run meanwhile.
18. **`logout` signs everyone out and disconnects all AI tools.** *Why:* another tool than ours brings old logins back (Decision 8). It's also useful when a server may have been broken into.

## Never losing the good one

19. **Nothing is deleted or replaced before it's certain that what stays is good.**
    - `restore:clean-up` needs a site in the database: whole, up to date, and with content. If the database is missing, empty, new or damaged, it deletes nothing and says how to go back. Otherwise every picture would seem to belong only to the replaced site.
    - **One rule decides about everything earlier:** the backup whose name a new one wants, a copy from before an upgrade that there is no more room for, and a site that `restore` replaced. It holds for every database and for every name that a backup gets. What it's compared with is known to be whole: a new backup is read back from the disk first.

      | The earlier one | `backup --overwrite` | a copy from before an upgrade | `restore:clean-up --force` |
      |---|---|---|---|
      | is from another site, or from this one before it was emptied | it keeps its name, and the new one is `site.tar.new`. The command says why and ends with an error | it stays, and isn't one of the three | deletes nothing |
      | isn't a backup | the same | | |
      | is empty, damaged, or can't be read or compared, also because it's from a newer version | it's kept as `site.tar.older-<time>`, and the new one gets the name | it stays | deletes nothing |
      | has something that people made and the new one doesn't have, or has only in an older or another version, or a good file of a picture | the same, and the command says how many of what | it stays | deletes nothing, and says what it is |
      | has nothing that the new one lacks | only then it goes | it goes when there are more than three | it goes |

      *Why:* after its disk was lost, a container starts with an empty site, and the backup of that night would replace the only good one. A site that lost most of its entries is just as bad. And a picture that was damaged or lost may be whole only in an earlier backup.
    - *What is compared:* every row of every table that people's changes are written to: entries, their working copies, connections and categories, people and their roles and accounts, settings, languages, translations, pictures and their earlier files, roles and their rights, types, categories and tags, and groups of fields. Also the history, with the text of each earlier version, and with what people sign in: their passkeys, passwords and authentication apps. What is in the trash counts as there. For pictures, the files are compared too.
    - *What was edited later is no loss,* as long as the site went on from what is in the earlier one. The history tells, because each change in it has a random ID. If the site has a later version, and both the change that made that one and the one that made the earlier one are in its history, then it's there. If not, it's missing, because a program can have written it past the history, or somebody can have gone back to an old backup and edited the same page again. The same version must have the same in every column. A category that was taken off an entry, or a working copy that was published, is only missing when the site's history doesn't have that.
    - *What isn't compared,* with the reason for each table in `backup/content.rs`: logins, links and connected AI tools (a restore ends them anyway), recovery codes, when somebody was here last and the language and colors they chose for the dashboard, the Event log, what AI tools were refused, counters, files that wait to be deleted, whether the site is counted, that it was set up, and what migrations write about themselves. That a passkey or a password was used, or that a passkey got another name, is no difference either. A test fails for a new table until somebody has decided about it. A table that this version doesn't know, with something in it, counts as something that can't be compared.
    - *What it can't see:* a row that somebody changed in the database with another tool, without a new version, once people have edited it again.
    - *When something is deleted on purpose,* the backup of the next night therefore leaves one `.older-` file. The command says when it may be deleted, and each night how many there are and how much room they take. Nothing removes these files by itself ("Added later", 1).
    - *`restore:clean-up --force`* therefore deletes only what nobody would miss. After most restores the replaced site has something newer, and then a person must say yes. *The price:* a script can't clean up after such a restore.
    - *Two backups at once* look at the earlier file in turn. Where the disk has no locks, each looks again whether it's still the same file just before it takes the name.
    - *"Emptied" means:* the earlier one has posts or pages and the site has none, it has pictures and the new one has none, or it has the whole site and the new one only pictures. When there are no people to compare, as in a backup of only pictures, it also means that not one picture is in both. The site's number doesn't tell that, because it's in a file of its own and can outlive the database.
    - *How sites are told apart:* first by their number (Decision 21), and then by their people, whose IDs are random. *The price:* a site that was restored on a new server, or whose number file was lost, is another one to its old backups. `restore` says so. Give its backups another name, or move the old one away.
    - *How it's tested:* random sequences of writing, editing and deleting entries, people and categories, adding, deleting and damaging pictures, losing the database, the pictures or the whole disk, and backing up. After each step, everything that was ever in a backup must still be in one.
    - *What it costs:* a site with 100,000 entries, 10,000 people and 300,000 changes in its history needed about 85 MB more memory for it than a small one, and 45 MB without an earlier backup to compare with. The time goes to reading the earlier backup again, about as long as checking the new one. The texts in the history cost a few megabytes of memory, whatever their size, and with 900 MB of them about a fifth more computing.
20. **A backup is only ever written over a backup.** `--overwrite` leaves every other file alone, whatever its name, such as `.env`. The new backup then goes beside it, because a file that somebody spoiled must not stop every later backup. An empty file, or one with only zeros, is what a full disk or a power cut leaves of a backup, so it counts as a damaged one. And a backup never goes where something of the site's is: the database, what is beside it, or anything in `storage/` except `backups/`. Files are compared as the disk knows them, so links and other spellings are found too.
21. **Only one site deletes pictures in an S3 storage.** Somebody who tries a backup on another computer with the same settings has two sites with the same pictures, and each would delete what the other needs.
    - A SQLite site has a random number in the file `database.sqlite.id`. The backup says which number it's from, to compare it (Decision 19), but a restored site never gets it. The first site that makes a backup or cleans up writes its number into the storage, as `media/owner`.
    - Another site can show those pictures and add some, but deletes none. `restore` and the log say so. `restore` also warns when a storage has no number yet, and `backup` when it couldn't write its own down.
    - When the first site is gone for good, `pictures:take-over` gives the storage to the new one.
    - *What it can't see:* a copy of the whole folder has the same number. And sites with other databases don't take part, because several servers can share one database.
22. **On a disk that can't lock files,** mostly shared ones, everything still works, but nobody can tell whether the site is stopped. `restore` says so and asks. With `--force` it goes on, except when the database is damaged and SQLite's own locks say nothing either. Migrating works too, with a warning that only one program may do it.
23. **`restore -` takes a backup that is sent to it,** as in `docker run -i ... restore - < site.tar`. *Why:* a file that somebody copies into a volume belongs to another user, and the image has no shell to change that with. So whoever had lost a server couldn't get back.
    - *The same checks:* what is sent is kept in a file beside the database, and is then a backup like any other. The file has no name, so it's gone when the program ends, however it ends. It needs room on the disk meanwhile.
    - *Nobody can answer a question then.* So a site that is there is only replaced with `--force`. It's kept, as always.
    - **`restore:settings` puts back a copy of `settings.env`,** from a file or sent in the same way. Without it, the new place would have a new key, and people's recovery codes would be lost.
      - It never replaces the key of a site that is there. A database that the settings name with `DATABASE_URL` counts as one, wherever it is and whether or not it answers. For the same reason, a start never makes a new key for settings with a `DATABASE_URL`.
      - The settings that were there stay in `settings.env.older-<time>`, only for their owner. The answer says which settings are changed, new or gone, and never what is in them.
      - A `settings.env` that is a link stays one, and what it leads to is changed. If nothing is there, a start and `restore:settings` stop and name both, because a disk is probably missing.
      - Settings of more than 64 KB are refused. If the last line has no line break, the answer warns that the copy may have been cut off, and names the setting. *What it can't see:* a copy that was cut off exactly at the end of a line.
    - *A disk that gets full:* nobody knows how much is sent. It stops when less than 50 MB would stay free, because other programs may write there.
24. **Copies from before an upgrade and replaced sites are deleted after 90 days (the founder's answer 3),** by the server itself, when it starts and once a day. *Why:* they hold personal data. All of this must be true of one that goes:
    - **It has been here while a server ran for 90 days.** The file `database.sqlite.ages` says how long each one has been here. The date counts for nothing, neither the one in a name nor that of the computer. Only the time counts that goes by while the server runs, by a clock that nobody can set, and it's written down each hour. Of several servers with one database, only one counts: the one that has a lock. *The price:* a server that is off most of the time keeps them longer, and so does one that was moved without that file.
    - **The site has everything that is in it,** by the one rule in Decision 19. The site itself must be whole, up to date and have content. One of another site, or one that can't be read, never goes.
    - **Another good one stays.** The newest copy is never deleted, and neither is the newest that can be read, nor a file that another copy is only a link to. A replaced site stays until there is a good copy or a later replaced site beside it. It also stays while another replaced site has pictures that would go with it.
    - **Nothing is unfinished:** no upgrade, also none that a newer version began, nobody who migrates, and no backup being made. On a disk that can't lock files nobody can tell, so nothing is deleted there.
    - The Event log says that a copy or a replaced site was deleted, and the server's log also says which file. One that had to stay is looked at again a week later, because that means reading all of it.
    - **One that has something which the site lacks simply stays, in the first version** (the founder's answer 5). That is the normal case, and not the exception: on an ordinary site somebody removes a page, a picture or a person now and then, and every copy from before that has it. After a restore, the replaced site has whatever was made since the backup. The rule can't tell what was removed on purpose from what was lost. So this deletes little on most sites, and the copies with people who were removed are among those that stay. Whoever must delete personal data has to delete the copies by hand, and say yes to `restore:clean-up`. A warning in the dashboard can come later.
    - *Only for SQLite.* With other databases there are no copies of ours. Damaged pictures that `restore` kept there stay until `restore:clean-up`.

### Going back to a site that was replaced

There is no command for it. Stop the site, and move away the database that is there now, with its `-wal`, `-shm` and `-journal` if there are any. Then rename `database.sqlite.replaced-<time>` to `database.sqlite`, and its `-wal`, `-shm` and `-journal` in the same way. Its pictures are still in the storage. Everyone who was signed in at that time is signed in again. Make a backup of the newer site first if you need it, because the older one deletes the pictures that only the newer one had, after a day.

## What this doesn't do

- **No backup makes itself,** except before an upgrade. A line in the server's schedule can run `backup`, but it doesn't delete old ones.
- **A backup on the same disk doesn't survive the disk.** The guide must say so.
- **`serve` migrates only for a program that has set itself up** (0008, Decision 24), or with `MIGRATE_ON_START=true`. Otherwise it warns in the log when migrations are waiting.
- **A picture that is deleted for good after a restore** is gone for the kept old site too.
- **A restored copy that is started as a second site** has the same content. When installations are counted it's one of its own, because a restore never takes the number from the backup (0008, Decision 25).
- **A copy of a picture that is damaged but has the right size isn't noticed.** Only originals have a checksum in the database.
- **Starting a site whose database is gone makes a new, empty one,** as before. SQLite then deletes what was beside the old one. So restore first, and don't start the site.
- **What waits for its time in the database goes by the computer's clock:** the trash of the library (30 days), and what a migration set aside (30 or 90 days). A clock that is wrong by that much empties them too early. Only the 90 days of copies and replaced sites are counted another way (Decision 24).
- **Windows** has never been tried.

## The founder's answers

On 2026-12-24:

| | Question | Answer |
|---|---|---|
| 1 | Should a backup be encrypted with a password? | **Not in the first version.** Whoever forgets the password has no backup, and other tools do this well. We say plainly that the file must be kept safe |
| 2 | An old backup also brings back people who were removed, and personal data that somebody had asked to have deleted. Is a warning enough? | **Yes, for now.** Before 1.0, a restored site should list who came back, so that they can be removed again |
| 3 | Should copies from before an upgrade and replaced sites delete themselves after a time? | **Yes, after 90 days** (Decision 24), as what an upgrade sets aside does (0001, Decision 82). What this means for those that have something the site lacks is in answer 5 |
| 4 | Should an unattended upgrade with PostgreSQL, MySQL or MariaDB really stop until somebody says that there is a copy? | **Yes.** It happens once per server, and the message says what to do |
| 5 | What about an old copy that has something which the site lacks, such as a person who was removed? | **It stays, in the first version** (Decision 24). A warning in the dashboard can come later |

## Added later

These were written after the text that the founder approved. They are **Proposed**.

| | What | Built |
|---|---|---|
| 1 | **May an `.older-` file delete itself after 90 days too,** once there is a newer, checked and complete backup of the same site? *Recommendation:* yes. Until then they pile up, one after each night when something was deleted. **People who were removed, and what somebody asked to have deleted, live on in them for that long,** so the policy of a site that uses `--overwrite` must count with it. The command says so each time | No |
| 2 | The rule in Decision 19 also holds for copies from before an upgrade and for `restore:clean-up --force`, and compares everything that people make, with its content and not only by ID. So more than three copies can stay, and a script can't clean up after most restores | Yes |
| 3 | Copies are ordered by a number in their names (Decision 14) | Yes |
| 4 | Only a hidden file that nobody has locked is removed (Decision 4), and a new backup goes beside a file that isn't one (Decision 20) | Yes |
| 5 | `restore -` and `restore:settings` (Decision 23). It keeps the settings that it replaces, and refuses when a site needs the other key | Yes |
| 6 | How the 90 days are counted (Decision 24). What stays longer was answered by the founder (answer 5) | Yes |
