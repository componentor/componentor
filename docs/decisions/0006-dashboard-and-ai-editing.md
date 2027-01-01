# 0006: The dashboard and AI editing

- **Status:** Approved by the founder on 2026-12-22, including the four changes at the end. The design language (step 1) is built, and the founder approved it the same day. Setup, sign-in, users and roles (step 2), the page format, drafts, operations and API (step 3), Posts and Pages (step 4), connecting AI tools (step 5), and marked AI changes, the live view and the Event log (step 6) are built too, and the founder hasn't seen them yet; see [As built](#as-built).
- **Date:** 2026-12-22
- **Scope:** The first version of a site that someone can use: sign in, write and publish pages in the dashboard, and let an AI tool do the same work. It covers the first parts of pieces 3 to 7 in 0001.

**How to read it:** **Decided** points come from earlier records. Everything else was a recommendation that the founder has approved, with its reason, and an alternative where there is a real one. **Verified** claims were checked against the official pages on 2026-12-22. **Unverified** ones still need a test.

**In short:** you install Componentor, make a page in the dashboard, and connect Claude. You ask Claude to change the page. The change appears in the draft, marked as made by AI. You keep it or undo it, and publish.

---

## Decided earlier

- The dashboard, AI tools and other programs use the same operations, with the same permission checks (0001/D30, D48).
- Every AI change is saved as a version and can be undone (0001/D31).
- Everyone edits a draft, also of a page that is already published (0005, Decision 9).
- AI tools can't publish unless a setting allows it (0005, question 1).
- No token lasts more than 30 days, and access tokens last 15 minutes (0001/D52).
- The menu, the phone support, the motion and our own icons (0001/D3, D4, D60, D61).

## What the first version has

1. **One complete path, from installing to publishing,** before any part gets wide.

   | In the first version | Later |
   |---|---|
   | Setup, sign-in with a passkey, users and roles | Google, GitHub and Apple sign-in to a site |
   | Posts, pages and custom post types: list, search, edit, trash | Categories and menus in the dashboard |
   | Writing with headings, text, lists, quotes and links | Media library, and then images in pages |
   | Drafts, preview, publishing, history and undo | Scheduled publishing, comparing any two versions |
   | Connecting AI tools, and reviewing what they did | The Translate button, AI inside the dashboard |
   | A simple built-in look for published pages | Themes and the website builder |

   *Why:* a site that does little, but all the way through, can be tried by real people. *Alternative:* finishing each piece in 0001's build order before the next. Then nobody could try anything until piece 7.
2. **The menu shows only what works.** Items appear when they are built.

## The dashboard

3. **The server makes the pages, and our own web components add the rest,** with no outside framework (0001/D46). Lists, forms and settings also work before the scripts have loaded. The text editor needs JavaScript.

   *Alternative:* one large JavaScript app. It would be slower to open on a phone.
4. **The design language comes first** (0001/D4): colors, spacing, type, motion, and about 20 parts such as buttons, fields, tables and dialogs. They get a page of their own, which the founder sees before any screen is built.
5. **The first screens:** Dashboard, Posts, Pages, the edit screen, Users, Settings, Event log, and AI connections (under Settings). The Dashboard shows drafts, recent changes, and what AI tools did since you were last there. Event log is in the main menu until Tools has more in it (founder, 2026-12-22), and then moves there (0001/D79).
6. **English and Norwegian from the first screen,** in Fluent (0004, Decision 25).

## Writing a page

7. **The ordinary editor and the website builder use the same page format** (0005, Decision 5). The ordinary editor knows a few text elements. The builder adds the rest later, and opens the same pages without converting them. *Changed by the founder on 2026-12-27:* pages have only the builder, and the ordinary editor is for posts and custom post types (0005).
   - Bold, italics and links are stored as marks on the text, not as HTML.
   - Every paragraph has an ID, so an AI tool can change one paragraph, and translations can follow the original.
   - This is for the main content. Extra fields of the type `rich_text` keep the rule in 0002: stored as written, and always cleaned before they are shown.

   *Alternative:* saving HTML now and converting later. Every page made before the builder would then have to be converted.
8. **Saving is automatic, publishing never is.** The buttons are Preview, Publish and Discard changes. Autosaves become one version per editing session (0005, Decision 9).
9. **Two editors at once:** you see who else has the page open. Changes to different paragraphs are both kept. If two change the same paragraph, the last one wins, the other person is told, and the older text is in the history. **Since 0.4.0** that is only so when they change the same words ([record 0005](0005-website-builder.md), step 4).
10. **You see AI changes as they happen** while the page is open, through a small live connection in the core. Without one, the page shows them the next time it is loaded.

## Connecting an AI tool

11. **How it works for the owner:** Settings → AI connections shows an address to paste into the AI tool. The tool sends you to your own site, where you sign in and see what it asks for. You choose what it may do, and it's connected.

    | Permission | From the start |
    |---|---|
    | Read content, also drafts | on |
    | Write in drafts, and make new ones | on |
    | Move to the trash | off |
    | Upload pictures (added by 0009, Decision 22) | off |
    | Create content types and fields | off |
    | Publish | off, and only possible when the site's setting allows it |

