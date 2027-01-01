# 0020: A plugin can do almost anything

- **Status:** The founder decided the direction on 2026-12-31: plugins have full freedom to run any code they like and to talk to any other server with any protocol, and the core only has the hooks and the wiring that connect them with the CMS. How it's done below is ours and **not yet seen by the founder.** Nothing is built.
- **Date:** 2026-12-31. Built after 0.9.0 and the website features that follow it.
- **Scope:** What must be added to [record 0018](0018-plugins.md) so that a whole application, with its own screens, sign-in and connections, can be a plugin.

**In short:** the core has hooks and wiring, and never a feature that only one kind of plugin needs. If a plugin can't do something, the wiring is missing something, and that's what we build. Each ability is a permission that an administrator approves. Three things stay with the core, because everybody's safety rests on them: the sign-in session, the site's secrets, and other plugins' data.

---

## Screens of its own

1. **A plugin can ship a finished web app:** HTML, styles, scripts and files, built with any tool. It has full pages under a prefix that it asks for, such as `/app`, and full pages in the dashboard. An administrator approves the prefix. It can't take an address that the core, a page or another plugin has. This changes 0018, Decision 41.
2. **Parts described as data stay,** as the quick way and not the limit (0001/D57).
3. **The app never runs as part of the site's own pages.** *Why:* a script there could do everything that the signed-in administrator can, whatever its permissions say. So `plugin.json` would mean nothing. This is 0001/D57, and it stays.
    - **How:** the core answers at the address with a thin page of its own. The app fills all of it, in a sandbox with an origin of its own. A bridge gives it the address, the language, the look of the site, who is signed in, a small storage and calls to its own plugin.
    - **Its router works as usual** through the bridge, only under its own prefix.
    - **Or a host name of its own,** such as `app.example.com`, when the owner sets one up. Then nothing in the browser is missing, such as service workers and databases. Addresses under the prefix lead there.
    - **One app can use several plugins.** The bridge reaches a second plugin when both name each other in `plugin.json` and the administrator approves it. The core tells each plugin who is signed in, and no plugin can say that for another.
    - **Uploads go through the bridge:** several at once, with progress for each, and they can be stopped and tried again.
4. **What the trial showed** (2026-12-31, Chromium, Firefox and WebKit, a page sent with `Content-Security-Policy: sandbox` and no frame):
    - Module scripts and calls with a token work in all three. The app couldn't read the dashboard, and its requests there carried no cookies.
    - `pushState` is refused in WebKit. In Chromium and Firefox, the app could show `/dashboard` in the address bar. *So* the thin page with a bridge, and not the header alone.
    - **Not tried yet, and must be tried before anything is built on it,** on a real iPhone and a real Android phone:
      - the frame with the bridge, the keyboard and scrolling
      - the code from an SMS that the keyboard suggests (`autocomplete="one-time-code"`)
      - a PDF and a spreadsheet: downloaded, and opened in a new tab
      - printing and the camera
    - **If the suggested code doesn't work in the frame,** the sign-in has a page of the core's own that shows the steps and fields that a plugin describes. The plugin still decides what they are.
    - **If downloads don't,** the app opens an address of its plugin (Decision 22), where the session decides who may have the file.

## Signing in

5. **A plugin can be a way to sign in,** with its own steps, screens and words in any language. A code by SMS is wholly a plugin: it makes, sends and checks the code. This is 0001/D75.
6. **The core makes the session.** The plugin says which account it is, by the key that the plugin itself has given it (Decision 9). So the plugin decides what a phone number means, such as when several people share one. The core also keeps the limits on how often somebody may try.
7. **A sign-in from a plugin reaches only the roles that an administrator approved for it.** It's never the fresh check for the core's sensitive actions. *Why:* otherwise a plugin with a fault could sign in as the owner.
8. **A plugin can define roles and rights,** and only give roles of its own. Such a role can open the dashboard. The person then sees that plugin's pages and their own profile, and nothing of the core, unless an administrator gives them more.
9. **A plugin can have accounts,** also without an email address, and also many at once from a task with nobody present.
    - **Each has the plugin's own key,** such as an id from an older system. Making one that exists changes it, so a task can be repeated.
    - **It can change and close** those it has made, and no others. An account that also has a role from the core keeps that role, and only an administrator can change it.
    - **Each gets an answer of its own.** One that is refused comes back with the reason, and the rest of the step goes on.
    - **Two ways to sign in to one account:** the person links them, by being signed in with the first and then going through the second. The core keeps the link. No plugin can link by a phone number, a name or an email address that looks the same, because numbers change hands. An administrator can link them by hand, and the person is told.

## Any code, and any server

