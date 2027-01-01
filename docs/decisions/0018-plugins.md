# 0018: Plugins

- **Status:** The founder decided the main points in 0001 (Decisions 26 to 29, 43, 45, 57, 58, 68, 82, 84 and 86). The details here are ours and **not yet seen by the founder.** The trials of step 1 are done and have changed Decisions 2, 4, 6 and 7 ([results](../../trials/plugins/README.md)). Steps 2 to 9 are built. Step 3 has changed Decisions 18, 21, 24, 34, 36, 37, 43 and 44, step 4 Decisions 7, 8, 12, 15, 18, 21 and 33, step 6 Decisions 31, 35, 38 to 42, 46 and 47, and step 7 Decisions 5, 31, 44 and 47.
- **Date:** 2026-12-28. Comes out as 0.6.0, after templates and search engines in 0.5.0.
- **Scope:** What a plugin is, what runs it, what it can reach, how it's turned on and off with nobody noticing, and in which order we build it. Buying and selling is the marketplace's own record.

**How to read it:** **Decided** points come from earlier records. Everything else is a recommendation with its reason. What only a trial can show says so.

**In short:** a plugin is a small WebAssembly program in a folder. Each one runs in a program of its own that has no database, no files, no network and no keys. All it can do is ask the site, and the site checks every request against what an administrator approved. Each call starts afresh, so a plugin can be replaced between two calls.

---

## Decided

- Plugins are WebAssembly in a sandbox, with a list of permissions, and never reach the database directly (0001/D26).
- They run on the server, in the browser and in the apps, and can be left out of iOS builds (D27).
- Each has its own folder, and code and data are kept apart (D68).
- They use actions and filters (D43, D58), and can extend the whole admin (D57).
- Every package is signed, and the site checks it (D45).
- Installing, updating, turning on and turning off happen with no downtime (D86), and every version can be rolled back (D82).

## What runs a plugin

1. **On servers and computers, Wasmtime, in its long-term version.** That is 48 today, supported for 24 months. We use its ordinary compiler, Cranelift, and turn off every part we don't need: the second compiler, garbage collection, threads, the newer kinds of references, and its ready-made access to files and the network. *Why:* it's in Rust, widely used, and quick to publish its holes and fix them.
2. **The sandbox of the engine is one wall, not the only one.** On 4 December 2026, Wasmtime fixed two critical holes that could let a plugin out of the sandbox, and it fixed several serious ones in the same month. There will be more. So:
   - **Each plugin runs in a program of its own.** The server starts itself again with only this to do, as it already does for each picture (0009). That program gets no settings, no keys and no database.
   - **The system itself also refuses it** files, connections, starting other programs and reading the server's memory, from before the plugin's code is read. The page **Plugins** shows which of these walls are up.
     - **On Linux,** a filter on what it may ask the system (seccomp) does nearly all of it, and Landlock is a second one. Both work in Docker with its default settings. When the code is in place, another filter refuses all new code. What is refused gives an error and doesn't end the program, which is safer on systems that we haven't tried.
     - **On a Mac,** `sandbox_init` does it. Apple has called it outdated for many years and may remove it, so limits of zero open files and zero programs stand behind it.
     - **If a wall can't be put up,** plugins still run, and the page says what is missing.
   - **One program per plugin, not one for all.** A plugin that broke out of the engine would still only be itself. The server knows who is asking by which program asks, never by what the message says.
   - **Compiling happens in another program, which then ends.** Both critical holes were in the compiler. It's also what takes memory: a plugin of 1.6 MB takes 73 MB on a Mac in the program that compiled it, and 12 MB in one that gets the finished code. Compiling may take 512 MB and 60 seconds. *Why not a limit on how long a function is:* a hostile one of 50 kB took 2.4 GB, and an honest plugin had one of 40 kB. A plugin has at most 8 MB of code.
   - **Finished code is only ever loaded in that plugin's own program,** never in the server, because loading it means trusting it. It's kept for each plugin, version of the engine and set of settings, and made anew when one of them changes.
   - **On a Mac, the server has one exception from Apple's rules for signed programs** (changed on 2026-12-30, and **not yet seen by the founder**). It's `com.apple.security.cs.allow-unsigned-executable-memory`, in `release/mac-exceptions.plist`.
     - *What it was before:* plugins would run in a second file beside the server, with a signature of its own, so that the server needed no exception. Nothing made that file, so in a signed program no plugin would have run. The Mac ended each one as its code began.
     - *Why this instead:* what people download and what updates replace stays one file, and both files would always have had to be of the same version. The smaller exception, `allow-jit`, isn't enough, because Wasmtime 48 doesn't ask for memory in the way that it covers. We tried it.
     - *What the server on a Mac loses:* the system no longer refuses it to run code that wasn't in its file when Apple approved it. So somebody who already controls the server's memory through another hole could run code of their own more easily. A plugin gets nothing more, since its own walls are the same. The rest stays: nobody may load other libraries into the server, change its own code in memory, or look into it with a debugger. Linux has no such rule for programs, so nothing changes there.
     - *The way back* is the second file, if we want that protection again.
     - *Checked each time:* `release/check-mac-program.sh` stops the signing when the signature has any other exception, or when Forms doesn't run in the signed program. That is done after `release/find-apple-approval.sh` has found Apple's approval for both processors, and not before: a Mac that starts a program too early remembers that it wasn't approved, and says so long afterwards. Without an approval, the signing stops. The test of the finished files installs Forms too, on each system.
     - *Tried on 2026-12-30,* with the same signature but nobody's name in it: Forms runs with the program for Apple's processors and with the one for Intel, which a Mac with an Apple processor translated. The 0.5.0 that Apple has approved was updated to such a program, went back and came again, and then every page had its plugins. Later the same day, plugins ran in a program that Apple had approved, and on a real Mac with Intel, with every wall up.
   - **A program's file is replaced, never written over.** In a test, five plugins were ended by the Mac (`SIGKILL`) as they started, because a build had put another program in the place of the one that ran. The same happened when we deleted the file and copied another there, and always when we wrote over it, but never when a whole file was moved into place.
     - *A site that updates itself can't lose a plugin that way.* Each version has a folder of its own, put together elsewhere and then moved into place, and the version that runs stays until the next one serves. Tests: `a_version_that_comes_again_is_another_file_and_not_written_over`, and the update test with plugins on every page.
   - **A hole in the engine is a patch release of ours.** Patches install themselves (0012).

   *Alternative:* running plugins inside the server. It's simpler, but then each hole in the engine is a hole in the site. The program of its own costs about 0.02 ms for each call.