12. **An AI tool never has more rights than the person who connected it.** If the person loses a role, the tool loses it at once.
13. **What AI tools can't do in the first version, whoever connects them:** change users, roles, sign-in or other connections, read secrets, delete for good, or add scripts. *Why:* text on a page can trick an AI. This limits what a trick can lead to. Building plugins and themes with AI comes later, with rules of its own (0001/D84). **This narrows 0001/D30,** which says that every action in the admin is an AI tool.
14. **A connection must be renewed at least every 30 days,** by signing in again. It ends after 7 days without use (0001/D52). The dashboard shows each connection, when it was last used, and a button to end it.
15. **A few general tools instead of a set for every content type.** **This changes 0001/D30.**

    | Tool | What it does |
    |---|---|
    | `get_site` | languages, content types and their fields, and what this connection may do |
    | `find_content` | search and list |
    | `get_content` | one page, as an outline first, with paragraph IDs |
    | `create_content`, `edit_content` | make a draft, or change one. All changes in a call succeed, or none do |
    | `trash_content` | needs its own permission |
    | `list_changes`, `undo_changes` | the history, and undoing the tool's own changes |
    | `get_preview` | a private link that lasts 15 minutes |
    | `publish_content` | needs its own permission |
    | `create_content_type` | needs its own permission |
    | `get_content_type`, `change_content_type` | the draft of a content type, with the same permission. A person publishes it (0015, decision 45) |
    | `find_for_field` | what a field can point at: entries, terms and people (0015, decision 46) |
    | `find_pictures`, `get_picture`, `change_picture` | search the library, look at a small copy, and describe (0009, Decision 21) |
    | `upload_picture`, `get_upload_address` | need their own permission (0009, Decision 22) |
    | `trash_picture` | needs the permission to move to the trash. Restores too |

    *Why:* a site with 20 content types would otherwise have well over 100 tools, and AI tools choose worse among many. *Alternative:* separate tools per type, as 0001 says. Each is a little easier to describe.
16. **Errors teach.** A refused change says what is allowed, so the AI can correct itself. An edit names the version it started from, so it can't overwrite something newer.

## Seeing and undoing what AI did

17. **Changes by AI are marked in the page,** with who connected the tool and which tool it was. You can keep or undo each change, or all of them.
18. **Undo works on one change, or on a whole session.** The connection doesn't tell us which conversation a change belongs to (verified: the newest MCP version has no sessions). So we count changes from the same tool as one session until it has been quiet for 30 minutes.
    - Undo is a new version, so it can be undone too.
    - If someone has edited the same paragraph since, we show both and ask. Nothing is overwritten silently.
19. **The Event log says** what was done, by whom and through which tool, also what was refused.

## Which AI tools can connect today (verified)

| | Who can connect their own site |
|---|---|
| **Claude** | all plans; the free plan has room for one connection |
| **ChatGPT** | OpenAI's help page lists Business, Enterprise and Edu, on the web. Whether Plus and Pro can isn't clear from its pages |
| **Gemini** | personal accounts, 18 or older, **only in the US** and only in English for now |

20. **Order:** Claude first, then ChatGPT, then Gemini. All three get the same connection. Nothing is built for only one of them.
    - We say that a tool works only after testing it. For Gemini we need someone in the US to test with.
    - ChatGPT and Gemini ask the user to confirm changes by default. That comes on top of our own rules.
21. **Technical basis:** MCP version 2026-07-28, and the version before it for tools that haven't moved yet.
    - **Sign-in** is OAuth 2.1 with PKCE, on the site itself. Tools identify themselves with a Client ID Metadata Document. The older automatic registration (DCR) is supported too, with limits, because Gemini's page names it. The rest of Gemini's requirements are unverified.
    - **We fetch that document from an address a stranger chose.** So the fetch is limited in time and size, and can't reach the server's own network.
    - Laravel for Rust has no OAuth server and no MCP. Both are ours to build and are reviewed as security code.
22. **The site needs a public HTTPS address** for Claude, ChatGPT and Gemini in the browser, because they connect from their own servers. For a site on your own computer, tools that run there, such as Claude Code, can connect directly.

## Sign-in to a site

23. **Built once, used by both apps.** Passkeys, recovery codes, sessions and limits already exist for componentor.com accounts. They move to a shared crate, with their tests, and the site uses the same code.
24. **Setup follows 0001/D77:** language, database, title and a first administrator with a passkey or a password (0001/D66, changed on 2026-12-27), protected by a one-time code.
25. **Roles:** administrator, editor, author, contributor and subscriber, checked in the core (0002, Decision 5).

## Testing

26. As everywhere: all four databases, three browsers, phones, and accessibility checks. In addition:
    - **Attacks:** an AI tool beyond its permissions, stolen and reused tokens, a false tool that pretends to be Claude, hidden instructions in a page, and scripts in pasted text.
    - **Undo:** any series of changes by people and AI, then undone, gives the same page as before.
    - **Real tools:** a fixed list of requests, such as "close at 14 on Saturdays", run in each AI tool before a release and judged by a person.