10. **A plugin can run any code that can be built for WebAssembly,** in any language that can, with ordinary libraries. For that, the core gives plugins WASI, the standard way for such programs to reach a clock, chance, files and the network, beside our own functions. *Why:* today only code that is written for our functions loads. An ordinary library that expects a clock or a connection doesn't, so people must write again what exists.
    - **A trial showed that it works,** on macOS and Linux: a finished database driver and two other clients, in Rust.
    - **We use WASI 0.2,** and 0.3 when Wasmtime calls its part for it stable and the libraries support it. Plugins in today's form go on beside it, with the same functions.
    - **Libraries that need threads, or files of the computer, don't work.** Go isn't ready: some of its calls fail.
    - **An author adds a library as in any program.** Our command sets up what WASI, tokio and C code need, and says what is missing.
11. **A plugin can talk to any server, with any protocol:** TCP, UDP and TLS, to any host and port, or a protocol of its own. `plugin.json` says either which servers, or `any`. An administrator sees that and approves it once. The core knows nothing about what is said, so it has no drivers for databases, SMS or anything else.
    - **The site opens the connection, and hands it over.** It looks up the name, checks the address, connects, and gives the open connection to the plugin's program, which can't make one itself. *Why:* then a hole in Wasmtime doesn't open the network either. When the plugin's program could connect by itself, our tries reached servers that nobody had approved, on macOS and on Linux. It costs the plugin no more.
    - **At most 64 connections at once,** and a plugin can't listen for others. What comes in comes through its addresses (Decision 22).
12. **Servers in the network of the site** work too, when the administrator approves it. `any` doesn't include them. Whoever runs the server can forbid it. On sites that we host, our own network can't be reached, because it's other people's sites that are there.
13. **Connections can stay open** in a service: a part of a plugin that runs all the time, such as one that listens to a queue or a chat. The core starts it, starts it again when it fails, and moves to a new version of it.
    - It's a program of its own, with a share of a processor. A new version is ready before the old one stops. The same message can come twice, so a service must be able to take that.
    - Services and connections are for sites on a server, and not for a site that runs in a browser.
14. **Secrets:** the core can put a password in, so that the plugin doesn't see it. That needs a protocol that the site knows, such as HTTP. For any other, and when a plugin must work with it itself, it asks for `read-secret`.
    - It's written once, and nobody can read it in the dashboard afterwards.

## Work in the background

15. **Tasks** with progress, that can be stopped and go on again. They're made of steps, and what is done is kept after each step, so a restart loses at most one.
    - **A step can wait for a long answer** that comes in pieces, such as from an AI, for many minutes. What has come can be kept on the way.
16. **An administrator can raise the limits** of a plugin: time, memory, space, size of answers. Whoever runs the server sets how far. Time has two limits: what the plugin works itself, and what the clock shows while it waits for others.

## Data

17. **Questions over several of its own tables,** with sums and groups, search in several columns, and sorting that follows the language (0004/D23).
18. **Large reads and writes in steps,** without a limit on how many in all.
    - **A content type of a plugin** can have versions that never change once they're published, and a page of the plugin's own for editing.
19. **A second set of tables** that is filled and checked while the first is in use, and then takes its place in one step.
    - **Who may get in goes with it.** The plugin's keys, its links from a sign-in to an account, and the roles it gives belong to the set. Accounts that are made for the second set open nothing until the switch. So the tables and the people always fit together, and there is no order to get wrong.
    - **Files go with it too.** Those that only the second set has are deleted with it when the check fails. The same file in both is kept once.
    - **The first set is kept** until the plugin or an administrator lets go of it, so the switch can be undone. What was changed after the switch is then lost, and the page says so.
20. **Not free SQL.** *Why:* it would have to be written for four databases, and in one of them nothing could keep a plugin out of other tables. When a question can't be asked, we extend the language of questions.

## Files and addresses

21. **Files of its own:** store, read, and hand out in pieces, after the plugin has said who may have them. They count in the plugin's space, which is 100 MB until the owner raises it (0018, Decision 30). While there are two sets, both count.
    - **A file that somebody sends in isn't trusted.** The plugin can read its first bytes and decide before the file is kept. It's handed out as a download, never from an origin that has the session.
22. **Addresses of its own with any method,** parts such as `:id`, status, headers, and answers in pieces. A function that makes a file gets more time than one that a page waits for. A trial of certificates as PDF took 0.27 s and 28 MB at worst.
23. **Cookies** through the core, with names that belong to the plugin. *Why:* a cookie's path keeps no other address on the same host from getting at it. A plugin never sees or sets the session's.

## Is WebAssembly enough?

Yes, with WASI and services. What held plugins back was our own short list of functions, and our limits. Programs built for one operating system don't run, because nothing would then hold a plugin to what the administrator approved.

## Order

24. The trial of WASI with a finished database driver is done, and the idea holds. The trial of screens with the bridge remains. The walls must also be tried on x86-64, and the check of a server's certificate, before plugins with connections are released. Then connections and services, screens and addresses, sign-in and roles, data and files, tasks. Each comes with a small plugin that tests it, for everybody to read.