3. **In the browser, the browser's own engine, in a worker.** The worker has the same role as the program on the server: it's only able to ask.
4. **A small interface of our own.** A plugin exports its memory, a function that makes room for a message and one to be called with. It imports one to ask with. What goes through is JSON with a declared shape, at most 1 MB, and every message carries the number of its call. *Why the number:* in the trial, a program that answered twice had its second answer taken for the next call. *Alternative:* the Component Model, the standard way to describe such interfaces. Browsers need a tool to translate it, whose own makers call it experimental, and many of this year's smaller holes in Wasmtime were in that part. Our shapes are written so that they can be described that way later.
   - **Waiting for an answer:** on a server, the plugin's program simply waits. In a browser, WebAssembly has to be paused. That works from Chrome 137, Firefox 153 and Safari 27. In older browsers, plugins that ask the site don't run there, and the server does the work.
5. **Written in Rust first.** Our SDK takes care of the interface, so an author writes ordinary functions. Other languages that compile to WebAssembly can use the same interface, and [we document it](../plugins/other-languages.md).
   - **An author tests without a site.** The SDK has a stand-in for it, with tables in memory. It says no to the same things in the same words, and one of our tests asks it and a real site the same questions.

## Calls

6. **Every call starts from a clean copy.** Nothing in a plugin's memory survives from one call to the next. *Why:* one visitor's data can't end up in another visitor's page, a mistake can't build up, and a plugin can be replaced between two calls. What it must remember goes in its tables or its cache.
   - **What this doesn't cover:** a plugin that broke out of the engine has its whole program from then on. So the program is replaced by a new one every ten minutes and after every 10,000 calls. Starting one takes some 7 ms, and happens beside the old one.
   - **Several calls at once,** 16 at most, run beside each other in the plugin's program, each with its own copy. One that waits for an answer doesn't hold up the others. When the program has to be ended, all its calls fail together.
7. **Every call has limits.** The trials say that they work on a fast computer. A small server is still to be tried:

   | | Time | Memory |
   | --- | --- | --- |
   | While a visitor waits | 100 ms for the plugin itself, 2 s with what it waits for | 64 MB |
   | While a person saves something | 1 s, 10 s with waiting | 64 MB |
   | In the background | 60 s, 10 minutes with waiting | 256 MB |

   - **The plugin's own time is what it uses of the processor.** Otherwise a busy server would end honest calls. The time with waiting is by the clock.
   - **Two clocks.** One inside ends the call. If that doesn't help, the server ends the program shortly after. *Why not trust the engine's own counting alone:* one of December's holes was in just that.
   - **Questions to the site** in one call: 100 while a visitor waits, 500 while somebody saves, and 10,000 in the background.
   - **All calls of one plugin together** take 512 MB at most, with their tables of functions.
   - **Waiting in line isn't the plugin's fault.** A plugin does 16 calls at once. The next ones wait, for at most half of their time, and then the plugin is busy. That doesn't count against it, and a call has its full time from when it begins. The same goes for a call that the site itself held up for most of its time.
   - **Strangers never get all 16.** What anybody can set off, at an address or in an element for each visitor, has 12 of them at most. So a check or an administrator still gets through.
   - **A program that works without a call is ended too.** Nobody asked it for anything.
   - **When the server is gone, the plugin's program ends by itself.**
   - **All plugins at one page together:** after 3 seconds, no more of them are asked for that page.