## Build steps

Each step ends with something the founder can try.

1. **Design language:** the parts on one page. *You see:* the look, in light and dark, on a phone and a computer.
2. **Setup, sign-in, users and roles.** *You can:* install a site and sign in.
3. **Page format, drafts, and the shared operations and API.** *You can:* see it in the tests and the API documentation. It has no screens.
4. **Posts and Pages:** lists, editor, preview, publishing, history and undo. *You can:* run a simple site by hand.
5. **Connecting AI tools.** *You can:* ask Claude to change a page, and undo it.
6. **Marked AI changes, live view and Event log.** *You can:* do what the preview on componentor.com shows.
7. **Security review, then a public test version.**

Steps 1 and 3 can be done at the same time.

## Approved by the founder

On 2026-12-22, together with these four changes to what was decided or promised earlier:

1. **A few general AI tools instead of a set per content type** (Decision 15, changes 0001/D30).
2. **AI tools can't touch users, sign-in or scripts, or delete for good** (Decision 13, narrows 0001/D30).
3. **The order of work:** a thin version of pieces 3 to 7, instead of one piece at a time (Decision 1).
4. **The home page:** "everything from one conversation" becomes "everything from one session" (Decision 18). The answer about AI tools should also say that Gemini allows this only in the US for now. The founder sees the new texts before they go live.

## As built

The look of the dashboard, which is its colors, parts, frame and icons, is in `crates/design` since 2026-12-27, because the account pages of componentor.com have it too (0003).

Step 2: what both apps use to let people in is in `crates/accounts`. The site's users and roles are in `crates/core/src/access`, and its setup, invitations and links in `crates/server/src/people`. The screens are in `crates/server/src/http/handlers/dashboard`. The founder hasn't seen the details below yet.

- **Setup always needs a link from the server,** also on `localhost`. This differs from 0001/D77. *Why:* behind a proxy on the same machine, a stranger's request looks like one from `localhost`. The link works for 24 hours, or until there is a newer one.
- **Setup doesn't ask about the database.** The server already needs one to start.
- **The codes of links come after the `#` in the address.** Browsers don't send that part, so no log gets them. The database has only their hashes.
- **A site offers passkeys, passwords (since 2026-12-27, 0001/D66) and recovery codes, but no authenticator app.** Someone who lost their passkey or forgot their password signs in with their email address and a recovery code. Without those, `componentor-server login` prints a link that signs them in once, within 15 minutes.
- **An invitation is a link that the inviter sends themselves.** It works once, for 7 days, and only while the inviter may still give that role.
- **Nobody can give a role that does more than their own,** or change someone who can do more. The last administrator can't leave, be removed or get another role.
- **Someone who is removed is signed out everywhere, and how they signed in is deleted.** If they have written something, their name stays with it.
- **Inviting, changing roles and changing how you sign in take a fresh check** from the last 10 minutes (0003, Decision 44).
- **The API knows whoever is signed in to the dashboard,** and only for requests from the site's own pages. Scripts on other sites can't call it.
- **What people do about sign-in and users is in a log of its own,** `audit_log`. The Event log reads it there (step 6).
- **Without HTTPS, setup and sign-in in the browser work only on `localhost`.** The session cookie needs it.

Changed in step 2 after a security review on 2026-12-23. The founder hasn't seen these yet either.

- **The server prints the setup link by itself only in a terminal.** Anywhere else, such as in a container, what it prints is collected as a log. There it only says how to run `componentor-server setup`, which prints a link when someone asks for it. A container that was given a terminal of its own (`docker run -t`) counts as one, so its log has the link.
- **A new setup link ends every earlier one,** also for someone who has opened theirs but isn't finished. With `cargo dev`, that happens at each restart until the site is set up.
- **Browsers are told to use only HTTPS for the site, for a year,** in production and with an `https://` address in `APP_URL`. The control plane already did. `STRICT_TRANSPORT_SECURITY=false` turns it off, for an owner who may have to go back to plain HTTP. Turning it off later doesn't make browsers forget.
- **A proxy that isn't in `TRUSTED_PROXIES` is noticed, but never trusted by itself.** Without the setting, everyone behind the proxy shares one limit for signing in, so one stranger can block it for all. The server says so once in its log each time it starts, with nothing from the request. In a container whose port is published on `127.0.0.1`, `TRUSTED_PROXIES=gateway` stands for the container's gateway, so nobody has to look up its address. It isn't trusted without that word: the server can't see how its port is published, and with one that is open to the internet, strangers can come from the gateway too.
    - *Administrators see it on the first page,* but only when their own request came through such a proxy. *Why:* strangers can send the same headers, but not in an administrator's request. So they can't make the message show, and nothing is stored.
    - The message names the address the request came through, and says to change nothing if it isn't the owner's own proxy.