8. **What happens when a plugin fails depends on what it was asked:**
   - **To change something** (a filter): the site uses what it had. The visitor gets the page.
   - **To allow something** (a check): the answer is no, and the person reads which plugin didn't answer.
   - **To do something afterwards** (an action): it's tried again later, further and further apart, for a day.
     - **The day is a day of trying.** A paused plugin keeps its place and loses nothing: it goes on where it was. One that is turned off loses its place, and begins with what happens after it's turned on again.
     - **An action that is tried again can come after newer ones.** Each one says when it happened.
9. **A plugin that keeps failing is paused.** After 20 failures in a row, or when more than half of its calls in ten minutes fail and there were at least 20, it's paused, and the administrators are told why. Checks from a paused plugin still say no, so pausing one never opens what it protected. The page says so, and a person can turn it off. What is the computer's fault, such as a program that can't be started, doesn't count against the plugin.
10. **The site always starts.** `componentor-server --without-plugins` starts with all of them off, and changes nothing about them.

## Hooks

11. **Three kinds, with familiar names:**
    - **Filters** change a value on its way, such as a title or the head of a page.
      - `the_content` isn't asked about a page of more than 1 MB, because a message can't be longer. It can only show pictures that are on the page already.
      - Titles in menus aren't filtered.
      - **Previews and the builder's canvas are shown without filters,** so no plugin ever gets a draft. When an active plugin has a filter that could change that page, the preview says so in a few words.
    - **Checks** may refuse with a reason, such as before an entry is published.
      - When a shared field changes entries that are published in other languages, the checks are asked about each of those too.
    - **Actions** hear what has happened.
12. **Actions come from the change stream** (0002/D12), not from the code that made the change. *Why:* the stream is written together with the change, so an action is never lost and never told of something that was undone. It may come twice, so each has a number that doesn't change, and the SDK can skip those it has seen. It remembers them in one of the plugin's own tables, in the same step as what the plugin changes. Number 0 is the site's trial call, and nothing has happened then.
    - **Templates aren't told of** (0005/D22), and no check is asked about them. They are the look of the site and not something on it, and a plugin that says no to everything would keep people from repairing the page.
13. **No plugin is asked while the database is held.** Filters and checks come before the change is written, actions after. A slow plugin can then never lock the site.
    - **What a plugin changes in its own tables holds the database too,** on SQLite for everybody who writes. So one change is at most 1,000 rows, and has 1 second for all of it. After that nothing of it has happened, and the plugin is told to do it in smaller steps.
    - **Then it's the site's turn.** Only one change of plugins is made at a time in each copy of the site, and after it, the plugins wait for as long as it took. A plugin has at most 4 questions to the database at once.
    - **Measured on SQLite:** with a plugin that did nothing but the longest changes it could, the site waited 1.1 seconds at most to save something, on a Mac that was busy with other work. Without these limits it was 9.7. A database can't be stopped in the middle of one question, so a much larger table than the 40 MB in the test can add to it. **On the other three,** where only those wait who change the same rows, the same changes held up the site for much less: 0.2 seconds at most on PostgreSQL, 0.07 on MySQL and 0.05 on MariaDB.
14. **Many at once.** A list of 50 titles is one call with 50 titles, not 50 calls. The SDK lets the author write a function for one.
15. **A plugin doesn't hear its own changes,** and a chain of plugins that set each other off stops at five, with a line in the log. *Both come when plugins can change content (Decision 26):* until then nothing can set off a chain, and the limit couldn't be tested.
16. **The order is a number,** and then the name, so it's always the same. The page **Plugins** shows who changes what, in order.
17. **We add hooks as our own plugins need them.** 0001/D58 says that everything can be hooked into. That's where it ends, not where it starts: a hook is a promise that we have to keep, and each one gets a declared shape, a test and its page in the documentation. Until 1.0 they may change.

## What a plugin may do

18. **The permissions are in `plugin.json`, one by one, and in plain words on the page where they're approved.** "Read published posts" and "Change recipes", never "Access to content". The page shows the sensitive ones first: reading personal data, sign-in, payments, and running scripts in visitors' browsers.
    - **A permission exists only when the site can enforce it.** So far they are reading what is published of one type, reading the users, asking one host, speaking with one mail server, and seeing one secret. The others come with what they protect.
    - **Hooks are approved too.** The page lists where a plugin is asked, and approving a version approves its hooks.
19. **The site checks each request.** The plugin's own code is never trusted to check anything.
20. **When a person has set it off, both limits hold:** what the plugin may do, and what that person may do. An author can't use a plugin to publish. In the background, only the plugin's own limits hold.
21. **An update that wants more waits for an administrator.** The old version goes on until then. An update that wants the same or less installs like a patch.
    - **Until there is somewhere to get updates from,** nothing updates by itself, and each update is approved by hand.
    - **A hook that the old version didn't have** counts as wanting more, and is marked **New** like a new permission.