- **A visitor without a session doesn't get one just for a message.** The message's name is in the address of the next page instead, such as `?say=link-over`, and a page says only what is on a fixed list. A visitor still gets a session when they ask for a passkey, open a link that works, or come from an AI tool. All three have a limit for each address.

Step 3: the page format is in `crates/core/src/page`, permissions in `access`, and the operations in `operations`. The API is in `crates/server/src/api`, and its documentation in `docs/api/openapi.json`. The founder hasn't seen the details below yet.

- **The first elements are `core/heading`, `core/paragraph`, `core/list`, `core/list-item` and `core/quote`** (Decision 7). A page has at most 2,000 elements, 20 levels and 2 MiB. A text has at most 50,000 characters. Marks count in Unicode code points.
- **The field `content` of every post type is a page.** It was rich text before.
- **An edit names its version, and is done on the newest one** (Decisions 9 and 16). If someone else changed the same part since, a person wins and gets back what they wrote over. An AI tool is refused and gets both texts. *Why the difference:* Decision 9 is about people, and Decision 16 says an AI can't overwrite something newer.
  - **Limits in 0.3.0 that 0.4.0 doesn't have** ([record 0005](0005-website-builder.md), step 4). There, a save says what the window had seen of each part, and the site keeps the answer to the last save of each window. In 0.3.0: a sitting keeps only its last version, so when one person writes the same text in two windows, the site can't always tell what the slower window had seen. Then one window's words can be written over without a message, and they aren't in the history. And when the answer to a save is lost, so is the list of what that save wrote over; what others wrote is still in the history.
- **Autosaves become one version** as long as the same person edits in the dashboard, nobody else edits in between, and there are less than 30 quiet minutes. Each request from an AI tool or a program is a version of its own.
- **A draft remembers the version it was made from.** What nobody changed in the draft follows what is live, such as a price that is the same in every language.
- **Publishing and discarding name the version that was seen.** If the draft has changed since, nothing happens.
- **An AI tool can't discard a draft,** because that throws away everybody's changes at once. It can undo its own.
- **Undoing needs the right to do what the undo comes down to.** Undoing a publish takes the right to unpublish, for example. An AI tool can only undo changes made over its own connection.
- **AI tools can publish only if the connection may and the site option `ai_may_publish` is on.** It's off until someone turns it on. The same goes for moving something live to the trash, because that also takes it off the site.
- **A value that is the same in every language takes the right to change every version it is in.** Otherwise someone could change another person's live post through a translation of their own.
- **Refusals are in the Event log** (Decision 19, step 6).
- **Who is calling comes from one interface (`Callers`).** The dashboard's sign-in is the only way in so far. Everyone else gets 401.

Step 4: the lists, the edit screen, the history and the first page are in `crates/server/src/http/handlers/dashboard`, and the editor is in `crates/server/resources/dashboard/editor`. What visitors see is in `crates/server/src/http/handlers/visitors.rs`, and what decides if they may see it is in `crates/core/src/visitors.rs`. The founder hasn't seen the details below yet.

Addresses and published pages:

- **A page is at `/its-address`, and at `/parent/child` under another page. Posts and other types are at `/type/its-address`,** such as `/post/spring-sale`. *Why the type is in front:* a post and a page can then have the same name, and a new type never takes an address that is in use. *Alternative:* posts without the type in front, which is shorter but needs a rule for who wins.
- **Languages other than the site's first start with their own path,** such as `/nb/om-oss`. The site's own words, such as `dashboard` and `api`, can't be used as the address of a page.
- **One page has one address.** Another way to write it is sent on to the right one. An address that was changed stops working, and the edit screen says so. Forwarding old addresses is a later step.
- **The address is made from the title when something is first published,** if nobody has written one. A page can't be published under a page that has no address.
- **The home page shows the newest posts.** The menu has up to 8 published pages that aren't under another page. Both can be chosen once there are settings for them. From 0.3.0 the menu can be chosen (0013).
- **The author isn't shown to visitors.** That is a choice for the site, and it has no setting yet.
- **Drafts, private, planned and trashed pages answer exactly like an address that doesn't exist.**

Writing:

- **The editor compares the page with what is saved, and sends the difference as edits.** The next save starts when the last one is answered, so there are no timers. If an answer never came, the editor asks what the page looks like before it sends anything again.
- **What isn't saved waits in the browser's storage,** for this person and this tab, and comes back when the page is opened again. It's removed once it's saved.
- **Undo in the editor takes back only your own changes,** also when someone else has written in between.
- **Writing over yourself from another window is also said,** and the older text is in the history.
- **An element that the editor doesn't know is shown as a box.** It can't be changed there, and the editor never removes it.
- **A main heading in pasted text becomes a heading of level 2,** because the title is the main heading of the page.
- **Paragraphs are moved with buttons and with the keyboard.** Dragging chosen text works as in other programs. There is no handle for dragging whole paragraphs.
- **Without scripts, the lists, the history and every button work, and the page can be read.** Only writing needs them.

Screens:

- **"New" opens your last draft of that type if nobody has written anything in it,** so there aren't many empty drafts.
- **Long lists have Newer and Older instead of page numbers, and the filters have no counts.** Both would make the database read the whole list each time.
- **Someone who may not publish sees no Publish button, and what they write stays a draft.** There is no way to ask for a review yet. Others see the draft in the list and on the first page.
- **A page can be put under one of the 100 pages that were changed last.** Searching for a parent comes when a site needs it.
- **Not yet in the dashboard:** starting a translation, and fields that hold pictures, files, rows, formatted text or links to other entries. The edit screen names the fields it can't show, and keeps what they hold. The API can do both.
- **A type of the site's own has a screen unless its settings have `hidden`.**

Step 5: the MCP server is in `crates/server/src/mcp`, and what a connection is, who may ask for one and its tokens are in `crates/server/src/connections`. The screens are `connect.rs`, `settings.rs` and `preview.rs` in `crates/server/src/http/handlers/dashboard`. The founder hasn't seen the details below yet.

Connecting:

- **The address is `/mcp` on the site's own address, `APP_URL`.** That has to be HTTPS or `localhost`. Otherwise the settings say why nothing can connect. The server refuses requests for any other host, so a proxy in front must pass on the host that the visitor asked for.
- **A name that people know, such as Claude, ChatGPT or Gemini, gets a warning when it comes from another address than its own.** The history then uses the address instead of the name. For every other tool, the page says where the answer goes and whether anybody has checked the name.
- **The AI tool's own page about itself is read only when someone who is signed in connects it.** It's read over HTTPS from public addresses only, in at most 5 seconds and 5 KB. *Why:* otherwise strangers could make the server call other computers.
- **Programs can use the API in the same way since 0.9.0** (0019, Decision 21), at `/api/v1` instead of `/mcp`. A connection is for one of the two, and a token for one opens nothing in the other. What plugins have, such as orders, is a switch of its own.
- **There is one scope, `site`.** The person chooses the rights on our page. A tool that lacks a right gets an answer that says so, and isn't asked to sign in again.
- **Reading is a switch, too.** Without it, a tool can only write.
- **A code works for 5 minutes, and only once.** One wrong try uses it up. If a code or a refresh token that was used comes again, the whole connection ends.
- **Using a connection means calling the site.** Only getting new tokens doesn't count, so a forgotten connection ends after 7 days.
- **Connecting and renewing take a fresh check. Disconnecting doesn't, nor does turning off publishing by AI,** because both only take rights away.
- **An administrator sees and can end everybody's connections, but can change only their own.**
- **Limits:** 10 registrations an hour for each address, 1,000 unused ones in all, 50 connections for each person and 300 calls in 5 minutes for each connection. Registrations that nobody connected are removed after a day, and others 90 days after they were last used.

The tools:

- **`edit_content` and the other tools take the same things as the API,** and unknown names are refused.
- **A new content type can't be undone,** because entries may use it at once. Only an administrator can let a tool make them.
- **A preview link works for whoever has it, for 15 minutes,** and ends with the connection. It shows one draft, and signs nobody in.
- **While the site doesn't let AI publish, that switch is off for every new connection.** Turning it on for the site gives nothing to connections that exist.

Where the specifications and this record differ:

- **Addresses to send people back to must match exactly (Decision 11), except for the port of a program on the same computer.** Claude Code uses a new port each time, and the standard says to allow it.
- **MCP 2026-07-28 calls registering on the spot outdated.** We keep it, because Gemini needs it and the version before has it.
- **The specification asks tools to ask for more rights when they lack one.** Here, only the person gives rights, in the settings.
- **The specification lets a server send people back to the tool after most errors by itself.** We show what is wrong with a button, so that nobody is sent on to an address they haven't seen.
- **A tool that sends the same refresh token twice loses its connection, also by accident.** The person then connects it again. *Why no second chance:* nobody can tell a tool that tries again from a thief.

Step 6: what is marked is worked out in `crates/core/src/operations/marks.rs`, and the marks are drawn by `marks.js` in `crates/server/resources/dashboard/editor`. The live view is in `crates/server/src/live`, and `live.js` and `refresh.js` in `crates/server/resources/dashboard`. The Event log is in `crates/server/src/event_log`, and what was refused in `crates/server/src/refusals`. The founder hasn't seen the details below yet.

Marks:

- **A mark is on a place:** the title, the address, the parent page, a field, a paragraph, or the entry itself. It shows what changed there since a person last kept something, and which tool did it.
- **Marks are worked out from the history.** Only what someone kept is stored, in `kept_changes`. So a mark is there for everyone who may edit the page, until one of them answers.
- **Keeping counts for everyone,** and is in the Event log. It can't be undone, but the change can still be taken back in the history.
- **When a person writes in a paragraph that a tool changed,** the mark stays, and Undo then says that both changed it (Decision 18).
- **Publishing doesn't answer the marks.** They're still there afterwards.
- **The marks lie over the text and are never part of it,** so they can't be copied, saved or published.

The live view:

- **It's one connection from the server to the browser (server-sent events), at `/dashboard/live`.** *Why not WebSockets:* the pages only need to hear, and this works through ordinary proxies. 0001/D49 keeps WebSockets for a plugin.
- **It says that an entry changed, by whom and what was done, never what it says now.** The page then asks for the entry with the rights the person has at that moment. Rights are checked for each message, and the connection ends when someone is signed out or gets other rights.
- **Each copy of the server looks in the change log once a second while someone listens,** and at once for changes it made itself. *Why:* that works the same with all four databases and any number of copies, without another service.
- **One window of a browser listens for all of them,** and only windows that can be seen take part. A person can have 20 connections on each copy of the server.
- **What someone has written is never left without a next try.** When an answer is lost, the page sends the same save again at once, and the site never does it twice (0005, "Saving is certain"). When that is lost too, the live connection is made anew, and every window saves again when it stands. If that doesn't help either, each new connection waits longer, up to a minute.
- **What someone is writing is never replaced.** Changes to other paragraphs come in around the cursor. In the same paragraph, the last one wins and the other is told (Decision 9). Since 0.4.0 the words of both are kept, unless they changed the same ones.
- **A page that brings itself up to date doesn't count as using the session,** so an open window doesn't keep anybody signed in. Those requests say so in a header, `x-by-itself`.
- **An answer that gets lost never signs anybody out.** A page asks and saves on its own, and a browser drops those answers when the person goes to another page. So only the answer to a person's own step, such as a sign-in, brings a new session token. A new role doesn't, and still counts at once (0003, Decision 18). The founder approved this on 2026-12-25.
- **You don't see who else has a page open.** That part of Decision 9 isn't built. You do see what others change.

The Event log:

- **Only those who may change the site's settings can read it.** That is the administrator. It shows what everybody does, including how they sign in.
- **It reads each fact where it's written:** content in `changes`, and sign-in, users, settings and connections in `audit_log`. Only refusals have a new table. *Why not one `event_log` table, as 0001/D79 says:* every fact would be stored twice, and the two could come to disagree.
- **Refusals are limited.** The same one again within a day is counted in the same line, and one person and their tools can add 50 lines in a day. Strangers who aren't signed in add none. Those above the limit aren't written down anywhere.
- **It goes back 12 months,** as 0001/D79 and 0003 say. The history of an entry goes further back.
- **It has no IP addresses, no email addresses and nothing that someone wrote except titles.** Someone who was taken off the site is "Someone who has left" unless their name stays with what they wrote.
- **Searching looks in titles and addresses,** among the 100 entries of each type that match and were changed last, and the same in the trash. What is deleted for good is in the log, but not in the search.
- **It has no line for a role's old and new name,** because the audit log only says whose role was changed.
- **New lines about content show by themselves.** Other lines show when the page is opened again.
- **It has one line for each sitting, the same ones that the history has versions for** (2026-12-27). The founder asked for this, because there was a line for nearly every key that somebody pressed. We decided the details:
  - A line says when it was last changed, and is in that place in the log. So when somebody writes on, the line goes to the front, and an open log changes that line instead of getting another one.
  - What AI tools and programs do has a line for each request, as before, because the history has a version for each.
  - **It's decided when a save is written down, not when the log is read.** `changes` has two more columns: `superseded` says that a later save took this one's place, and `sitting` which action the sitting began with. *Why:* a page of the log is read with one look in an index, however long somebody writes, and has no gaps. The log and the history can't come to disagree, because the same step that takes a version out of the history marks its change.
  - What was logged before 0.3.0 gets its marks when the site is updated: a saved draft whose version isn't in the history any more is one that a later save took the place of. If two copies of the server run while a site is updated, what is saved through the old one after that has a line for each save.
  - The live view, undo and backups still read every row in `changes`. No row is taken away.

The first page:

- **A visit ends after 30 minutes without opening a page,** the same pause as in Decision 18. "Since you were last here" is since the end of the visit before this one. Two times in `people` hold that.
- **It lists up to 6 entries that AI tools changed,** only those whose history the person may see.

Where the records differ from each other:

- **0001/D79 has the Event log under Tools, and Decision 5 in the main menu.** We followed Decision 5, which is newer.
- **0001/D79 makes the Event log a tool for AI, too.** The list in Decision 15 doesn't have it, and we followed that. AI tools can't read the log.
- **0001/D79 also names plugins, themes, exports and errors.** There are none of the first three yet. Errors of the server are in its own log.
- **0001/D76 says that caches are cleared without timers or asking again and again.** The look once a second is for the live view, and only while someone listens.

After a security review on 2026-12-23. The founder hasn't seen the details below yet.

Marks:

- **What an AI tool takes away and puts back is compared with what people had:** its type, settings, words, links and place, and everything in it. Each difference has a mark until it's gone. *Why:* a tool names the id of what it puts in, so it could remove a paragraph and put another one in its place without a mark. Old ids are still allowed, because the editor uses them too.
- **What a person took away is new when a tool puts it there again.** What comes back inside it shares the mark.
- **Whoever chooses another level for a heading has chosen a heading,** also when a tool made it one.
- **A link that someone puts on a word that a tool wrote goes with the word** when that is undone.
- **When a link goes somewhere else, the mark and the history show where it went and where it goes now, as text.** An address with letters from other alphabets is also shown the way computers read it, starting with `xn--`. Characters that nobody sees, or that turn the text around, are written as codes.