22. **The network is only what's listed.** The site makes the requests, over HTTPS, only to the hosts that were approved. It refuses addresses on the inside of the network, also when a name leads there, and follows no redirects to other hosts. A host that the owner types in, such as a mail server, is a permission of its own.
    - **An answer is at most 512 KB, and has 30 seconds.** A redirect isn't followed at all, so a plugin always knows who answered.
    - **A mail server is one on the internet, unless whoever runs the server says otherwise.** One in the server's own network is refused, also when the owner types it. *Why:* a plugin with that permission could otherwise look around in there. But many have theirs on the same machine or in the office, so whoever runs the server can allow it:
      - **`COMPONENTOR_MAIL_SERVERS=localhost:25,mail.office.lan:587`** is a list of exact names and ports. It's read when the server starts. It isn't in the dashboard, and no plugin can ask for it or see it.
      - **It's only for the mail server that the owner types,** never for other requests.
      - **Never where a cloud keeps its keys,** such as 169.254.169.254, whatever name leads there.
      - **A name that changes address:** it's looked up once for each connection, and the connection goes to the very address that was checked. A name that isn't on the list is refused as soon as it leads inside. One that is on the list may lead anywhere in the owner's own network, except to those places, because whoever wrote it there trusts it. An address instead of a name rules that out too.
      - **Such a server may do without TLS,** and then without a password.
      - **The form says it in plain words,** with a link to the guide.
    - **The site speaks with mail servers itself:** it opens the connection, checks the certificate and starts TLS. No secret goes over a connection without it.
23. **Secrets are for using, not for reading.** An API key is stored encrypted. The plugin writes where it goes in a request, and the site puts it in, only for the hosts it belongs to. A plugin that must have the key itself, to sign something, needs a permission for that.
    - **A secret goes where it was meant for when it was typed.** When somebody changes the mail server, or an update sends the key to another host, it must be typed again. *Why:* whoever can change an address could otherwise have the old password sent there.
    - **When the other end sends it back,** the plugin sees `***`.
    - **When another key takes over a plugin (Decision 45),** the secrets are deleted.
24. **Who does it:** installing, approving, updating and removing take an administrator who confirms who they are. An AI tool can suggest a plugin and prepare its settings. It can't install or approve one (0001/D84, 0006/D13).
    - **Two rights:** `install_plugins` to install, update, go back, remove and withdraw a key, and `activate_plugins` to turn on and off. Turning on and off needs no confirmation.
25. **All of it is in the Event log,** with the plugin's name: what was approved, each change it makes, and when it was paused.

## Data

26. **Content goes the way all content goes:** through changesets, with checks, history and undo (0002/D10). The history says which plugin made the change.
27. **Its own tables are described, not written in SQL.** A plugin lists its tables, columns and indexes, and asks with filters, sorting and limits. *Why:* it then works on all four databases, and there is no SQL in which to hide something. *What that costs:* no free joins. A plugin can follow a relation one step, count and add up. If the shop needs more, we add it for everyone.
    - **Only the site's register says which table is whose.** What it's called in the database has 122 bits of chance in it, and nothing that the author can choose leads there.
    - **Six kinds of columns:** text up to 255 characters, long text, whole number, yes or no, time, and a row in another table. At most 60 tables with 60 columns each. One question gets 200 rows at most, and one step has 200 changes at most.
    - **Capitals and small letters are different,** and so are `a` and `å`, in all four databases.
28. **Several changes can be one.** Either all happen or none, and each can have a condition, such as "only if there is still one in stock". *Why:* payments and stock need it.
29. **Its migrations are operations of ours,** the same as the CMS uses, so each has a way back, and nothing is deleted at once (0001/D82).
    - **A version can add tables and columns, and nothing else.** What the version before has stays as it is, so going back always works. A new rule that values must be different needs a new column, because the old rows may break it.
30. **Limits on space** for each plugin, shown on its page. The owner can raise them. It's 100 MB until then. When it's full, the plugin can't add more, and it can still read and delete. A lower limit counts within five minutes. What a row takes in the indexes of its table counts too. It's worked out from the texts and columns, so the files of the database can be somewhat larger or smaller.
31. **Personal data:** a plugin that keeps some must say which column holds the person. The site can then hand it out and delete it without asking the plugin.
    - **It's kept in small letters** and without spaces around it, and looked for like that. So an address is found however somebody wrote it.
    - **What the plugin has given its elements goes with it,** in the same step, because it could be in there.
    - **`plugins:person <email>`** on the server shows it, and deletes it with `--delete`.
    - **The page Personal data** does the same in the dashboard: an administrator types an email address, sees what each plugin has, and downloads or deletes it. The plugin gives its tables and columns names that people understand. They're in the file too, beside the columns' own names, because the person who gets it must understand it. It takes a recent sign-in, and both are in the Event log.
    - **Deleting a user deletes nothing in plugins by itself.** *Why:* a shop must keep its receipts. The person who runs the site decides. The dashboard says at once which plugins still have something about that person, also those that are off, and links to the page.

## On, off and updates with nobody noticing

32. **The site always has one numbered set of plugins:** which ones, which versions and which permissions. Every request takes the current set when it begins, and keeps it until it ends. So a request sees everything old or everything new, never a mix.
33. **Changing something makes a new set beside the old:**
    1. Check the signature, the versions it works with and the permissions.
    2. Add what is new to its tables. The old version goes on, because nothing it uses is taken away (0001/D82).
    3. Start it, and call it once for each kind of thing it does, with examples: the package's own for its functions, and the SDK's for hooks. *Why:* the shape of a hook is ours, so an author can't get its example wrong.
    4. Make the new set the current one, in one step.
    5. Let the old one finish. After the longest time a call may take, its program is ended.

    If one of the first three fails, the old set goes on, and the page says why.

    All examples together have 30 seconds. **Turning off and removing never wait for that:** the trial is given up, and whoever began it reads why.
34. **Several copies of a site** each hear of the new set and prepare it. The new one becomes current when all that answer are ready, or after 30 seconds for the others. A copy that isn't ready lets visitors wait until it is.
    - **A change that starts something takes 3 seconds or more,** so that the other copies can say that they're there.
    - **Nobody waits for more than 20 seconds.** Then the copy answers with the set it has, because the site always answers (Decision 10).
35. **Turning off keeps everything:** tables, settings and permissions. An element in a page stays there and shows its last content, as long as nothing that it was made from has changed. Otherwise it shows nothing, as when it's made anew for each visitor. *Why:* an entry that isn't published any more, or a person who was deleted, must not stay on a page because nobody could make it again. The builder says what's missing.
    - **Before a plugin is removed,** the page Plugins says which pages have its elements. Those pages stay, and show them again if it comes back.
36. **Removing** says what will be deleted, and offers a copy first. The tables and settings are set aside for 30 days before they're gone. The copy has one line of JSON for each row, and never a secret.
37. **Going back** is the same change in the other direction. The previous version is kept in the database, not in a folder, so every copy of the site has it.

## In the pages and in the admin

38. **Elements** have the same format as ours (0005/D13). One that needs the plugin's own data names a function that gives it. The site then puts that into the element, and escapes it like all other text.
    - **What a new one begins with is in the language of its page** (changed on 2026-12-30). Each text in an element's `example` can be given in several languages, and English must be there. Before, a form on a Norwegian page began in English. It's the same for our own elements and the sections that are made already, and for all ways to put one in: dragged, clicked, completed in the code, or by an AI tool, which gets the main language of the site.
    - **The builder shows what they really get.** It asks the site after each change, and shows the element's example until the answer is there. Their texts are written in the panel, not on the page itself.
    - **They're in a group of their own,** in the order that `plugin.json` has them.
    - **In a list of entries** (0005/D25), the plugin is asked once for each entry, and gets that one as the entry. A setting that comes from the entry (0005/D24) says the same to the plugin as to visitors.
    - **In a template** (0005/D22), an element around the content is about the page. One in the header or the footer is about the site: the plugin gets no entry, and one answer is kept for all pages.
    - **What the site shows of itself stays its own:** a menu, a list of entries, the content and the languages of a page can't be in the template of a plugin's element.
39. **A page stays quick.** What a plugin gives an element is kept until the things it came from change, or for the time the plugin sets. An element that differs for each visitor is said to be so (`each_visitor`).
    - **What `each_visitor` costs:** the whole page is then for one visitor, and is sent with `private, no-store`. What the plugin gives the other elements on it is still kept. On a site with such an element on every page, such as in a sidebar:
      - **Every page is sent in full, every time.** Other pages are stored by the browser, which asks whether they have changed and mostly gets a short "no". A cache in front of the site can't help either, and going back in the browser can load the page again.
      - **The plugin is called for every view,** and the visitor waits for it. A small call took 0.07 to 0.24 ms in the trials, so that alone is little. What it waits for is what counts: with another server that takes 200 ms, every page takes 200 ms longer.
      - **There's a ceiling.** One plugin does 16 calls at once on each copy of the site. If each waits 200 ms, that's 80 views a second, and with the 2 seconds that are allowed, it's 8. More visitors than that wait, and then get the page without what the plugin gives.
      - **Nothing is there to fall back on.** When the plugin is off or doesn't answer, the element shows only what is inside it. The page is still sent as one for a single visitor.
      - *Not measured:* a whole site like that, with many visitors. The numbers of views are worked out from the limits.
    - **When a plugin doesn't answer,** the page shows what it gave the last time, if that is still right.
40. **Admin pages are described as data first** (0001/D57): settings, tables, forms and small panels. The site draws them, so they look right, work with a keyboard and work in the apps. Screens of a plugin's own, in an isolated frame, come later.
    - **A page is asked for with a question that can only read.** The same goes for elements, and for tools that say they only read. With them, a plugin can fetch from another server (`GET`), and send nothing. What changes something is a button or a form.
    - **An administrator sees it,** or those with the right that the plugin names for it.
    - **They aren't in the API yet,** so the apps come later.
41. **Addresses:** a plugin can answer under `/p/<plugin>/`, for example when a payment provider calls. It never gets another page's address or the visitor's sign-in cookie, only who it is, if it may know that.
    - **Two kinds:** `form` takes only forms on the site's own pages, and tells the plugin which one, as it's published. `call` takes anything from anyone, so the plugin must check a signature or a secret. The site checks the signature for it. It gets `content-type` and the headers that `plugin.json` names, and no others. *Why:* what stands in front of a site adds headers that say who somebody is, and no list of those would ever be whole.
    - **A form can be in a list or in a template too.** It says which page, which entry and which template it was in, and the site reads all of it again from what is published.
    - **It answers with a page in the look of the site,** with JSON, a text, or by sending the visitor on: from a form only to a page of the site, and from a call also to a host that the plugin may speak with. It can't answer with HTML of its own.