Names of tools:

- **A name is compared by how it looks (Decision 11).** Capital I, small l and 1 are one letter, and so are letters that look the same in other alphabets, from Unicode's own list (UTS #39, through the crate `unicode-security`). Names that only share some letters with a known one get no warning.

Limits for people who are signed in, and for their AI tools:

- **What a person does and what their tools do is counted apart,** so a tool that has used up its share never keeps its person from writing. All tools of one person share.

| | A person, in all windows | All tools of one person |
|---|---|---|
| Calls | 10,000 in 5 minutes | 1,000 in 5 minutes, and still 300 for each connection |
| What is written into the history | 2 GiB in an hour | 200 MiB in 24 hours |
| Calls at the same time | 8, and 64 waiting | 8, and 32 waiting; 4 and 16 for each connection |
| How far behind an edit can be | 2,000 changes | 200 changes |
| Pictures uploaded (0009) | 10 GB in 24 hours, and 10 at the same time | 1 GB in 24 hours, and 4 at the same time |

- *Why these:* someone who types without a pause in four windows makes about 6,000 calls in 5 minutes, and two people who type in the same page of 100 KB for an hour write about 1 to 2 GiB, because each save then keeps a copy of the page. 200 MiB is 4,000 changes to a page of 50 KB.
- **A save that takes the place of the last one counts for a tenth,** because it makes nothing larger.
- **Calls and bytes are counted in the database,** in the table `amounts`, so they hold for all copies of the server together. Calls at the same time are counted by each copy, because they protect its own memory and connections.
- **Nobody loses text.** The editor says that too much was saved in a short time, keeps the words in the browser, and goes on by itself when the site takes more. When its version is too far behind, it reads the page again and puts the words on top of it. It then can't say what they write over, but the history has it.

After a trial with Claude Code on 2026-12-25. These are technical changes, and the founder hasn't decided on them or seen them yet.

- **An AI tool can take back a draft that it made itself, also without the permission for the trash** (changes Decision 11). Undoing that something was made moves it to the trash, so with what is on from the start, a tool couldn't undo its own new post. Then everything else from that sitting stayed too. Uploads have the same exception (0009). It holds only while all of this is true, and it's checked again when it's written:
    - This connection made the entry. Another connection doesn't count, nor what the same person did in the dashboard.
    - It has never been published, in the trash or restored.
    - Nobody else has changed it, also if it says the same again. Nobody has kept it.
    - Nothing that someone else worked on is under it or points at it.
    - The tool may read and write, and the person behind it may move the entry to the trash.

    The tool can't bring it back. That still takes the permission for the trash.
- **`find_content` also looks in the text of the pages,** and in the descriptions and captions of their pictures. It finds one word or phrase, in any case, and gives the ids of up to 5 places with the text around them. Whoever may see the draft searches the draft, and everyone else what is live.
    - *It doesn't look in fields.* A field that is the same in every language can change under a draft, and the lists would miss that.
    - *The dashboard and the API still search titles and addresses only.* They would have to show why something was found.
    - *How:* the database leaves out what surely doesn't have it, and the core has the last word. So all four databases give the same answer without a search engine. One call looks at 5,000 entries at most, and the next one goes on.
- **`get_content` can show what is live** beside a draft, and `list_changes` what one change did.
- **`get_site` says which switch keeps a tool from publishing,** names the settings in the person's language, and says what can't be changed yet.
- **A tool is told that visitors don't see the fields of a new content type,** and that no page lists its entries yet.

Where the records differ from each other:

- **0002 keeps each version whole.** Two people who write in the same entry take turns, so none of their saves takes the place of another. The limits above bound that, but storing only what differs would be a decision of its own.

One rule since 0.3.1, for what goes over what. **All of an element is somebody else's when it wasn't there at the version that the caller read, or when that isn't known.** Of a sitting only the last save is kept. So a tool could read a paragraph that somebody had just begun, and send another text for it when they had written on. The site compared with the version before that sitting, saw a new paragraph instead of a changed text, and let the tool through (Decision 16 says it must not be). A person, a program and a window that was behind weren't told either.

- *Whoever reads again, can go on.* That is sometimes asked for though nothing has changed in the paragraph. While somebody writes, a tool can hear it several times.
- *A tool that has been alone with what it made is let through.* It knows what it wrote.
- *The editor leaves out what the person had seen.* It knows what each version that it goes on from said, also when the site doesn't any more. Without that, a second window made it say that they wrote over their own words, also in texts from before.
- *Menus* keep every version, and undo only takes back changes that are kept. Neither had this mistake.
- *What isn't seen:* a text that went back, in the same sitting, to exactly what it said before it. Nobody's words are lost then, because that text is in the history.