42. **AI tools:** a plugin can offer tools of its own. They're off until an administrator turns them on. The AI tool sees which plugin they come from, and what they answer is marked as text from outside.
    - **One that changes something** is only for a connection that may write, and the others can change nothing. When an update makes a tool change something, it's off until somebody turns it on again.
    - **They're for a connected AI tool.** The one in the browser doesn't have them.

## Where a plugin comes from

43. **Before the marketplace:** our own plugins come with the CMS, and a person can put a folder in `storage/plugins/` or upload a file.
    - **Email and Forms are inside the program** (decided on 2026-12-29, and **not yet seen by the founder**). The build of the server makes both for WebAssembly, packs them, and puts the packages in the program's own file, as it does with the core for browsers. *Why:* the signature on the program covers them then. There's no second signature, no other key and no extra step when we publish, and nothing to download. *Alternative:* files of their own beside the program, signed with the release keys. That is one more thing to sign, to publish and to get wrong.
    - **Nothing is installed by itself.** The page lists them, turned off, with a button that leads to the ordinary approval.
    - **When the program changes, an installed one goes along,** forward and back, with everything it keeps. If it wants or adds something that nobody has approved, the old one goes on until an administrator approves the new one. What an administrator has turned off or removed stays so. If they go back to another version than the program's, that stays until the program changes again.
    - **A site that goes back to an older version keeps its plugins.** One that needs something newer stops, and starts again when the site does have it. The others go on. The set says which permissions a plugin has in two parts, because 0.7.0 can't read a set with a permission that it doesn't know.
    - **It goes along when the new program has the visitors,** because the one before may not know how to run it. On the way back, that happens first. If another copy of the site is still an older program and can't run it, it's tried again an hour later.
    - **Their number is that of the program,** and a test says so. *Why:* a site compares the numbers. The same source gives other files on another kind of computer, so their checksums can't say which one is newer.
    - **The folder only offers.** Nothing in it runs, and changing it does nothing, until an administrator approves it. The site runs a copy of its own.
    - **The menu always shows Plugins,** to whoever may change them.
44. **Signatures:**
    - **Ours** have none of their own. They're ours because they are inside the program (Decision 43). What somebody uploads or puts in the folder never is, whatever key it has. After it was approved, the database says that a version is ours, because the next program has another one inside. *Why that's enough:* whoever can write there can also approve a key.
    - **One's own or an agency's** is signed with a key of theirs. An administrator approves that key once, after a warning. *Why:* everybody must be able to write a plugin for their own site without asking us. The approval can be withdrawn. In the same step, every plugin that is signed with that key is turned off, and the page says why.
    - **Unsigned** plugins only run in development.
    - **An author's key is made on their own computer,** by the tool for plugins, the first time that they need it. *Why a program of its own:* nothing that signs is in the one that people run their site with.
45. **No plugin can take another's place.** A name belongs to the key that first came with it on that site. Another key needs a new approval. `email`, `forms` and `shop` are ours also where they aren't installed, so somebody else's always takes that approval, even with a key that is trusted already.
    - **A name that looks like another's** is allowed, and the page where it's approved says so.

## The first plugins

46. **Email first.** It's written already, was built so that it could move (0001/D85), and tests the network, secrets and trying again.
    - **It has one hook, `send_email`,** and the site has the list of emails that wait. An email is encrypted there, and deleted as soon as it's sent or given up. *Why the site and not the plugin:* every plugin that sends email then tries again the same way, and none of them has to keep people's emails.
    - **When several plugins can send email,** the first one that has its settings does it. The page where it's approved says that it sees what is in the emails.
    - **It's tried again for three days,** first after a minute and at last every six hours. The page of the plugin shows what isn't sent, and why, without the address.
    - **The site uses it for invitations.** The person who invites can still copy the link. Without a plugin for email, nothing looks different.
    - **Reports about emails that never arrived** come to `/p/email/reports`, signed by the supplier, and are on a page of the plugin. Only those about emails from this site are kept. An administrator can say there that an address works again. Then it's also taken off the supplier's lists, if the plugin has a key for that. A mail server has no such reports: what it refuses, it refuses at once.
    - **It comes with the program** (Decision 43).
47. **Then a small one for forms,** which tests tables, admin pages, elements and personal data. It's in `plugins/forms`.
    - **A form is made in the builder** from questions that people write an answer to, choices and dropdowns, and can have anything else in it. A visitor needs no scripts. An answer is checked against the form as it's published.
    - **It can send each answer to one address,** which the owner types. A plugin can never choose who gets an email (`send-email:to`).
    - **What programs send** is stopped by a field that people don't see, and by the site's limits. There is no picture puzzle.
    - **It isn't in the releases yet,** as with email.
48. **Then the shop,** which tests the rest, and runs the marketplace. It's free, and inside the program as the two before it. What it needed was made for every plugin: types of content, a panel beside an entry, resources in the API, sums, hooks for other plugins, set times, emails to people in the plugin's data, webhooks, and a warning before the space is full. [Record 0019](0019-shop-and-marketplace.md) says how each works, under Decision 29. **Its products are built,** and it isn't in a release yet.
    - **Everything that a plugin has in the menu is together,** under its name, when it's more than one thing.