One rule since 0.4.0, for who may give a role (Decision 25). **What somebody may do and what a role grants are compared as they were at one moment.** They were read one after the other. A content type that was made in between gave the roles more, so the role seemed to grant more than whoever had sent an invitation. Then an invitation said for a moment that it was over, and whoever accepted it came back to the page without a word. Now what their own roles grant counts as it's read together with the role. If a page can't go on with an invitation, it says why where the person is, and what is typed stays.

Two rules since 0.2.2, for marks and for undo. "What was the text" and "who wrote which word" are two questions, and the answer to the second is never used for the first:

1. **Undo only stores a text that is in the history.** It goes back change by change, and each text becomes what it was before a change by the tool. Has somebody changed it since, undo refuses (Decision 18), and nothing is stored. Is the text again exactly what the tool made of it, whoever wrote that, it goes back like any other. It's never put together from the marks. *Why:* it was, and the text could be damaged: words came back at the wrong place or twice. That took a paragraph of more than about 500 words, or a shorter one that had been changed several times, back and forth.
2. **A mark never says that a tool wrote what a person wrote.** When it isn't known who wrote what, the mark only says that the text was changed, and points out no words. The dashboard then shows all of the text as it was, as removed, above the text as it is now, so that nothing changes unseen. That is so:
    - when a change can't be followed word by word, because there are more than about 500 words between the first and the last that differ, or because a request has used up what it may spend on comparing;
    - for a word that a tool took out and put in again, also at another place. It's shown as taken out, and not as new.

    A link that only a tool can have made is still named, because it can lead somewhere bad. What a person took away and a tool puts there again is the tool's, as before.

`crates/storage-conformance/tests/marks_and_undo.rs` and the tests of `crates/core/src/page/trace.rs` try both rules on many random histories, with every size of what may be spent.

The work for marks, comparing, keeping and taking back grows with the page and with the history, and `crates/storage-conformance/tests/much_work.rs` measures it in steps. A page has at most 2,000 elements and 2 MB, and a text at most 50,000 characters and 2,000 marks. What grows with the words of a text times those of another, or with the pieces of a text times the places where it's cut, comes out of what a request may spend. Nothing may grow with the elements times the elements times the elements, or with the links of a text times its links: those are looked up.

**Since 0.3.0 it grows evenly with the history** (2026-12-27; the founder asked, and we decided the details). Before, it grew with the square of how often a page was replaced, because each change was compared with everything that the tools had done and taken away until then. Now the page as people had it is kept as one page that each change is made to (`page/gathered.rs`), and a change only looks at the elements it has to do with. What the marks say and what is stored are the same, byte for byte, in 1,500 made-up histories.

Undo gives other requests a turn after each change that it takes back, and marks after every 500, so nobody waits for all of it. Known, for later: taking back everything on a page that people and tools have replaced in turns still grows faster than the history, because all that was taken away meanwhile comes back on the page while it works. When a person and a tool have replaced 1,900 paragraphs 26 times in turns, it takes 7 seconds, and 19 seconds for 52 times.

Since 0.3.0, both rules hold for all that marks show:

- **What a mark says was there before (`was`) is a text from the history too.** For a text it's the one before the tool's first change. An element that was taken away is shown as it was before the tools came, or, if others have written in it since, as it was when it was taken away.
- **Whoever sends a text to an address first has made the link**, whoever wrote the words it's on. Other words in the link, or moving it, don't change that. So a link that a person puts on a tool's words is the person's, and a tool's link is named also when a person has written in it. If a person has a link to an address, and a tool sends more words to the same one, that isn't named.

## Sources

Read on 2026-12-22:

- MCP 2026-07-28: [changes](https://modelcontextprotocol.io/specification/2026-07-28/changelog) and [client registration](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization/client-registration)
- MCP: [authorization](https://modelcontextprotocol.io/specification/2026-07-28/basic/authorization), [transport](https://modelcontextprotocol.io/specification/2026-07-28/basic/transports/streamable-http) and [the version before](https://modelcontextprotocol.io/specification/2025-11-25)
- OAuth: [2.1](https://datatracker.ietf.org/doc/draft-ietf-oauth-v2-1/), [client ID metadata documents](https://datatracker.ietf.org/doc/draft-ietf-oauth-client-id-metadata-document/), and RFC [7591](https://www.rfc-editor.org/rfc/rfc7591), [8252](https://www.rfc-editor.org/rfc/rfc8252), [8414](https://www.rfc-editor.org/rfc/rfc8414), [8707](https://www.rfc-editor.org/rfc/rfc8707), [9207](https://www.rfc-editor.org/rfc/rfc9207) and [9728](https://www.rfc-editor.org/rfc/rfc9728)
- Claude: [authentication](https://claude.com/docs/connectors/building/authentication) and [custom connectors](https://claude.com/docs/connectors/custom/remote-mcp)
- ChatGPT: [custom MCP servers](https://developers.openai.com/api/docs/guides/developer-mode) and [who can use them](https://help.openai.com/en/articles/12584461-developer-mode-and-mcp-apps-in-chatgpt)
- Gemini: [custom apps](https://support.google.com/gemini/answer/17209137)