## Build steps

1. **Trials, before anything else is built (done on 2026-12-28).** A call takes some 0.03 ms there and back, and 0.15 with 50 titles on a quiet site. A quiet plugin takes 3 to 12 MB. All 31 hostile plugins were stopped, and the server went on. The same file gave the same answers in Chromium, Firefox and WebKit. *Left to try:* a small server, older Linux versions and Safari itself.
2. **The program, the interface and the limits,** with plugins written to break out, never end, fill the memory and lie. Many calls at once, and a Mac program that Apple has approved.
   - **On a real computer with an Intel processor (2026-12-28):** all 58 tests passed, with every wall up. It was a Xeon at 2.4 GHz with Linux 6.12, in a container. Its processor is slower than that of the Mac in the trials, and we don't know how busy the computer was. So a call took longer:

     | | Median | 99 of 100 within |
     | --- | --- | --- |
     | One title | 0.31 ms | 0.79 ms |
     | 50 titles | 0.64 ms | 0.92 ms |
     | One that asks the site once | 0.66 ms | 1.08 ms |

     With pauses of 5 ms between the calls, the medians were 0.49, 0.79 and 0.99 ms, and 99 of 100 were within 1.28 ms.
   - **Once more on such a computer (2026-12-29),** with Linux 6.12 in a container that has Docker's own seccomp filter, and as an ordinary user: all 53 tests of the plugins' program passed, with every wall up. So did those of the package, the kit, the SDK, Email and Forms, and the server's own tests of plugins on SQLite. **On Linux with an ARM processor** they all passed on the same day, with every wall up too.
   - **A Linux program for Intel can't be tested this way on a Mac with an Apple processor.** The Mac translates it, and the plugins' program was stopped before it had begun. We think that the walls refuse what the translation needs.
   - **To run the plugins' tests on such a computer,** from a copy of the code, with Docker:

     ```sh
     docker run --rm --init --platform linux/amd64 -v "$PWD":/source:ro -e CARGO_TARGET_DIR=/build \
       -e DATABASE_URL='sqlite:///tmp/testing.sqlite?mode=rwc' rust:1.100.1 bash -c '
         useradd -m tester && mkdir /build && chown tester /build && chmod -R a+w /usr/local/cargo /usr/local/rustup &&
         su tester -c "export PATH=/usr/local/cargo/bin:\$PATH && cp -r /source ~/work && cd ~/work &&
           rustup target add wasm32-unknown-unknown && export RUST_TEST_THREADS=4 &&
           cargo test --locked -p componentor-plugin-host -p componentor-plugin-kit -p componentor-plugin-package -p componentor-plugin-sdk -p componentor-email -p componentor-forms-plugin &&
           cargo test --locked -p componentor-server --lib --test all -- plugin"'
     ```

     Not as `root`: some of the walls are there for ordinary users only.
3. **`plugin.json`, permissions, signatures and the numbered set.** Turning on, off, updating and going back, while visitors ask without a break.
4. **Hooks,** the first dozen (built).
5. **Tables, settings, secrets and the network** (built). Email moved in.
6. **Admin pages, elements, addresses and AI tools** (built). Forms, the page for personal data, and reports about emails that never arrived.
7. **The SDK, its test tools and the documentation** (built). [docs/plugins](../plugins/README.md) begins with a page that makes a whole plugin. A test follows that page word for word, installs what comes of it and uses it in a site, so the page can't go out of date. The program `componentor-plugin` (`crates/plugin-kit`) makes the folder of a new plugin, checks it as a site does, builds it, signs it and packs it.
   - **Left for later:**
     - **Sending a visitor on to another website** after a form, such as one where they pay. An address that takes a `call` can do it already. The shop needs it, and it takes a decision about how the visitor is told.
     - **Pages of plugins in the API,** so that the apps have them.
     - **Tools of plugins for the AI in the browser.** Those that people have connected have them.
     - **Writing an element's texts on the canvas.** People write them in the panel.
     - **Trying a plugin's connection to a mail server without a site.**
   - *Not tried yet:* the first page with somebody who has never seen the code. Only that shows whether it takes an afternoon.
8. **The browser.** Installing, approving, turning on and off, updating, going back, removing and bringing back are tested without scripts, with a finger on a phone and with the keyboard alone.
9. **A security review** of its own, before anyone else's plugin can be installed with a click. All of the code was read for it on 2026-12-29, by the same hands that wrote it. A second reader read it after that.
   - **What it looked at:** what a call may take, what a plugin may reach, its approval and what an update asks for, signatures, one that crashes or hangs while a page is shown, what it puts on a page, turning on and off, and removing it with its data.
   - **What was wrong, and is mended with a test:**

     | | How serious | What happens now |
     | --- | --- | --- |
     | A stranger could pause a plugin with what they wrote after the `?` of a page, when it has an element that is made for each visitor. If the plugin checks what is published, nobody could publish. | Medium to high | What fails there doesn't count, and neither does what somebody tries in the builder. |
     | The limit on space counted a text once, also when it was written to every row of a table. | Medium | It counts for each row. |
     | When the server stopped while it deleted a removed plugin, its tables could stay for good, and nobody saw them. | Medium to low | The next round deletes what belongs to no plugin. |
     | A form in a list could say that it was sent from an entry of another type than the list has. | Low | It's refused. |
     | In SQLite, a number that grew too large became a decimal, and its row couldn't be read any more, not even for the page Personal data. | Low | It's read as the largest number there is. |
     | A visitor could wait up to 10 seconds for something that was made again without anybody waiting. | Low | At most 2, as for the plugin itself. |
     | The page where a plugin is approved didn't say that whoever sends the site's emails can use the links in them. | Low | It does, with the mark for what is about people. |

   - **What the second reader found, and is mended with a test.** Nothing led out of the sandbox, to the database itself or to more rights:

     | | How serious | What happens now |
     | --- | --- | --- |
     | The name of a table in the database came from the name of the plugin. With about an hour of searching, somebody could find a name for theirs that led to the tables of another plugin. | Medium to high | A table gets a name by chance, and only the site's register says whose it is. |
     | One change could hold up everybody who saves something on a site with SQLite, for 10 seconds or more. | Medium | Decision 13: 1,000 rows, 1 second, and then it's the site's turn. |
     | A plugin that was off still showed what it had given an element, also after a person in it was deleted or an entry in it wasn't published any more. | Medium | That is never shown again, and deleting a person deletes it. |
     | A tool that said it only reads could send something to another server or delete something there. So could an element or a page. | Low to medium | They can only fetch. |
     | When many strangers called a plugin at once, the calls that waited in line counted as its failures. It could be paused, and then nobody could publish if it checks that. | Medium | Waiting doesn't count, and strangers never get all of its places. |
     | An update didn't say which pages, addresses and tools were new, or that it was an older version. What the plugin calls its own settings stood in the site's own sentence. | Low | The page says all of it, and what the plugin calls something stands in quotes, below. The command says it too. |
     | A person's address with capitals in it wasn't found, and so not deleted. | Low | Decision 31. |
     | A list said which headers a plugin must not get, and some were missing. | Low | It gets those that it has named. |
     | While a plugin was tried, for up to 10 seconds for each of its examples, nothing could be turned off. | Low | Decision 33. |
     | The limit on space didn't count the indexes. | Low | It does. |
     | An element with a place of its own (`position: absolute`) could cover the title and the first part of a page, and on some pages the header. | Low to medium | It stays inside the content of the page. |
     | *Found by us, while reading the rest:* a table of functions took memory that nobody counted, up to 3 MB in each call. | Low | It counts. |

   - **Two things were right, and have a test now:** a module with threads is refused, and one that asks a new question whenever it should make room for an answer is stopped.
   - **What stays as it is:**
     - **A plugin that may read something and send something can send what it read.** The page says both before anyone approves it. Nothing else could stop that.
     - **An element can use the names of our own styles,** and so look like another part of the page. It still can't run a script, cover anything outside the content of the page, or ask for a password or a card.
     - **Bringing back a removed plugin takes the right to turn plugins on,** and not the one to install them, as somebody has approved that version already. Only administrators have either.
     - **Large answers take some of the server's own memory** while they're read, for at most 16 calls of each plugin at once.

The workshop where AI tools write plugins (0001/D84), and the marketplace, come after this, each with a record of its own.

## Testing

49. **What must be proven:**
    - No request fails while a plugin is installed, updated, turned on, turned off, paused and removed.
    - The server and the browser give the same answers, with the same plugins and the same tests.
    - Every permission has a test that tries without it.
    - A plugin that has full control of its own program still gets no file, no connection and nothing of another plugin.
    - All four databases.

## Points in earlier records that this changes

- **0001/D58:** hooks everywhere is the goal, and we get there step by step (Decision 17).
- **0001/D68:** "its signature must be valid" also covers a key that the owner has approved (Decision 44).
- **0011/D8:** hosted sites need their new review before plugins, as it says there.

## What this rests on

Read at the source on 2026-12-28:

- [Wasmtime's releases](https://github.com/bytecodealliance/wasmtime/releases) and [security notices](https://github.com/bytecodealliance/wasmtime/security/advisories). 48.0.12 is the newest of the long-term version. The two critical ones are [GHSA-wpp4-fx5c-2pjv](https://github.com/bytecodealliance/wasmtime/security/advisories/GHSA-wpp4-fx5c-2pjv) and [GHSA-grwg-pjfq-cww7](https://github.com/bytecodealliance/wasmtime/security/advisories/GHSA-grwg-pjfq-cww7).
- [How long each version is supported](https://docs.wasmtime.dev/stability-release.html).
- Pausing WebAssembly in browsers: MDN's compatibility data for `WebAssembly.Suspending`.

- [jco](https://github.com/bytecodealliance/jco), the Component Model's tool for browsers. Its introduction calls it an experimental project with no guarantees, and what it needs to wait for an answer is marked as experimental too.
