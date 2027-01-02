# 0005: The website builder and themes

- **Status:** Approved by the founder on 2026-12-22, with the four answers at the end. Build steps 1 to 5 are built, for version 0.4.0, step 6 for 0.5.0, and the motion of step 7 for 0.8.0. See [As built](#as-built). The founder has left the details to us. **They were gone through and approved on 28 December 2026,** and he hasn't read them himself.
- **Date:** 2026-12-22
- **Scope:** Piece 8: how a page is stored, what an element is, layout and styles, templates, the editor, motion, AI, safety and themes.

**How to read it:** **Decided** points come from the founder in earlier records. Everything else was a recommendation that the founder has approved, with a reason, and an alternative where there is a real one. **Verified** claims were checked on 2026-12-22. **Unverified** ones still need a test. Limits and speeds are goals unless it says "measured".

**In short:** you drag elements onto the real page and change them in a panel. The page is stored as a tidy tree, not as HTML. People and AI tools change it with the same actions, always in a draft, and every action can be undone. Visitors get plain, fast HTML.

---

## Decided by the founder

1. **The builder is in the core, free, and covers the whole site** (0001/D70): drag and drop on the real page, a panel with content, style and advanced settings, separate values for desktop, tablet and phone, and global styles. AI works in the same editor.
2. **Themes are designs made in the builder,** with no server code. Activating one copies its design into the site (0001/D71).
3. **Web components on web platform features only,** rendered on the server by Rust. The same renderer makes the preview (0001/D46, D47).
4. **Also fixed:** motion (0001/D60), our own icons (D61), element packs (D50), easy rollback (D82), and tests for everything (D83).

---

## How a page is stored (Approved)

5. **A page is a tree of elements, stored as JSON** in the field `content` (0002, Decision 7).

   ```json
   {"format": 1, "root": [
     {"id": "k3v9x2m7qa", "type": "core/section", "version": 1,
      "props": {}, "style": {"base": {"paddingBlock": "space.8"}},
      "slots": {"default": [
        {"id": "p8d4w6n2ct", "type": "core/heading", "version": 1,
         "props": {"level": 2, "text": "Our bread"}}]}}]}
   ```

   - The core checks the whole tree on every save. Invalid content is refused, never repaired silently.
   - Images, links and shared sections are also listed in `relations`, to show where they are used.

   *Why:* a tree can be checked, translated and restyled. *Alternative:* saving HTML. Settings must then be guessed back from the markup, and one bad edit can break the page.
6. **Every element has an ID that never changes.** It's unique within the page.
   - Moving or editing keeps the ID. Duplicating or pasting makes new ones.
   - **Making a new language version keeps the IDs.** That is how 0004 matches a translated element with its original. Paragraphs in rich text have IDs too.

   *Alternative:* the position in the tree. It changes when something is moved.
7. **Two kinds of version numbers:** one for the page format, one per element type.
   - Changes between versions are small, declared steps, such as "rename this setting". Element packs can't bring code for it.
   - Each step has a way back. A new page format is first only *read*, and *written* one minor version later at the earliest. Old and new versions can then run side by side (0001/D82).

   *Alternative:* converting pages only when they are opened. Then old formats have to be supported forever.
8. **Limits:** 2,000 elements, 20 levels and 2 MB per page, with a warning at half. *Why:* a runaway AI or import must not fill the database.
   - **Measured on made-up pages:** 300 elements took 59 KB (11 KB compressed), and 2,000 took 380 KB (65 KB compressed). Real pages will vary.
   - Older saved versions should be compressed.
9. **Everyone edits a draft, also of a published page.** Today `posts` has only one copy of the content, so a change would be live at once. A new `drafts` table holds one shared working copy per entry, and the version it started from.
   - **Publish** moves it to the live page in one step. **Discard** removes it.
   - **History:** a person's autosaves become one version per editing session. An AI tool's changes get one version per request, as 0001/D31 requires. Published versions are never pushed out by autosaves.

   *Alternative:* a copy as a second post. It would show up in lists, addresses and links.
10. **Changes are sent as actions, not as whole pages:** insert, move, remove, duplicate, wrap, change a setting, change a style. The server applies them in order to the newest draft.
    - Changes to different settings both survive. For the same setting the last one wins, and the other person sees it.
    - An action that is no longer possible is refused with a reason.
    - **Later co-editing** builds on the same IDs and actions. In version 1, one person at a time edits a given text; others see who.
    - **Offline** stays as decided: the whole field is last-writer-wins, and the losing version is kept (0002, Decision 15).

    *Alternative:* a CRDT now (automatic merging of simultaneous edits). 0002 has already placed that after version 1.

    A page can also be sent as text. It's compared with the page and becomes these same actions (Decision 10b).

### 10b. Three ways, one page: dragging, code and MCP

**Decided by the founder on 2026-12-26:** a page can be built by dragging, by writing code and by an AI tool through MCP. The three are equal, and work on the same page. **The details below were approved on 28 December 2026 (see Status).**

- **A page has one text form:** short, readable markup with the elements' own names, settings, styles and tokens.

  ```html
  <section style="background: color.surface; paddingBlock: space.16" style.phone="paddingBlock: space.10">
    <heading level="1">Bread that takes its time</heading>
    <paragraph>We bake <b>on the corner</b> by the <a href="/harbour">harbour</a>.</paragraph>
    <button link="/order" icon="basket">Order for tomorrow</button>
  </section>
  ```

  *Why tags:* people and AI tools know them already, and text reads as text. *Alternatives:* JSON, where a paragraph with a link in it is hard to read and write, and plain HTML, where nobody can tell which element or setting something came from.
- **It's another way to write the tree, not a second source.** Only the tree is stored. Tree to text and back gives exactly the same page, IDs included, also for elements that the site doesn't know.
- **What is saved as text becomes the same actions as dragging,** by comparing it with the version it was made from. So checks, limits, permissions, draft, undo and merging with others are the same. A text counts as one change, however much is in it.
- **Elements that are still there keep their IDs,** also when the text leaves the IDs out. They are recognised by what they say and where they are. *Why:* the history, translations and other people's changes follow the ID.
- **A mistake names its line and what is allowed there,** and then nothing has changed. The text can do nothing that dragging can't: no scripts, no free CSS and no address that would be refused elsewhere.
- **In the editor:** a code view beside the page, for the whole page or the chosen element. Each follows the other. A text that isn't finished changes nothing on the page until it can be read.
- **Through MCP:** a page can be read and written as text, next to single actions.
- **In files:** themes, export and import use the same text, so a page can be kept in git and compared line by line.

## Languages (Approved)

11. **Each language has its own tree, and layout follows the original.** When the original's layout changes, the core matches elements by ID and puts the new layout in the translations' drafts, with their texts kept. New texts are marked as untranslated.
    - If a translation has been given a layout of its own, the change is only offered.

    *Alternative:* repeating every layout change by hand in each language.
12. **Templates always have a version to show.** If a header isn't translated, the site's main language is used. Otherwise 0004's default, to leave it out, would remove the header.

## Elements (Approved)

13. **An element is a folder of data and markup:**

    | Part | What it says |
    |---|---|
    | `element.json` | name, icon, version, settings, slots, which styles may be changed, mobile behavior, outside addresses it uses |
    | `template.html` | the HTML, with simple `if` and value placeholders |
    | `style.css` | its look, using the site's design tokens |
    | `behavior.js` | optional, only for interactive elements |
    | `languages/` | texts, in Fluent (0004) |

    - **Settings** use the field types we already have (0001/D22). The panel, the checks, the API and the AI's instructions all come from this one definition. It also says which texts can be translated.
    - **Slots** are places for other elements, with rules for what fits.
    - Values are always escaped in templates. A template can't run code.
    - Our own elements use the same format.

    *Alternative:* elements as Rust or JavaScript render functions. More powerful, but unsafe from strangers and hard to check.
14. **Plain HTML first, shadow DOM where it helps.**
    - Headings, text, images, sections and form fields are ordinary HTML.
    - Elements with inner structure of their own, such as tabs, are web components with declarative shadow DOM. Their text stays outside it, as 0001/D47 says.

    *Why:* labels and descriptions can't reliably point across a shadow boundary. The fix, "reference target", works only in Chrome and Edge (verified). A shadow root also repeats its styles for each copy: 100 test cards grew from 34 to 66 KB, though only from 3.8 to 4.5 KB compressed.
    *Alternative:* a shadow root for everything. More uniform, but worse for accessibility and shared styles.
15. **One renderer, two places.** `componentor-core` renders on the server, and as WebAssembly in the editor. A test compares the two outputs byte for byte.
    - **An exception:** if a plugin that runs only on the server changes an element's output (0001/D58), the editor asks the server for that element. The same goes for what a plugin gives its own elements (0018/D38).
16. **A missing element never destroys anything.** If a pack is removed or a version is too new:
    - its data stays on the page, untouched
    - visitors still see the elements inside it, and nothing else in its place
    - the editor shows a box with its name and a button to install it
    - removing a pack first shows which pages use it.
    - a plugin that is only turned off leaves what its elements showed last (0018/D35).

    *Alternative:* deleting unknown elements on save. It loses work.
17. **The first elements:**

    | Group | Elements |
    |---|---|
    | Layout | section, container, grid, divider, spacer |
    | Basics | heading, text, button, image, icon, list, quote, table |
    | Media | gallery, video, audio, map and other embeds (load after a click) |
    | Interactive | tabs, accordion, slider, countdown |
    | Site | logo, menu, search, language switcher, breadcrumbs, share links |
    | Content | title, content, excerpt, featured image, date, author, terms, any field, content list, page numbers |
    | Advanced | HTML, shared section |

    A form element depends on question 2.

## Layout and styles (Approved)

18. **Two layout tools: container and grid.** A container puts things in a row or column (flexbox). A grid has rows and columns (CSS grid). A section is a full-width container. Any of them can be nested.
    *Why:* people know this from today's page builders. *Alternative:* free placement by pixel. It falls apart on phones.
19. **Three widths: desktop, tablet, phone.** Desktop is the starting point. Tablet takes over its values, and phone takes over tablet's, until changed. The panel shows where each value comes from.
    - The limits are 1,024 and 768 pixels, and can be changed for the whole site.
    - **By default,** text sizes adjust and columns stack on phones.
    - **Container queries** let an element adapt to the room it has, for example a card in a narrow column. Element makers use them.

    *Alternative:* starting with the phone, which many developers prefer. Most people design on a computer.
20. **Styles come in three levels:**
    1. **Design tokens** for the site: colors, fonts, text sizes, spacing, corners, shadows and motion.
    2. **Named styles,** such as "Primary button". Change it once, and it changes everywhere.
    3. **The element's own changes.**

    - The panel suggests tokens first. A free value is allowed, and marked.
    - **Every theme fills in the same set of token names,** so pages survive a change of theme. A site can add its own.
    - Each color has a light and a dark value.
    - Tokens can be exported in the Design Tokens format (version 2025.10, a stable community report, not a W3C standard; verified).
    - Componentor's own interface has a separate set (0001/D17).
21. **How the CSS is made:** the core turns the settings into CSS. A page carries no CSS for elements it doesn't use.
    - **Layers** (`@layer`) in a fixed order: base, elements, named styles, page, custom.
    - **Identical rules are written once.** There are no `style="…"` attributes, so a strict security policy is possible.
    - **One shared file for the site,** named by its content and cached forever. The page's own rules go in the page if they are under 10 KB, otherwise in a file.
    - **Cached until something it depends on changes,** using the change log (0001/D76).
    - Breakpoints are written as numbers, because CSS variables don't work there (verified).

    *Alternative:* making styles in the browser. Slower, and it flickers.

## Templates and dynamic content (Approved)

22. **Templates are entries of a hidden post type,** `template`. They get history, drafts, languages and permissions for free. They are found under Themes.
    - **Parts:** header, footer, single entry, archive, search results, 404, and shared section.
    - **A shared section** is edited in one place and used on many pages. Selected texts and images can differ per use.
23. **Where a template is used** is a list of include and exclude rules: the whole site, a post type, a category, one page, a language.
    - **The most specific rule wins,** and exclude beats include at the same level. If two are still equal, the editor asks which comes first.
    - The editor explains why a page got its template.
    - The core has a plain template of every kind as a last resort.

    *Alternative:* a priority number. Hard to understand later.
24. **Content lists** show entries through a small design made in the same builder. You choose type, filters, order, number and what to show when it's empty. Visitors never see entries they may not read.
25. **Dynamic values:** any setting can take its value from a field, the entry, the author or the site, with text before and after, and a fallback. Only matching types are offered: an image setting gets image fields.
    - No formulas in version 1. *Why:* they grow into a programming language.

## The editor (Approved)

26. **The page is shown in an isolated frame.** The panel, buttons and drag ghost are outside it. Scripts from packs and custom HTML inside it can't reach the admin or its sign-in.
    - *How:* an `iframe` with `sandbox`, without `allow-same-origin` (behavior verified). The two sides talk through a small, checked set of messages.
    - **Unverified:** smooth dragging from the panel into such a frame, in all three browsers and on touch screens. This is the first thing to test.

    *Alternative:* the page directly in the admin. Easier, but a bad element could then act as the administrator.
27. **Drag and drop:** a ghost of the element itself follows the pointer. A line shows where it lands, and the container that receives it lights up. Escape cancels.
    - **Everything also works without dragging:** "Add here", "Move up", "Move into…". WCAG 2.2, 2.5.7 (AA) requires it, and keyboard shortcuts alone aren't enough (verified).
28. **Structure panel:** the page as a tree. Select, rename, move or hide elements there.
29. **Keyboard:** everything can be done with it. The usual shortcuts work, and a command search finds any element, page or action.
30. **Undo** covers your own actions in the session, never someone else's. An AI tool's request is one step. *Alternative:* one shared undo. It would remove other people's work.
31. **Autosave after every finished action.** The next save starts when the previous one is answered. Without a connection, changes wait in the browser. *Alternative:* saving on a timer, which can lose the last changes.
32. **Copy and paste** elements, or only their style, between pages and between Componentor sites. Pasted content is checked like everything else, and text from other programs is cleaned.
33. **On a phone** you can do everything. Settings open from below, and elements are moved with buttons or a long press.
    - **In the iOS and Android apps** the builder is shown in a web view, because elements are HTML. *Alternative:* building the editor three times.
34. **Accessibility.**
    - **The editor** follows WCAG 2.2 AA: names on all controls, visible focus, spoken results of moves, and large enough targets.
    - **The result:** elements use the correct HTML. The editor points out missing image texts, skipped heading levels, low contrast, empty links and unclear button texts, and shows how to fix them. It warns, but never blocks.
    - No tool can promise that every page is accessible.
35. **Right-to-left:** all settings say "start" and "end". The canvas shows the mirrored page, and a button switches direction for testing.

## Motion (Approved)

36. **What a site owner can add:**

    | Kind | Example | Made with |
    |---|---|---|
    | When seen | fade, slide or scale in, one after another | CSS and a tiny shared script |
    | While scrolling | slow background, progress line | CSS scroll-driven animations |
    | Hover, focus and press | lift, color | CSS transitions |
    | Between pages | cross-fade, an image that grows into the next page | View Transitions |

    - **Named presets first,** with strength, speed and delay from the motion tokens. A play button shows the result in the canvas.
    - **Reduced motion is always respected.** Movement is removed or becomes a short fade. This can't be turned off.
    - **Content is never hidden if motion fails,** and the first screen isn't delayed by it.
    - Presets change only position, size and transparency, which stay smooth.
    - Anything that moves by itself for more than five seconds gets a pause button (WCAG 2.2.2, level A; verified).

    *Alternative:* a full timeline editor. Powerful, but rarely needed. It can come later.

## AI (Approved)

37. **AI tools use the same actions as people,** through MCP (0001/D30).

    | Tool | What it does |
    |---|---|
    | `list_elements`, `get_element` | what exists, its settings and an example |
    | `get_design` | tokens, named styles, templates, and the site's own design rules |
    | `get_page` | the outline first, details on request, also as text (Decision 10b) |
    | `edit_page` | a list of actions, or the page as text; all or nothing; can be tried without saving |
    | `check_page` | errors and advice |
    | `preview_page` | a private link, and a picture where possible |
    | `publish_page` | separate permission |

    *Alternative:* letting the AI send any HTML. The result can't be edited properly in the panel. The text form of Decision 10b looks like HTML, but has only the site's own elements.
38. **Keeping AI from making broken or ugly pages:**
    - **Broken is refused.** Every action is checked. The error says what is allowed, so the AI can correct itself, as MCP recommends (verified, version 2026-07-28).
    - **Good building blocks:** ready-made sections, tokens and named styles. AI tools get only tokens, not free values, unless the site owner allows more. *Since 0.10.0* lengths can be exact for them too, and colors still can't: see [step 7](#step-7-what-a-company-site-looks-like).
    - **A design check** looks for overflow, low contrast, too many text sizes, uneven spacing, missing image texts and tiny buttons, at all three widths. Problems go back to the AI first.
    - Rules catch what is broken, not what is dull. Taste still needs a person.
    - Text on a page is never an instruction (0004, Decision 14).
39. **Preview before publishing:** AI changes stay in the draft, with changed elements marked. A person can keep some and undo others. AI can publish only if the site owner allows it (question 1).
    - The preview link lasts 15 minutes (0001/D56).
    - **Pictures** come from the open editor or a browser on the server. Without either, the AI gets only the check results. **Unverified:** that the editor can make good pictures in all browsers.
39a. **WebMCP: the same tools in the open page.** Asked for by the founder on 27 December 2026: "add this to componentor also, so we can use it directly in the web app too". WebMCP lets a page offer tools to an AI in the browser. **The details below were approved on 28 December 2026 (see Status).**
    - **One set of tools.** Names, descriptions, schemas and hints are written once, in the server, for its MCP and for the page. A description has at most 500 characters, one of a setting 150, a name 30, and an answer about 1,500, or it comes in parts. Those are Chrome's own recommendations.
    - **One file knows the browser's API.** It looks for what is there. Without it nothing is loaded and nothing is shown. The API will change: Chrome has `document.modelContext`, and the draft of 24 December 2026 has `window.toolManager` with other names for the same things. Both are there in the Chromium that we test with.
    - **It runs as the person who is signed in,** with their session, their rights and the ordinary API with its checks. No token is made. A page offers only the tools that this person may use on this screen, and takes them back when they leave or sign out.
    - **In the builder and the writing editor, tools change the open page** through the same book, saving and undo as dragging. So what isn't saved yet stays, the change is seen at once, and undo takes it back in one step. Elsewhere they use the API.
    - **Such a change is marked as made with an AI tool, by that person,** in the editor and in the event log. A page can't prove who called a tool, so this is a label and not a safeguard.
    - **Publishing, the trash and anything else outside a draft** follow the site's setting for AI, say in their hint that they have consequences, and our own page asks the person first. We never rely on the browser or the AI to ask.
    - **Never through it:** passwords, passkeys, recovery codes, fresh checks, AI connections, people and roles, updates, backups and secrets.
    - **What people wrote is given back with the hint that it isn't to be trusted** as instructions.
    - **Never for another website.** The permission that browsers call `tools` is kept to the dashboard itself. The frame with the page and the public pages get no tools. Tools on the public site are a separate question for later.
    - **Until browsers have it for everybody,** Chrome asks for a token that belongs to one address, so we can't ship one. An owner can put their own in the settings of the server, and it's sent on the dashboard's pages only.

## Custom code and safety (Approved)

40. **Who may do what:**

    | What | Who, by default | How it's kept safe |
    |---|---|---|
    | Use elements | anyone who may edit the page | checked settings |
    | Change templates and global styles | administrators | separate permission |
    | Custom CSS | administrators | read by a parser, limited to its element or the site; no `@import`, no outside addresses |
    | Custom HTML | administrators and editors | cleaned: scripts and event handlers are removed |
    | Embed code | administrators | runs in a sandboxed frame, separate from the page |
    | Scripts on the whole page | see question 3 | listed in one place, recorded in the Event log |

    - Cleaning happens in the core, whoever sends it. The Rust library `ammonia` can do it (verified: 4.2.6, MIT or Apache-2.0).
    - A content security policy is made from what each page uses.
    - AI tools can't add embed code or scripts.
41. **Performance budget, checked on every change to the code:**

    | Goal | Limit |
    |---|---|
    | Google's Core Web Vitals, for three of four visits | LCP 2.5 s, INP 200 ms, CLS 0.1 (verified) |
    | HTML and CSS of a normal page, compressed | 40 KB |
    | JavaScript: static page / page with interactive elements, compressed | 0 / 15 KB |
    | A change visible in the editor, on a page with 300 elements | 50 ms |
    | Editor ready on an ordinary laptop | 3 s |

    The editor shows what makes a page heavy. Motion that needs a script counts as interactive.

## Themes (Approved)

42. **A theme is a folder** (0001/D68): `theme.json`, tokens, named styles, templates, example pages, images, fonts and `languages/`. It lists the element packs it needs. Templates and pages are in the text form of Decision 10b, so that a theme can be written by hand and kept in git.
    - **No scripts, no embed code and no outside addresses,** so "a theme can't harm a site" stays true.
    - **Activating** shows a preview with the site's own content, then copies the design in. The previous design is kept, and one press brings it back. Pages keep their content.
    - **Updates** show what's new, and parts can be picked. Nothing is overwritten.
    - **"Save as theme"** warns about private content, and images and fonts that may not be shared.
    - **An AI tool can package a theme too,** with the same warnings. A person publishes it (0001/D84).
    - **Fonts** are served from the site itself, never from another company.

## What browsers can do today

43. **The rule (Approved):** a page must work with features that have been in all major browsers for 2.5 years. Newer ones may only make it nicer. **Verified** in web-features 3.51.0 and MDN's data of 2026-12-17:

    | Feature | In Chrome, Edge, Firefox and Safari since | Use |
    |---|---|---|
    | `@layer` | 2022-03 | everywhere |
    | Container queries, sizes | 2023-02 | everywhere |
    | Declarative shadow DOM | 2024-02 | everywhere |
    | Popover | 2025-01 | menus and hints, with a simple fallback |
    | View transitions, same page | 2025-10 | extra; also in the editor |
    | Scroll-driven animations | 2026-10 | extra |
    | View transitions between pages | 2026-12-08 | extra |
    | Anchor positioning | 2026-12-08 | extra |
    | Loading the next page early (Speculation Rules) | not in Firefox | extra |

    The last four can't be relied on yet: many visitors have older versions or another browser.

## Not in the first version

44. **Later:** live co-editing in the same text, popups, mega menus, a timeline for motion, more breakpoints than two, formulas, showing elements by visitor or time, A/B tests, making new elements without code, and import from design programs. Writing a page as code is in the first version (Decision 10b).

---

## Testing

45. **What must be proven:**
    - **Property tests:** any series of actions followed by undo gives the same page. Any tree survives saving and loading. Format steps work both ways. Any tree survives being written as text, and any text gives a page or a mistake with a line. An edit as text ends as the same edit by dragging. Two people's actions end the same on every copy.
    - **On all four databases:** drafts, publishing, template rules, and pages at the size limit.
    - **In three browsers:** dragging, touch, keyboard, right-to-left, reduced motion, and no JavaScript.
    - **Accessibility:** automatic checks, and a person with a screen reader before release.
    - **Attacks:** scripts in fields and pasted content, CSS that leaks data, hostile elements, and an AI beyond its permissions.
    - **AI:** a fixed set of requests per release, judged by people.

## Build steps

1. **Two tests first:** dragging into the isolated frame, and size and speed of the renderer in the browser. If one fails, Decision 15 or 26 changes.
2. **Page format, actions, checks, `drafts` and the text form** (Decision 10b). The IDs and `drafts` should come already in piece 2, because translation and the ordinary editor need them.
3. **Element format, renderer, styles and the first basic elements.** The guides are drafted here (0001/D81).
4. **The editor:** canvas, panel, structure, code view, undo, autosave, phone.
5. **AI tools** for the same actions, and for the page as text, on the server's MCP and in the open page with WebMCP (Decision 39a).
6. **Templates, content lists and dynamic values.**
7. **Motion, the remaining elements, and custom code.**
8. **Themes:** files in the text form, export, activation, and our first ones.
9. **Security, performance and accessibility review.**

## Points in earlier records to settle

None of them has been changed.

- **0004, Decision 20** leaves out what isn't translated. For templates that would remove headers. Decision 12 makes an exception.
- **0001/D41** lists forms as a paid plugin, while people expect a form in a builder. See question 2.
- **0001/D16** allows web views in the native apps only for special plugin screens. The builder needs one too (Decision 33).
- **0001/D49** puts live connections in a plugin. The editor needs a small built-in one, to show an AI tool's changes as they happen.
- **0001/D47** promises identical preview, but server-only plugins can change the output (Decision 15).
- **0001/D46 and D47** can be read as "every element is a web component". Decision 14 reads it as "where it helps".
- **0002** has no place for changes to a published page before they go live (Decision 9), and `installed_packages` has no kind for themes.

## Answered by the founder

On 2026-12-22:

1. **AI tools can't publish directly** by default. A setting allows it, as for translations.
2. **A simple contact form is free in the core:** a few fields, stored and sent by email. Advanced forms stay in the paid plugin. This narrows 0001/D41.
3. **Administrators may add scripts that run on the whole site,** such as a chat window, after a clear warning. AI tools, themes and editors can't.
4. **Simple elements may be plain HTML** instead of web components (Decision 14).

---

## As built

Build steps 1 to 3, on 2026-12-26, for version 0.4.0. **Everything here is ours, and was approved on 28 December 2026 (see Status).** Decision numbers without a record are from this one.

### Step 1: what the two trials showed

Both hold, so Decisions 15 and 26 stand as they are. They stay as tests in `crates/server/tests/browser/builder`. Run them with `npm run test:builder`.

- **Dragging into the frame** works in Chromium, Firefox and WebKit, with a mouse, by touch and with the keyboard. Seven tests in each browser, run three times each: 63 of 63 passed.
  - The ghost is less than one pixel from the pointer after every event, also while the page scrolls, at every edge, and outside the window.
  - Escape cancels, the page scrolls at its upper and lower edge, and what moved is read out to screen readers.
  - Nothing in the frame reaches the page around it.
  - **Not tried:** a real finger. Chromium's touches come from the browser itself. In Firefox and WebKit they are made by a script, because Playwright has no way to drag with a finger there. A person with a phone must try it before release.
- **The renderer in the browser.** Decision 26 has no numbers. We measured against those in Decision 41: 50 ms for a change on a page of 300 elements, and 3 seconds until the editor is ready.

  | Milliseconds, the middle of 30 (and the second slowest) | 50 elements | 500 | 2,000 |
  |---|---|---|---|
  | Chromium: change a text | 0.5 (0.7) | 3.7 (3.9) | 15.4 (15.7) |
  | Chromium: make the HTML and CSS | 0.3 (0.4) | 1.1 (1.2) | 4.4 (4.5) |
  | Chromium: both, and the browser shows it | 1.0 (1.7) | 13.8 (14.2) | 48.5 (54.4) |
  | WebKit: both, and the browser shows it | 2 (3) | 17 (19) | 56 (62) |
  | Firefox: both, and the browser shows it | 2 (4) | 51 (94) | 127 (201) |

  - **Size:** 782 KB as Rust builds it, and 193 KB as it's sent (Brotli). It starts in 13 to 38 ms. With `wasm-opt -O3` it's 633 KB.
  - **How it was measured:** real sections with columns, buttons and pictures, on a Mac that was busy with other work. The elements took 5 KB of HTML for 50, and 225 KB for 2,000.
  - **What it means:** the goal holds at 300 elements in Chromium and WebKit. In Firefox it is close: 51 ms at 500. On a page at the limit, Firefox needs up to 0.2 seconds for a change, nearly all of it to lay out the whole page again. The trial replaces everything each time. The editor should replace only the element that changed.
  - **The same page, byte for byte,** from the program on the server and from all three browsers, also after edits, in two languages, and for what is refused.

### Step 2: pages, actions and checks

- **The page format is still 1,** and no migration was needed. An element has two new, optional parts: `style`, and children in more types than before. *Why:* pages from today's editor are already such trees, and open unchanged.
- **New actions:** `duplicate`, `wrap` and `set_style`, next to `insert`, `replace`, `replace_text`, `move`, `remove` and the settings of each element. The dashboard, the API and the AI tools share them. Each can be undone, and changes by two people are merged by element, by setting and by single style on one width.
- **A copy can be given its ID** (`as`). The others inside it follow from that one. *Why:* the browser and the server do the same edits, and must end with the same page.
- **The ordinary editor shows a built part as one box, with a field for each text in it.** The part can't be taken apart there. *Alternative:* showing its headings and texts as lines among the others. Then a line could be joined with one from another column.
- **When a page is built** (it has a section at the top level), its sections go from edge to edge, and the page's own heading 1 replaces the title that is otherwise shown. *Why:* a page needs exactly one title for screen readers and search engines.
- **AI tools are told about elements once,** in `edit_content`. The whole list of tools may take 42,000 characters. *Why:* it's read into every conversation. `create_content` refers to it.

### The text form (Decision 10b)

In `crates/core/src/page/markup`: `Page::to_text`, `from_text`, `from_new_text` and `edits_from_text`, and `Content::edit_as_text`, which saves. No screen, address or MCP tool uses it yet. A comment at the top of the folder has the whole form in one table.

- **What is left out is as it always starts.** The version is only written when it isn't the newest, and the IDs only when asked for. *Why:* short enough to read. The IDs are safest for a program that writes the page back.
- **A line break is a space, and `<br>` is a line break,** so long texts can be on several lines. Two spaces beside each other are kept.
- **Notes such as `<!-- … -->` are refused.** *Why:* the tree has no place for them, and it's better to say so than to lose them.
- **Settings and styles have the same names as in the panel's data,** such as `paddingBlock`. `padding-block` is understood too.
- **Differs from the same actions in one thing:** when two people remove the same element, the text is saved anyway. An action would be refused.
- **Elements that the site doesn't know** can be moved, copied as they are, and removed, as with actions. If one has changed inside, its ID must stay in the text. A mistake says so.
- **Limits:** 2,000 elements, 20 levels and 2 MB as before. The text itself may be 12 MB, and hostile texts of 1 MB are read in seconds in a test program without optimisation.
- **Tested** with 4,000 random pages there and back, 4,000 pages with random edits, 6,000 pairs of people, and 30,000 broken texts.

### Step 3: elements, styles and the renderer

- **A guide for those who make elements** is in [docs/plugins/elements.md](../plugins/elements.md) (0001, Decision 81). A test builds the element in it.
- **An element is a folder** in `crates/core/elements`, as Decision 13 says. Fifteen are built: section, container, grid, divider and spacer; heading, text, list, list item, quote, link, button and icon; picture and video. The names and descriptions are in English and Norwegian, and are the same for people and AI tools. *Differs from Decision 17:* a link of its own is new, and a video came early. The rest are in step 7.
- **Templates have only `if`, and no loop,** and escape every value. What they may write is checked when an element is loaded: no scripts, no event handlers, no `style="…"`, and every address goes through one check.
- **Our own icons:** 35, drawn for this, with names in both languages. *Since 0.4.0* they are one library with those of the menus, 102 in all, and each has more words to be found by. Icons that people bring can be used in the same places (0014).
- **All the CSS is inside the page.** *Differs from Decision 21,* which wants one shared file for the site. *Why:* Decision 86 of 0001. HTML and CSS that come in one answer can't be from two versions, with any number of servers, and an old page in a browser never misses its file. The bakery page in the tests is 26 KB with its CSS (17 KB), and 7.6 KB as it is sent. The goal is 40 KB. *What it costs:* a visitor who opens a second page gets the shared part again. If that weighs later, a file named by its content can come back, once every server can answer for the files of the others.
  - **Pages from before 0.4.0** that are still open ask for the old file, and get the look of today.
  - The security policy has the hash of exactly that CSS, so no other is accepted.
- **Styles are a closed list** of named properties with checked values, never CSS as text. So nothing in a page can add an address, a rule or a selector. The names say "start" and "end".
- **Free values are refused from AI tools,** as Decision 38 says, and allowed for people. Copying and moving what is there already is allowed for both.
- **The design of the site** (colors, letters, sizes, space, corners, shadows and widths) is stored as what differs from the start. It's changed by those who may change the look, and never by an AI tool. Each change is in the Event log.
- **A video asks nobody for anything before a click,** and works without JavaScript. Its frame holds a page of our own with one link, which opens the player in the same place. *Why not a player that loads late:* browsers ignore `loading="lazy"` when scripts are off, and would tell the video's website about everyone who opens the page. Only a page with a video lets that website in.

### After the review of steps 1 to 3

Chosen while building, and approved on 28 December 2026:

- **Each action checks the limits before it's done,** and not only the finished page. Copying a copy of a copy grew to 32,768 levels with 30 small actions, and ended the server. While a list of actions is being done, a page can have twice the elements, levels and bytes that it may have in the end. *Why twice:* something new can then be put in before the old goes. No page that is put together, whatever it's for, has more than 100 levels, so nothing that walks one can fill the stack.
- **What a page draws stays in its own place.** The content is cut above and below, and is a layer of its own, so no style can put an element over the header, the title or the line about drafts. Pages of text have room above and below for shadows, and aren't cut at the sides, where wide pictures are. Pages of sections are cut at every edge. *Alternative:* forbidding negative margins. They are useful inside a page, and other styles could do the same.
- **A button or a link without words** can say what it's called (`label`), for people who listen to the page. Every entry has `reminders`: what lacks a name, and which pictures lack a description. Publishing answers with them too, and is never stopped by them. Until somebody has written a name, it's read aloud as "Link".
- **A link with other marks inside it** is one link.
- **A design token that this version can't read** is kept when the design is changed, as unknown elements are.

### No downtime (0001, Decision 86)

- **The set of elements is a value,** `Elements`, that can be shared and never changes. A request takes it once at the start and keeps it. `ServerHost::replace_elements` puts another in its place in one step. Nothing is global.
- **An element whose pack is off or missing** stays in the page untouched. Visitors see what is inside it and nothing else. The outline in the API and MCP says `missing`, and the ordinary editor shows its box.
- **Publishing and changing the design** are each one write in the database, and the HTML and CSS are made from it in the same request.
- **Element versions:** an element on a page keeps its version, and its old folder stays in the program. A page is never rewritten by an update. *Differs from Decision 7,* which has steps that convert. *Why:* going back needs no steps then, and an old page looks as it did. A new version is first only read (`only_read`), and written one release later. So **any new setting or style of an element needs a new version of it.** *From 0.11.0 on, a version that only adds settings is in the same folder:* see [More settings for an element that is on a page](#more-settings-for-an-element-that-is-on-a-page).
- **Tested with visitors** (`crates/server/tests/all/builder.rs`): three readers ask without a break while the elements are replaced 40 times, every fourth time with the pack off, and while a page and the design are published 40 times. None failed, and none was mixed. The same with three servers on one database, where two have a newer version of the pack than the third.

### Step 4: the editor

A page is built by dragging, in the panel, in the tree, and as text beside the page. It's at `/dashboard/entries/{id}/build`. Pages are made there and nowhere else (see "Pages have only the builder" below). Chosen while building, and **approved on 28 December 2026:**

- **One book.** Whatever somebody does, on the page, in the panel, in the tree or as text, goes through one place (`book.js`) that asks the core, and everything that shows the page hears of it from there. *Why:* the four ways can't come to differ. The tests build the same page by dragging, with the keyboard and as code, and compare what is stored.
- **The outline, the small toolbar and the line for where something lands are inside the frame,** in a shadow root. Only the ghost, the panel and the rest are outside. *Differs from Decision 26,* which has the buttons outside. *Why:* they stay exactly at the element while the page scrolls. They can only ask for what a person could do anyway, and everything is checked outside.
- **The ghost is drawn by the core, and never from the frame's own HTML.** *Why:* nothing from the frame gets into the page around it.
- **Escape always wins,** also when the pointer is let go at the same moment. Each side marks the drag as cancelled for itself.
- **Letters that somebody writes in the frame have numbers,** and what comes back from the core says which of them it knows. So an answer that is late never takes a word back.
- **What is only half written as code never disturbs the page,** and the line says what is wrong. The text stays as it was written until it's whole, whatever others do. Then it's put together with what they did.
- **What is dropped on the page itself gets a section around it.** *Why:* the page then goes from edge to edge at once, and nobody has to know what a section is.
- **A new element is empty and says what it's for** ("Write something"), instead of beginning with an example text. *Why:* example texts get published.
- **An empty page offers six sections that look good,** drawn from the page's own design. Eight are made: a welcome, three reasons, three steps, prices, a quote, questions, where to find you, and a last word. Each is a text file in `crates/core/sections`, in both languages.
- **The width that somebody looks at, and the one that the choices are for, are two things.** The first is at the top, the second in the panel. It begins with every screen, and always says which. *Why:* they were one, and whoever opened a page on a phone changed it for phones only without knowing.
- **Values for each width:** a dot marks what is chosen for the width that is shown. What comes from a wider one says from where, and can be taken away again.
- **Reminders are kind, and shown where the words go:** in the panel at the field, as a dot in the tree, and as one line on the page. Before publishing, they are listed with a button to each and with "Publish anyway". Nothing is ever stopped by them.
- **Copy and paste is text,** the same as in the code view. *Why:* it can be sent, kept and pasted into another site, and is checked as everything else.
- **On a phone,** the panels come from below. A finger that rests lifts what is under it, and one that moves scrolls. The page is shown as on a phone there, and the menu at the top can show it as on something else.
- **The site's font may be fetched by any page** (`access-control-allow-origin: *`). *Why:* the frame counts as another site. The font is free for everyone to use.
- **The title above a built page is as wide as its sections,** and no longer as narrow as a text. Then it's at the same place as what is below it.
- **Nothing that somebody has written or placed goes away in silence, and "Saved" is only said when what is on the screen is what is stored.** Whatever somebody does ends as stored, as waiting for a connection, or as refused. What is refused is kept in one place (`waiting.js`): half-written code, a text that is too long, words in something that somebody else took away, a value that isn't one, and a picture that never arrived. Each stays where it was written, says why, and can be shown, copied or left out. The top says "Not all of it is saved" until somebody has dealt with it, also when the words are in a message and nowhere on the page. Leaving the page asks first, the browser keeps it, and publishing says what isn't with it. *Why in one place:* a reviewer found nine ways to lose work, and each looked fine by itself.
- **When two change the page,** what is new goes to the nearest neighbour that is left, then to the end of what it was in, then to the page. What can't be anywhere is told, with a button that puts it back. The core does it (`merge.rs`), and random pages test it.
- **Undo stays in the text** when somebody writes, with the cursor at the change. In half-written code it goes back a word at a time first. **Backspace and Delete take an element away only when somebody chose it themselves,** and once for each press.
- **Backspace at the start of a text joins it with the one before,** and several paragraphs that are pasted are several elements. Each is one step to undo.
- **A text that is too long is never split by itself.** *Why:* nobody asked for two elements. It stays as it is and says how long it may be.
- **The tools and the pluses lie on nothing.** The tools take the first free place around the element, and stay there while it's free. When there's none, and always on a phone, they are a strip at the bottom. A plus that has no free place isn't shown, and then "Add after" is in the tools.
- **The second press of a double one is for the same element as the first.** The tools come at the first press, so they and the pluses are never drawn where somebody has just pressed, and the page doesn't scroll then. When the strip would be there, it's at the top of the window instead. No time decides this: the place counts until the next press, a key, or a choice in the tree or the panel. It's the same with a finger, with more room around it. *Why:* the second press could land on "Move up" or "Remove". **Chosen while building, and not seen by the founder yet.**
- **What somebody presses stays where it is until they let go.** The tools at an element aren't placed again in the middle of a press, and where the design of the site is changed, a color that somebody else adds comes into the list afterwards. In the writing editor, a notice above the text comes or goes afterwards too, and what the person looks at doesn't move with it. The list of pages under the field for a link goes afterwards in the same way. Nobody waits for more than their own finger. *Why:* when the page or the list moved, the press was for the button that came there, or for none. **Chosen while building, and not yet seen by the founder.**
- **Everything works without a pointer.** Enter on "Move" lifts the element, the arrows carry it and say where it would land, Enter lets it go, and Escape leaves it. The focus is at the same button after that, and at "Move" of the next element after deleting.
- **Signed out:** a button opens the sign-in in a new tab, and the page goes on by itself. If somebody else signs in, nothing is saved as theirs.
- **The browser of whoever writes gets the names of those who have changed this page,** and no longer of everybody on the site.
- **How quick it is,** measured on a page of 301 elements, on a Mac that was very busy with other work (`building-speed.spec.js`). The goals in Decision 41 are 50 ms and 3 seconds:

  | Milliseconds, the middle (and the slowest) | Chromium | Firefox | WebKit |
  |---|---|---|---|
  | From a letter in the panel to the page | 11 (21) | 9 (27) | 12 (32) |
  | From the pointer to the ghost | 15 (18) | 7 (26) | 8 (16) |
  | From the address until the editor is ready | 450 | 464 | 581 |

- **A large page can be published on MySQL too.** MySQL sorts whole rows, and refused when one was larger than 256 KB, while a page can have 2 MB. When it refuses, the ids are sorted alone now, and the rows are put in their order. It's in 0.2.2 too, because long posts had the same mistake.

- **The field with the code is only laid out while somebody points at it or writes in it.** What is seen is the colored lines behind it, and those are always right. *Why:* one browser engine takes longer for each text that a long field has had: dropping something on 2,000 elements with the code open took 2.5 seconds, and takes 0.17 now.

#### Names, looks and the design of the site

The rest of step 4. Chosen while building, and **approved on 28 December 2026:**

- **What somebody calls an element is in its style,** as `called`, beside the widths. *Why there:* every released version keeps what it doesn't know in a style, and refuses a page with a key it doesn't know on an element. So going back to an older version loses no names. Visitors never get them. As text it's `called="Opening hours"`.
- **A named style is kept with the design of the site,** in the same row, and an element that follows one says `named`. *Why:* one change is one write, so all pages have the new look at the same moment, and it has the same rights as the design, the same versions and the same line in the Event log. A site has at most 100.
- **A named style is worked out when the page is drawn,** and isn't a class of its own. *Differs from Decision 21,* which has a layer for it. *Why:* what counts is what is nearest: the element's own choice, then the named style, then what the element has from the start. A choice for a wide screen on the element itself counts over a choice for phones in the named style, and layers can't say that.
- **Whether something is seen isn't a part of a look.** A named style can't hide anything, and neither can a look that is copied.
- **AI tools can use named styles and never change them,** as with the rest of the design.
- **A named style that is deleted changes no page.** The elements look as they do without it, and have it again if somebody takes the deleting back. Changing or deleting one asks first, because it's seen on published pages at once. Making one asks only for its name.
- **Something new on a page that isn't in the design is refused,** and the editor knows it before the site says so. What is pasted from another site leaves that site's colors and named styles behind.
- **"Use the look you copied"** gives the look of what was copied to something else, on this page or another one. An element takes only what it can have, and keeps its name. It's one step to undo. The keys are Ctrl or Command, Shift and V.
- **The design is changed at the side, with the page beside it.** Colors, letters, sizes, room, corners, shadows and widths each have a field. The page shows it at once, and nobody else sees it until somebody presses "Save for the whole site". *Why not at once, as for a page:* a page has a draft, and the design doesn't. Every published page changes with it. Until it's saved the top says "Not all of it is saved", the browser keeps it, and leaving asks. After saving, one press takes it back. *Alternative:* a draft of the design on the site, that several people can work on together. It can come with the themes (Decision 42).
- **When two change the design,** both are kept when they changed different things. When it's the same thing, it's said, and nothing is saved until somebody has looked at it again. Everybody who has a page open in the editor sees the new design at once.
- **Colors that not everybody can read on each other are pointed out** while somebody chooses them. It never stops anybody.
- *Missing:* adding a color of one's own is possible through the API, and not in the editor yet.
- **In the tree,** a name is changed with F2, two clicks or the pencil, and something is hidden with H or the eye. The panel has both too, for a finger and for people who listen. *Changed:* two clicks went to the text before. Enter still does.
- **What is hidden on a screen isn't on the page there, for whoever builds it either.** The tree shows it, and the panel says where it's hidden, with a button that shows it again. *Why not a faint copy on the page:* then the page wouldn't be as it is.
- **One field finds everything:** things to add, what can be done, what is on the page, and the site's other pages. It's where things to add already were, with the same keys. What can be done is only shown when somebody has written something, so the field is as calm as before.
- **From right to left is one button,** at the widths. It only changes how the page is shown here, to see that it holds.
- **What is wrong in the code is said in the language of whoever writes it.** The core says everything in English, because programs and AI tools read it. A file has each message in English and in Norwegian (`crates/core/src/page/mistakes/nb.txt`), and what is from the page is moved over. *Why not messages with codes:* there are more than a hundred places where something can be wrong, and the text stays where the mistake is found. A test writes thousands of broken texts, and fails when one leads to a message that nobody has translated. A message that isn't there is shown in English, and marked as English for people who listen.

#### After it was tried by hand

- **A press is heard wherever the pointer goes.** A mouse is captured when its button goes down, and a move without a button ends what was being dragged. *Why:* a quick move left the tile before the drag began, so nothing landed, and the element hung on the pointer afterwards.
- **A link is found by the title of the page.** "Goes to", the element Link, links in a text and links in the ordinary editor have the same field (`leads.js`). It finds pages, posts and the front page, takes any address, and says what an address of the site leads to. What has no address yet isn't shown, and a line says so. *What is stored is the address,* as before, so a link doesn't follow a page that gets another one. Items in menus do.
- **What stands in the way of publishing is said:** a title that is missing, a page above that isn't published, or the trash. The cursor goes to the title when that is what's missing. The API has a code for each.

#### Pages have only the builder

**Decided by the founder on 2026-12-27:** "only posts or custom post types should have this kind of editor, pages should only have the page builder." So there's no way between two editors any more: neither "Build the page" nor a pencil that leads back. It comes with the builder in 0.4.0.

- **Which editor a type has is said in one place:** `PostType.editor` in the core, which is `Builds` for pages and `Writes` for posts and for the types that a site makes itself. Nothing asks whether something is a page.
- **Every link leads to the same address as before,** `/dashboard/entries/{id}`, and that leads on to the builder for what is built, with what came after it in the address. Links from before 0.4.0 still work. What somebody may only read, and what is in the trash, is shown to read, as for posts.
- **Pages from 0.1.0 to 0.3.0 open as they are.** The builder reads the same page format, so nothing is converted, and opening one stores nothing. A page of text stays as narrow as it was, until somebody puts a section on it.
- **MCP and the API are as they were,** also for pages.

Chosen while building it, and **approved on 28 December 2026:**

- **What is known about the page is in the panel, when nothing on the page is chosen:** its status, address, "Under", the picture and the text for sharing, the site's own fields, what AI tools changed, and the keys. A button at the top opens it too. *Why there:* it's the same place as for an element, and nothing new to learn.
- **The title is there too, at the top of it** (31 December 2026), after the founder had looked for it in vain: "there are no places to add the page title in the page builder". The field at the top of the window stays, and looks like a field while it's empty. Both are one title with one owner (`headline.js`), which puts every key in both, and everything else asks it. When a page is published without a title, the cursor goes to the field at the top, because that one is always on the screen, also on a phone. Both fields say what is missing until somebody writes. A template has a "Name" instead, that only those who make the site see.
- **An entry without a title is called what the first heading on its page says** (31 December 2026), after the founder's own front page had been published without one. The browser tab said " · " and the name of the site, and the structured data had an empty name. `called` in the core decides it, for everything that visitors and programs get: the window, search engines, sharing, breadcrumbs, `llms.txt`, menus, lists and templates. The heading can be of any level, but it has to be one that everyone sees, and not one that shows the title. With no heading there's only the name of the site, and in a menu or a list the end of the address. For the front page it's always the name of the site, because that is what it is, and in a menu it's "Home". *Why it's worked out each time and not written in as the title:* then a new heading would leave the old title behind, and nobody would know that it had been made up. *In the dashboard* such an entry still says "No title", so that somebody sees that a title is missing.
- **The address comes from the same words** when nobody has written one. Only a page with neither a title nor a heading is refused, and the front page isn't, see [record 0017](0017-the-front-page.md). A template needs its name, whatever is on it.
- **What stands in is shown in the empty title field,** in the panel and at the top, and in how the page can look in a search engine. The first heading isn't shown once more above the page, and whoever listens to the page still gets a heading of the first level.
- **A press in the panel always counts** (31 December 2026). The panel was made anew whenever the design had been read, also when it was the same design. That happens each time somebody's rights change, such as when somebody makes a content type. A press in that moment hit a button that was gone before it was let go, and nothing happened. The same design is no news now. Another one makes only the choices of looks anew, and waits until nobody presses one of them.
- **For a page, the main picture is the picture for sharing, and isn't on the page.** A new one is stored with `only_shared`. A page that had its main picture at the top still has it there, and gets a checkbox: "Show it at the top of the page too". *Why not take it away from old pages:* they have to look the same until somebody changes them. An older version of Componentor doesn't know `only_shared`, so after going back the picture is at the top there.
- **What AI tools changed is with the element that it's about.** A dot in the tree, a dashed line on the page and a count below it show where. All of it is listed in the settings of the page, with "Undo all" and "Keep all". *Why not in the text, as in the ordinary editor:* on a page with columns there's no place beside the text.
- **A text can become another kind of text:** text, heading, list, numbered list or quote. It's in the panel and in the search. A point in a list goes in and out with Ctrl or Command and the brackets, or with Alt and the arrows. *Why:* the ordinary editor could do it, and without it a list had to be written again.
- **What is pasted from other programs keeps its headings, lists, quotes, links, bold and italic,** read by the same code as in the ordinary editor. In a list, all of it becomes points. Pictures on other websites are left out, and that is said.
- **Pictures are dropped from the computer right on the page,** and pasted.
- **Without JavaScript,** a page can be read, published, taken back and put in the trash, and has its history, as before.

#### Saving is certain

A second review found that words could still disappear in silence, in ordinary use. The causes had one root: the browser guessed what the site had done. After a lost answer it read the page, compared it with what it had sent, and took one trace as proof. Chosen instead, and **approved on 28 December 2026:**

- **Every save has an id.** A window makes one up when it opens, and numbers its saves. The site stores the last number of each window, with what came of it, in the same transaction as the change (the table `saves`). When the same save comes again, it isn't done again, and gets the same answer, with what was written over. The answer also says who wrote that, by name: the news about somebody who came later can arrive after it, or never. So a lost answer is only asked for again, by an open window or by the next one that opens the page, and nothing is ever compared to find out. *Why only the last one:* a window sends one save at a time, so an earlier one never comes back. One that does is refused. A window that has saved nothing for 90 days is forgotten.
- **Every save brings what it stands on:** each part that it changes, as that person had it on the screen. The site compares that with what it has, and what is different is written over without having been seen. *Why not only the version:* autosaves replace each other in the history, so the version that somebody saw can be gone, and one that they never saw can have its number.
- **Two people can write in the same text.** The site knows what each of them had there and what they made of it, so it does both changes, word by word. In the same place, what somebody writes stands right after what they wrote before, so each one's words follow each other and none is broken, in whatever order the saves come. Nobody is told anything, because nothing is written over. When somebody else's word comes right after a cursor that stood at the end after a space, what is typed there gets a space after it. Otherwise both would go on in one word, and change the same words. A cursor at the end of a word that somebody else is still writing goes along to the end of that word, wherever in the text it is. *Before 30 December 2026* the page builder left it where it was, and so did the writing editor in the middle of a text: what was typed then came inside the other one's word, as in "ann2 bea3qq". Every letter was stored, but the word was broken and nobody was told. When both have changed the same words, or one goes on after words that the other has taken away, or one adds to a text that the other has written anew, the last one counts and is told, as before. *Why:* "the last one wins" was made for one change each. When two people write at the end of the same text at once, each save took away letters of the other, and the messages had them in pieces. *Why on the site:* it's the only place where the saves come one after the other, so it needs no time to wait and no guess. It only does this for a save, and not for an AI tool, which hears that it has to read again. **This changes 0006, Decision 9.** Chosen on 28 December 2026, and the founder hasn't seen it yet.
- **Undo in the ordinary editor takes back one's own words,** and leaves what somebody else has written in the same text since. If they have changed the same words, nothing happens and that is said, as in the builder. *Known limit:* "Undo" on a message about a picture still takes the picture as it was, with a description that somebody else has written meanwhile.
- **What an AI tool in the browser made is saved by itself.** What the person writes meanwhile is in the next save, and theirs. When the site refuses the tool because somebody else was quicker, its change goes from the screen and the tool gets both texts. The title goes in the same save as the rest.
- **A refusal says that it was about a save** (`is_save`). While a site is updated or goes back, an older version can answer a newer window. It doesn't know saves and refuses them all. Without that word the window keeps what was written and sends it again later.
- **What a person takes away has to be something that they have seen.** When others have put something in it meanwhile, the save is refused. The browser reads the page again, keeps what is new, and saves the rest.
- **Every request says whose window it is** (`x-person`). When somebody else is signed in by then, nothing is done, whatever it's about.
- **One place knows what somebody has seen** (`stood.js`). It moves on only when the frame says that what is new is on its screen, and letters that were on their way count as written before that. A part that somebody has changed keeps what they saw until it's stored.
- **What was taken away and written in by somebody else is shown in a message,** one for each text, with "Put it back".
- **What waits can be gone through.** In a text that is too long, undo takes one word at a time. What is left out can be brought back with one press. Words in a message can still be put back after the page was closed, and code from two windows is kept as two.
- **The ordinary editor uses the same,** because the part that saves is one file for both. It guessed in the same way until now. After a lost answer, words could be missing when somebody else had made one of the same changes, and what was written over wasn't always told.
- **What a window has when it closes comes to the next one,** also to one that was open already. A window waits for the lock of each of the others, and never asks again and again. What is half written is kept in the browser at each key, not only when the window closes.
- **Words from a closed window are shown at once,** also when the site can't say yet whether it stored the last save, such as when somebody has saved too much. That save is then sent by the new window, with its own number, before anything else.
- **News that comes before the editor is ready waits in line,** and is read as soon as it is.
- **What waits in the browser has one owner** (`kept.js`), after a third review. Every entry says which format it has, and has pages as the site stores them, so both editors and later versions can read it. What 0.1 to 0.3 kept is read too. It never throws: a browser that is full, forbids it or has something unreadable is an answer like any other, and saving goes on.
- **What can't be read or brought back is shown,** with its words, and stays in the browser until somebody closes that message.
- **One place puts together what several windows made** (`joined.js`), and it always says what has no place. For the same text, setting or address, the window that is open counts, and what the closed one had is shown in a message, as it is when somebody else is written over. *Why not both in the text:* a window that is closed can have had its words for days, and whoever is here sees and decides. That also holds when the open one had stored its choice already, and the site first hears of the closed one's after that. What somebody else has stored meanwhile isn't the open window's: there the words of the closed one count, and what they write over is told.
- **"It wasn't there" is something that is remembered too.** When a text was taken away and two people put it back, the one who comes last is told what the other one had written in it. The same goes for "Put it back" on a text that somebody else has put back already.
- **Nothing is forgotten between two saves.** Seeing that nobody has anything more to save and being done is one step.
- **A request that nobody answers doesn't hold up the next one** (since 0.4.1). When a line is lost, a browser can go on waiting for an answer that never comes, and every later save waits behind that one. So when the browser says that the line is back, or the live connection has been lost and stands again, whatever the saving waits for is given up and sent again. That is safe, because the site does each save once. *Why no limit on the time:* a slow save would be broken off too. *Known limit:* when the line falls silent and neither of the two notices, it lasts until the browser gives up by itself. Until then it says "Saving", and what is written is kept in the browser.
- **When bringing back what a closed window had goes wrong halfway,** the open one is as it was before, reads the page again, and shows the words in a message.
- **Words are kept in the browser when they're written,** and not first when something fails. When the browser has no room, nothing says that they're kept.
- **A save is finished after the page is closed only when it's small enough,** counted in bytes and together with others on their way: browsers take 64 KiB in all. Larger ones are sent in the ordinary way, and the browser asks before the page is closed.
- **Leaving the page in the middle of carrying something** lets it go where it was, and saves then.
- **Known limit: letters from the last moment before the window is closed.** What somebody writes on the page comes from a frame that is shut off from the rest, and arrives a moment later, usually a few milliseconds. When the window is closed within that moment, which takes a busy computer, those letters are gone and nobody is asked. Everything from before is kept. Letting the frame ask by itself was tried on 27 December 2026 and left out: Chromium asks each time, Firefox didn't when a busy page was closed, and WebKit never asks for a frame that is shut off. It would also need `allow-modals`, which lets what is in the frame open windows that ask. What a phone does wasn't tried. A test holds that no more than this can go. The founder hasn't seen this one yet.
- **Anything, at random,** is a test that stays: two people, three windows and a tool do whatever they like with a bad connection, sign out, choose pictures and leave code half written. Six runs are always made. `SEEDS=1-200` makes many.

### Step 5: AI tools

A connected tool builds a page with the same actions as people, or as text. A page of the dashboard offers the same tools to an AI in the browser (Decision 39a). Chosen while building, and **approved on 28 December 2026:**

- **Four tools are new:** `write_page` takes the whole page as text, `check_page` says what could be better, `list_elements` has the elements and how one is written, and `get_design` has the tokens, the named styles and the sections that are made already. `edit_content` and `write_page` can only try, with `try`. `get_content` gives the page as text too. *Why text:* it's the shortest way to say a page, and the same as in the code view, so an element that stays keeps its id, its history and what others do to it.
- **A check has no browser.** It finds headings that skip a level, colors that are hard to read, what lacks a name or a description, empty elements, and what is wider than a phone. How a page looks, somebody has to see, and it says so. *Missing:* pictures of the page in three widths, as in Decision 38. The server would need a browser for that.
- **Every description got shorter,** so that it fits what browsers advise. The connected tools have the same ones.
- **Two tools aren't offered in the browser:** those that give out an address that works without signing in, for a preview and for an upload.
- **Changing the open page takes two steps.** The site works out what the page comes to, and stores nothing. The page then shows it, as one step to undo, and saves it as it saves everything, with a mark that a tool did it. That only happens when the site and the screen have the same page at that moment. When somebody has written something meanwhile, it's worked out again. *Why not let the site do it and read the page again:* what somebody was writing at that moment would be put together with it afterwards, and undo wouldn't know of it.
- **Undo takes back what is on the page.** The title, the address and the fields have no undo in the editor, for people either. They are taken back with "Undo" at the mark, or in the history.
- **When somebody is in the middle of dragging, or a word isn't finished,** the tool hears that, and nothing happens.
- **The history calls it "Tool in the browser".** *Why no name:* a page can't find out which one it is.
- **What is asked first:** publishing, the trash, taking back a change, a new content type, and what a place such as the header shows. It's our own dialog, and the keyboard is on "No", for whoever was typing when it came. When the tool stops waiting, the question goes away. Someone who would be refused anyway isn't asked.
- **A long answer comes in parts** of about 1,500 characters, only in the browser. After a change it says what was left out.
- **No header says who may offer tools.** Without one, browsers let only the page itself do it, and the frame with the page is refused. That is what we want, and a test holds it. *Why not say it anyway:* a browser that doesn't know the word yet writes an error on every page.
- **An owner's token** is `BROWSER_TOOLS_TOKEN`, and is sent only with pages that offer tools. We haven't registered for any trial, so it isn't tried with a real token.
- **Tested with the real thing:** the Chromium that the tests use (161) has it behind a flag, so there's no stand-in. In the other browsers, two small files are loaded, look, and do nothing.

### Step 6: templates, content lists and dynamic values

Being built, for version 0.5.0. **Chosen while building, and not seen by the founder yet.**

#### Header and footer

- **A template is an entry of the type `_template`,** with a field `part` that says what it is. *Differs from Decision 22,* which calls the type `template`: a site can have made a type of its own with that name, and those always begin with a letter. The type is only in the program, so there's no migration.
- **They have a page of their own, "Templates",** with a card for each part: what visitors see now, and a button to make one. They will be found under Themes when themes exist (step 8).
- **Whoever may change the design may change templates,** because both are on every page.
- **Until somebody publishes one, the site looks as it always has.** A header alone replaces only the header.
- **Two elements are from the site: the logo and the menu.** The logo is a picture, or else the name of the site, and leads to the front page. The menu is the one of a place, or a certain one. So there's one place to change a menu, and it's the same as before.
- **The menu shows all that a menu can have** (0013): headings, panels with pictures and words, icons, links in a new tab, and who sees what. In a column there's no room for a panel, so everything in it is open, without pictures and words.
- **Who sees an item is decided on the server here too.** A page with such a menu is kept by caches for visitors only, and never for somebody who is signed in. A menu that a template replaces isn't read, so it can't make a page private that is the same for everyone.
- **Whoever builds sees a menu as a visitor does** who isn't signed in. How it looks to others is in the preview of the menu, with the header around it.
- **An icon in a template is one that is used,** and is listed before it's deleted. A link in a template to the page that was chosen as the front page says `/`, like all others.
- **A header is a page to the program.** The same builder, text form, saving, history and undo work on it. On the canvas it's at its place, with the front page faded as an example.
- **It begins as one of a few that are made already,** with the site's own name and menu in them: four headers and three footers.
- **One that has no version in the language of the page is shown in the main language.** *Why:* a page without a header is worse than one in another language.
- **When two headers are for the same pages, the one that was published last counts.** The page Templates says which one visitors see.
- **Preview of a menu shows the header of the site too,** with the draft of the menu in it.
- **Publishing a second header says whose place it takes,** in the same dialog that asks about what is missing.
- **A template that is put back on the site counts as published last.** Nobody expects it to stay hidden behind the one they just replaced.
- **The texts that came with a design are examples until somebody writes their own.** The element remembers a short mark of the text that it was made with (`example` in its style), so nothing compares words with a list, undo brings the example back as one, and the same words written by a person are no example.
    - Publishing with one left lists them, each with "Write my own" and "It's right", and "Publish anyway". It asks again each time until they are changed or said to be right. Publishing from a list, or without scripts, leads to the same list.
    - It holds for pages too, and the code view doesn't show the mark. AI tools read which texts are examples among the reminders of an entry.
- **A menu is one line where there's room for it, and a button where there isn't.** Which width that is follows from the words in it, worked out when the page is made: from 768, 1,024 or 1,280 pixels, or never. So a menu never breaks into two lines, and there's no script to wait for. The button, Escape and the way back of the focus are the browser's own (`popover`).
- **A header can stay at the top while somebody scrolls.** It's off from the start, and never on in windows lower than 30 rem, such as a phone on its side. The room above what a link leads to is worked out from what is in the header, rather too much than too little, because CSS can't ask how high something is and the page has no script.
- **The logo is a picture, a name or both.** With only a picture, the site's name is read aloud, or other words that somebody writes. The room for it is there before it comes, and it's fetched with the page.
- **On a short page the footer stands at the bottom of the window,** on the canvas too.

#### Around the content, the newest posts, and "page not found"

- **Three more parts:** `single` is around the content of a post, a page or another entry, `list` is the list of the newest posts, and `not_found` is where an address has nothing at it. *Not made:* search results, because the site has no search yet; a list for each type or category, because those have no address yet; and shared sections (Decision 22), which come after this.
- **The place where the content goes is an element, "The content".** Publishing a template without it says that visitors won't see what is written on each page. Such a template is left out while somebody builds a page, so that there's always a place to write.
- **A page is built inside its template,** which is faded around it. The title in the template follows what somebody writes as the title. When the page has a title of its own, that one counts, and the template leaves its own out, so there's always one heading of the first level.
- **A template is shown with something real from the site:** the newest entry that its rules are about. Without any, it's something made up that says so.
- **`list` is for the list of posts, wherever that is:** at `/`, or at `/post` when somebody chose a page as the front page. That page gets the template `single`, like any page (0017). So the dashboard calls this part "Newest posts", and no longer "Front page". *Why:* otherwise somebody could make a front page twice, and wonder why only one of them is seen.
- **Older posts** at `/?older=…` lead to `/post` when a page is the front page, unless that page has a content list with older ones of its own. Then the address is the page's.
- **The texts in these starts aren't examples.** "Read more" and "Nothing here" are right as they are.

#### Where a template is used

- **The rules are rows in a field of the template,** `where`, each with `does` (`show` or `hide`), `what` (`site`, `front`, `type`, `entry`, `not_found` or `language`) and `of`. So they're saved, published, undone in the history and translated along with the rest. Without any, a template is everywhere that one of its kind can be.
- **An entry before a type, a type before the whole site.** At the same level, "not on" counts before "on", as decided. "Page not found" is at the level of a type.
- **"The front page" is whatever is at `/`,** the chosen page or the newest posts, and never `/post` (0017). On a chosen page it comes after the line for just that page and before the one for all pages, because there is only one front page. The table on the page Templates has a line for "Newest posts" too, when they have an address of their own.
- **A language is a filter beside the others,** and no level of its own: "Posts" and "Norwegian" together mean Norwegian posts. *Why:* people read two lines as both. Of two templates that say as much, the one for just that language comes first.
- **An entry is named by its translation group,** so one line is for all of its languages.
- **When two still say as much, the one that was published last counts, and publishing says so before it happens.** *Differs from Decision 23,* where the editor asks which comes first: that would be an order to look after, much like the priority number that the decision left out.
- **No rule for a category yet,** because entries can't be put in one in the dashboard. A rule that a version doesn't know is left alone, and counts for nothing there.
- **The page Templates says it in plain words:** where each is used, where another one is seen instead and why, and a table of what visitors see on each kind of page, in each language where it differs.

#### Values that fill themselves in

- **A value is kept beside the setting, in the style,** as a pattern: `"from": {"text": "By {entry.author}"}`, and `from.text="By {entry.author}"` in the text form. The setting itself is what is shown when there's no value. *Why in the style:* every version keeps what it doesn't know there, so 0.4.0 shows the setting, and loses nothing.
- **The names:** `entry.title`, `entry.start`, `entry.date`, `entry.author`, `entry.picture`, `entry.link`, `site.name`, `site.home`, and `field.` with the name of a field. From 0.7.0 also a field in a group, and `row.` for a field in the row that is shown ([record 0015](0015-content-type-builder.md)). Texts take texts, dates, numbers and choices. Pictures take pictures, and links take links.
- **When one value in a pattern is missing, the whole pattern gives way to the setting.** Nobody reads "By " with nothing after it. When that is empty too, visitors get no element at all, and whoever builds sees that there's nothing to show.
- **An author whose name is an email address is left out.** That is what somebody has who never wrote a name.
- **Title, picture, date, author and beginning are ready to drag** where there's an entry to take them from. A button beside each setting does the same for the rest.

#### Content lists

- **A list is an element, and what is inside it is how one entry looks.** That is shown once for each. On the canvas only the first can be changed, and the others follow.
- **What it asks for:** a type; all of them, those by the same author, or the pages under this one; one field that has a value; the order, by date, title or the order of pages; how many, 50 at most; and a sentence for when there's nothing. With no sentence, the whole list is left out.
- **A section can hide when the list in it is empty.** It's a setting of the list, "Hide the section when the list is empty", and it's on in the two ready-made designs with a heading over the list. Then visitors get neither the heading nor the background, and also not the sentence for when there's nothing. It's the closest section around the list. With several such lists in one section, it goes when all of them are empty. Whoever builds still sees all of it, with a line that says why visitors don't. *Why a setting of the list, and not of the section:* the list is what knows, and a section with anything else in it has nothing to ask. *Why not always:* somebody may want "No courses right now" under the heading. A first-level heading in such a section doesn't count as the title of the page, since it can go. Added on 29 December 2026, after a site with one post showed "Read more" over nothing. The founder hasn't seen it yet.
- **It has only what every visitor can see,** whoever looks, so a page is the same for everyone and can be kept by any cache. The page that somebody is on is never in its own list.
- **Links to older ones** work for lists with the newest first, with `?older=` in the address as the front page always had. All such lists on a page go on together.
- **One question to the database for each different list,** and then one for the addresses, one for the authors, one for the pictures and one for the fields, however many entries there are. A test holds that.
- **A list inside a list shows nothing.** It would ask once for each entry.
- **Numbers can only be compared when they're whole,** because the databases don't agree about the others.

#### AI tools and templates

- **AI tools make templates with the tools they have,** in the same drafts, history and undo: `create_content` with the type `_template`, then `write_page` or `edit_content`. So there's nothing new to learn, and no more to read for those who only write. `get_site` says how templates work, and `get_design` has the ready ones, both only for whoever may work on them.
- **It takes a permission of its own,** "Work on templates", which is off from the start and only somebody who may change the design can give. *Why:* a template is on every page, so a mistake in one is a mistake on all of them. An owner who lets a tool write posts hasn't thought of that. Tools that are connected already don't get it.
- **Publishing one takes the same as publishing anything else:** the permission, the site's own switch, and the person's role.
- **A tool in the browser** may work on templates when the person who is signed in may, as with the rest (Decision 39a), and the page asks that person before one is published.

#### Beside the version before

- **0.4.0 beside 0.5.0** doesn't know the type, and shows the header that every site has from the start, for those seconds or after going back. Nothing is lost.
- **There's one migration,** a column for the new permission, which is off unless somebody says otherwise. 0.4.0 connects tools without knowing it, and they don't get it.

### Step 7: motion

Built for version 0.10.0 (Decision 36). Of the rest of step 7, custom code, the CSS and the fonts came with 0.10.0, as told below. **Chosen while building, and not yet seen by the founder.**

#### What there is

| Kind | What somebody chooses | Made with |
|---|---|---|
| When seen | fade, slide in from below, from the start or from the end, grow into place; and one after another | CSS, and one script of 837 bytes for the whole page |
| While scrolling | a picture that moves slower than the page; the element **Progress line** | CSS scroll-driven animations |
| Hover, focus and press | lift, color, or both | CSS transitions |
| Between pages, for the whole site | fade, or the picture of an entry that grows into its page | View Transitions |

- **Motion is part of the style of an element:** `"motion": {"seen": "from-below", "speed": "speed.slow"}`, and `motion="seen: from-below; speed: speed.slow"` in the text form. So the panel, the code view, the API and AI tools change it with the same action as the rest of a style, and it's kept, compared, undone and translated along with it. It's on every width. "Copy the look" takes it along, and a named style doesn't have it.
- **How much, how fast and how late are tokens of the design,** three steps of each: `strength`, `speed` and `delay`. So a site moves alike everywhere, and it's changed in one place. What is pointed at always uses the quick one, because an answer to a hand can't wait. AI tools choose among them, and don't change them.
- **Between pages is a choice for the whole site,** `pages.change` in the design. *Why:* it takes both pages, so one for a single page would mean nothing. It's off from the start.
- **The panel has a tab of its own, Motion,** which has only what makes sense for the element. A menu isn't lifted, and a spacer has nothing to show.

#### What always holds

- **Nobody who has asked for less motion gets any.** The CSS is inside that question, and the script ends at its first line. There's no setting that could turn it off. *Differs from the record,* which also allowed a short fade.
- **Only the script hides something, right before it waits for it,** and only what is below the window when the page opens. Without scripts, with one that fails, in a print and in a browser that can't do it, everything stands where it belongs. The largest thing on the first screen is never waited for.
- **Only place, size and transparency change.** The color of what somebody points at is a layer that is seen through more or less.
- **Nothing moves by itself for more than five seconds.** The longest that the tokens allow, with eight things after one another, is shorter, and a test holds that. So nothing here needs a pause button. Moving pictures have the one from before.
- **Right-to-left mirrors what comes from a side,** and the progress line.
- **The script is written into a page that needs it, and into no other.** The policy of the page names its fingerprint and is no looser than before.

#### Where somebody builds

- **Everything stands still until somebody presses Play,** which is in the panel and at the chosen element, or has just chosen something. *Why:* what moves away from under a hand can't be built with. The progress line stands at its place on the page.
- **Whoever has less motion on their own device is told so,** and that visitors see it.
- **The advice about contrast counts the color that something gets when somebody points at it.**

#### What differs, and what isn't there

- **The slow background is a slow picture.** A section couldn't have a picture as its background then. It can now, and that can be slow too: see below.
- **The progress line stands on the page itself,** never inside a section, a grid or a template's part of one. A description of an element can say so (`"alone": true`). *Why:* the line is about the whole window. The first try by hand put it in a cell of a grid.
- **The progress line needs a browser with scroll timelines.** They are new (Decision 43), and the Firefox of our tests has none. There the page is shown without the line. A script for it would run at every scroll, for something nice to have.
- **A slide from a side goes no further than the margin of the page,** so nothing ever makes the page wider.
- **Not built:** a timeline editor, motion that goes on by itself, motion for one width only, motion in a named style, and a different change between two certain pages.

#### Mended on the way

- **A title that is written before the builder is ready is saved.** The field can be written in from when the page is seen, and nobody heard it until the core was there. It stood on the screen, and the page said "Saved". So the builder looks once when it's ready.

#### Beside the version before

- **0.7.0 keeps what it doesn't know** in a style, in the design and among the elements, and shows pages without motion for those seconds or after going back. Nothing is lost when it writes in the same page. A test with the released 0.7.0 holds that. There's no migration.

### Step 7: what a company site looks like

Backgrounds, frames, numbers that count and slides that turn, so that a site that somebody has already can be made again here and look the same. **Chosen while building, and not yet seen by the founder.** The founder has decided one thing: the pause button of a carousel is there from the start, and can be turned off.

#### What there is

| What | Where | How it's made |
|---|---|---|
| Gradients, straight and round, in up to 6 layers with up to 8 colors each | sections, containers, buttons, and everything with a background | `gradient` in the style, and one line of CSS |
| A picture behind, whole or as a pattern | sections and containers | a real `<img>`, or `background` for a pattern |
| A color or gradient on top of it | the same | `overlay` |
| A video behind, from a second to a second | the same | the site's own as `<video>`, others in a frame that waits for a press |
| A radius for each corner, a frame with a gap, capitals, opacity, icons as points | what has a border, a text or a list | CSS |
| A width of its own, and out to the edge of the window | pictures | CSS |
| From above | everything that can come into view | as the other motions |
| **Counter** and **Carousel** | two new elements | CSS, and a script each |
| **Accordion** | an element, and one for each part of it | `<details>` and CSS |
| Exact values | wherever there are steps | the length as it was written |
| Where a tablet and a phone begin | the design of the site | the `@media` of everything |

- **All of it but the new elements is in the style of an element.** *Why:* every version keeps what it doesn't know there, and refuses a setting that it doesn't know. It's also what undo, copying a look, named styles, widths, the text form, the API and AI tools work with already, so none of them needed anything of its own.
- **An AI asks for what only a few elements have.** The tools in front of it in every conversation name the usual settings, and `list_elements` has the rest: everything about slides, accordions, counters, lists of entries and menus, and what is behind a section. *Why:* those tools would have been 6,500 characters longer for everybody. They are 52,900 now, with CSS and fonts.
- **The panel shows few things first.** How a pattern repeats is asked when it's a pattern, and from which second when there's a video. Exact places, single corners and the like are behind "More", which is open when something in it has been chosen.

#### Backgrounds

- **A gradient is written as `linear(120deg, #e8662a, color.accent/40% 80%)`** and `radial(60% 40% at 50% 0%, …)`, read into its parts, and written again as CSS from those. Nothing that somebody wrote gets into the page as it was. What is copied from CSS with the longer names is read too. The panel has fields for the two that most people want, "from one color to another" and "a soft glow", and a field for the text of any other.
- **A picture that fills the place is an `<img>`.** *Why not CSS:* a browser finds it early, takes a copy that fits the window, waits with one that is far down, and gets none that this width doesn't show. The first one on the page is fetched before others. A pattern is in the CSS, because nothing else repeats it.
- **From below:** the color, the gradient, the picture, the video, what is on top of those, and the words.
- **The slow picture from step 7** works for one behind a section too.
- **A named style can't have a picture, a video or an icon of the site's own.** They belong to a page, and a style goes along to other sites.

#### Videos behind

- **One from another website is fetched when a visitor presses "Show the video", and not before.** Until then nobody but the site itself is asked for anything, as with the element Video, and the picture is seen. *What it costs:* it doesn't play by itself, as such a background does elsewhere. That needs a video of the site's own.
- **One of the site's own belongs to a picture in the library,** which is what is seen until it plays. So there's always such a picture, the library needs no second kind of thing, and the trash, the 30 days, the backup and the space count both together. The builder makes the picture from the beginning of the video. *Why not a record of its own:* 0.8.0 can't read a list with a file of a kind that it doesn't know, and its library would have been empty after going back.
- **MP4 with H.264, AV1 or VP9,** 50 MB at most (`VIDEO_MAX_MEGABYTES`). It isn't made smaller, because a program that does that is larger than ours. HEVC is refused with the way to mend it, since some browsers can't play it. What a file says besides picture and sound is overwritten with zeros: the place, the names, and tracks with data that some cameras write.
- **It's silent, starts when it's seen, stops when it isn't, and never plays for whoever wants less motion.** A button stops it. That button can't be turned off, since the founder's decision was about the carousel.

#### Pictures and details

- **Out to the edge** takes the half of the section that it's in, in a grid with two columns, and is cut to the height of what is beside it. On a phone it's as wide as the window. Where a tablet has one column, somebody chooses "Stays in its place" for that width. *Not solved:* it doesn't follow a grid whose columns aren't halves.
- **What hangs over the edge of a section is seen,** down over the next one or up over the one before, also when that has a picture behind. *Not solved:* what hangs down over a section that has a picture or a video itself is under that.
- **A frame is an outline,** so it takes no room by itself. A margin as large as the frame is added on the sides where nobody has chosen one.
- **More colors and corners of one's own** are tokens as before, and the design has a field to add them now.
- **A drawing had a light square behind it on dark sections.** It was a rule from the first pictures, for black drawings on a dark page. It's gone. A black drawing on a dark page is hard to see now, and the site can choose what is behind it.

#### Counter

- **The number on the page is the final one, always.** The script draws the counting over it, as generated content that nobody hears, and the width of the final number is kept. So search engines, screen readers, a print and a browser without scripts have the right number, and nothing jumps.
- **It's written as the language of the page writes numbers,** by the core, with a table of its own. The browser would have to be asked otherwise, and the server has none.
- **Four seconds at most,** so nothing goes on for longer than five.

#### Carousel

- **Everything inside is a slide.** It's a flex row that can be scrolled, and the script takes over from there. So without scripts nothing is lost.
- **Each slide says by itself where it is,** as a number of places from its own. Nothing is measured but the width of one slide while somebody drags. Copies are made only for an endless one, only as many as are needed, and they are `inert`.
- **It turns by itself only when it's seen, not pointed at, not used with the keyboard, not held and not stopped,** and the page is in front. These are reasons that come and go, and the clock runs when there's none. After a dot or an arrow it's stopped until somebody presses the button, and after a drag it goes on.
- **The pause button is there from the start when it turns by itself, and can be turned off,** which the founder decided. The panel says what that costs: WCAG 2.2.2 asks for such a button.
- **With less motion** it never turns by itself, and a press changes slides at once.
- **On the canvas it's the row without the script.**

#### Accordion

- **It's what every browser has for this,** `<details>` and `<summary>`, with a real heading in it. So it works without a script, with the keyboard and for screen readers, and the search of the browser opens the part with what it found. "One at a time" is the `name` of those.
- **Two elements,** because each part can have anything in it. The level of the headings, the icon and how it opens are said once, for all of them. The advice on headings counts them.
- **Where somebody builds, every part is open,** and can't be closed. A key or a press there belongs to the text.
- **The ready section "Questions" is as it was,** and "Questions that open" is a new one beside it.

#### Exact values

- **A length of one's own was there already** behind the steps of the design. Now line heights and weights have steps too, with one's own behind them, and a line can be as high as `24px` as well as `1.45`. A picture can have a height, for logos in a row. All of it is in the same place in the style as the steps are, so there's one way to store a look.
- **A heading and a text can have a width of their own,** as a container could before. Where a line breaks depends on it.
- **An AI tool can write an exact length,** which it couldn't before (Decision 38). *Why:* somebody who asks it to make a page look like another one needs 61 px, not the nearest step. It's told to use steps otherwise. **Colors still have to be those of the design,** because they are for light and dark.

#### Where a tablet and a phone begin

- **Two numbers in the design,** `screen.tablet` and `screen.phone`: a window is that *below* them. They are 1024 and 768 from the start, as before, and nothing changes for a site that has said nothing. A site that counts 1024 pixels itself as a tablet says 1025.
- **One source.** The styles, the CSS of our own elements and of plugins, the menu, pictures behind and beside, which file of a picture is fetched, the room under a header, the widths of the canvas and what the API says of them all ask the same place. In the CSS of an element, `1024px` and `768px` in a `@media` stand for the two, and are changed when the page is written. *Why not variables:* CSS has none in `@media`.
- **There are still two.** More of them would make every choice in the panel a longer one. Whoever needs a third writes it in CSS.
- **0.8.0 keeps the numbers** and changes at 1024 and 768 while it runs.

#### What a page pays

A page that uses none of them gets no byte of them, and a test holds each to a limit. Measured beside 0.8.0, three plain pages are 51 bytes smaller, because the rule for drawings is gone. This is what the first one on a page adds, in bytes before the page is packed for its way, beside the same page without it. Pictures and videos themselves aren't counted.

| | Bytes |
|---|---|
| A gradient | 86 |
| A frame | 188 |
| Icons as the points of a list | 490 |
| A picture behind | 884 |
| A picture out to the edge | 968 |
| A number that counts | 1,458 |
| An accordion with one part | 1,919 |
| A video from another website behind | 4,309 |
| A carousel that turns by itself | 9,698 |

#### Advice

- **Contrast is counted for every color of a gradient,** the worst one counts, and what is half seen through is counted on top of what is under it. With a picture or a video that nothing hides, the advice says that it can't know, and nothing about contrast.

#### Beside the version before

- **0.8.0 keeps all of it** and shows the pages without: the colors under a picture, no counter, and the slides under each other. Nothing is lost when it writes in the same page. When it gives a picture another file, the video of the picture is gone, and the picture stays.
- **There's no migration.** A picture has its video in `fields`, which earlier versions keep and never look at.

#### What isn't there

- **A header that becomes less see-through while somebody scrolls,** and gradients in words.
- **A contact form and a map** are asked for apart.
### Step 7: CSS and fonts of one's own

Built for version 0.10.0 (Decisions 40 and 42). Custom HTML, embed code and scripts aren't. **Chosen while building, and not yet seen by the founder.**

#### CSS

| For | Where it's kept | What it can reach | At most |
|---|---|---|---|
| One element | the word `css` in its style | itself and what is in it | 16 KB |
| One page or template | the element `core/css`, right on the page | the page that it's on | 64 KB |
| The whole site | `css` in the design | every page | 128 KB |

- **It's kept where the rest of the look is kept.** So drafts, undo, versions, publishing, the text form, templates, copying, translations and backups have it without anything of their own. In the text form it's `css="…"` on an element, and `<css>…</css>` for the page.
- **`cssparser` reads it,** version 0.38, the parser of Firefox (MPL-2.0, as is its own `dtoa-short`; our licence stays as it is). *Why not `lightningcss`:* it knows each property and value by name, so what is newer than it is would be lost or refused, and it's several times larger, in the browser too. We need to know where things are, not what they mean.
- **What a page gets is written again from what was read,** never a piece of the text. So nothing can mean one thing to us and another to a browser. Brackets, strings and `</` can't end anything that they're in.
- **The text is stored as it was written, and read again each time a page is made.** So a rule here that becomes stricter also counts for what is stored. What can't be read then isn't on the page, and the text isn't lost.
- **CSS of an element can't leave it.** Each selector is followed step by step from the element. `:has`, `:is`, nesting, media and container queries, `@supports` and `@keyframes` work. The names of animations get the name of the element. What would reach a neighbour, a parent or the page, such as `& + p` and `body:has(&)`, is refused and says why. `body { … }` by itself means one inside the element, and there's none.
- **Nobody else is asked for anything.** No `@import` and no `@font-face`, and `url()` takes a picture of the site (`picture:` and its id), a file under `/media/` or a `#part` of the page. That also ends the known way to read a page with CSS: a selector that matches a value can't tell anybody. A custom property can't carry an address either, and the policy of the page still allows only the site itself.
- **A picture is known by its id,** so it survives another address, another site and a new file. It counts as used: the library says where, and in a backup it comes along. One that is gone leaves nothing there.
- **It lies over everything else of the site,** in layers of its own: first that of the site, then of the page, then of the element. So nobody needs `!important` to win over our own CSS.
- **`class` gives an element names of one's own.** Anybody who can edit may do that, because a name does nothing by itself. Ours begin with letters that are kept for us.
- **What is wrong is told in plain words, with the line and the character,** in English and Norwegian, from the core: in the builder, in the API and to AI tools.
- **What moves for everybody is a hint, not a refusal:** CSS that moves something without asking for `prefers-reduced-motion`.

#### Who may

- **`write_css` for elements and pages, `change_site_css` for the whole site, `add_font` and `delete_font`.** All four take the right to change the theme, which administrators have. The core checks each, whoever asks.
- **Somebody without it can still edit a page that has CSS:** move, copy and delete it, and bring back an earlier version of the same page. What is refused is CSS that the page has never had. In the builder, CSS in something that is pasted is left out, and that is said.
- **An AI tool needs a permission of its own, "Write CSS",** which is off, and which only an administrator can give. For the whole site it must also be allowed to publish, on a site where AI tools may, because the design has no draft. It can bring a font with the right to send files, and never delete one.

#### Fonts

- **WOFF2, WOFF, TTF and OTF come in, and WOFF2 goes out.** A file is read with `read-fonts` and written anew with only the tables that a browser needs, so nothing of what somebody sent is served as it was. Collections, Type 1 and what is broken are refused, each with its own words. At most 10 MB a file, 40 files in a family, 20 families and 100 MB in all.
- **What the file says counts:** the family, how bold, italic, and the axes of a variable one. Files of one family come together, and one for the same words takes the place of the one before, unless that has other letters.
- **Each family is a token, `font.` and its short name.** So it can be chosen wherever a font is chosen, it's a variable in CSS, and its real name works there too.
- **No jump when it arrives.** Each family has a stand-in, made of a font that visitors have, with the measures of the real one (`size-adjust`, `ascent-override` and the others), and `font-display: swap`. The file of the text is asked for at the beginning of the page, and that of headings where there are any.
- **A page only says what it needs:** the rules of the families that its design, its elements and its CSS name.
- **The address has the fingerprint of the file,** `/fonts/{key}/{hash}.woff2`, and is kept for a year.
- **They are part of the design,** and their files lie with those of the pictures. So a backup has both, going back to an earlier version keeps both, and a file that no design has is cleaned up after a day. A font is on the site as soon as it's brought: nothing looks different before somebody chooses it.
- **Deleting one says first where it's used,** and those places get the usual font.

#### Where somebody builds

- **One place to write in, beside the page,** with "What is chosen", "This page" and "The whole site". It's the field of the code view, with its line numbers, colors and keys. No new dependency. It offers the properties that the browser knows, and the site's tokens and fonts as variables.
- **Half-written CSS waits, for each of the three by itself,** as half-written code does. The page stays as it was, and "Saved" isn't said.
- **The CSS of the site is tried out like the rest of the design,** and is on the site when somebody says so. Undo there goes through what was written there, and never touches the page.
- **The site's CSS comes to the frame as a message,** and isn't in the page of the frame. *Why:* it would have stayed there after somebody took it away.
- **Our own outlines and tools stay where they are, whatever is written about them.** They are in a shadow root of their own at the top, with every property set again. An administrator can still write a page that nobody can see, or draw something over all of it. The frame reaches nothing around it, so the tree, the panel and the CSS are there to mend that.

#### What differs, and what isn't there

- **The design has no versions yet,** so the CSS of the site has only undo, and the toast that takes the last change back.
- **Not built:** fewer letters in a font than its file has, fonts from a supplier's address in the builder, CSS for one width only as a field (a media query does it), and a check of whether a browser knows a property.

#### Beside the version before

- **0.8.0 keeps `css`, `class`, `core/css` and the fonts,** and shows the page without them for those seconds or after going back. Nothing is lost when it writes in the same page or design.
- **There's one migration,** a column for the permission of AI tools, which is off unless somebody says otherwise.

### More settings for an element that is on a page

Built for version 0.11.0. **Chosen while building, and not yet seen by the founder.**

- **A setting says which version of its element it came in,** with `since`, and the element's `version` is raised. The folder, the template and the class stay. *Why not a new folder:* the counter on a page would have to be thrown away and made again to get a pace, and everybody would have the same element twice in the program.
- **An element on a page has the lowest version that has everything it says.** So a page that doesn't use the new settings is stored as before, and an older version of Componentor reads it. A new setting that is at its usual value isn't stored, and doesn't count.
- **A setting that came later can't be required,** and without it the element must look as it did.
- **A new folder is still what it takes** to remove or change a setting, or to change a style.
- **Plugins have it too,** from 0.11.0 on.
- **The first that have it:** the counter (a number to start from, a pace, and the mark between the thousands), the question of the forms plugin (a hint in the field) and its dropdown (begins with its first choice).

### Maps, and a film that plays by itself

Built for version 0.11.0. **Chosen while building, and not yet seen by the founder.**

- **A map is an element of its own,** from OpenStreetMap or Google Maps, in a frame from them. *Why not our own map:* it needs a server of map pictures, or a key from somebody. Neither of these two needs a key.
- **OpenStreetMap takes coordinates only,** and Google an address too. *Why:* the frame of OpenStreetMap can't look up an address, and the site asks no other service on its own. Until there are coordinates, the address is shown with a link to the map.
- **Nothing is fetched before a visitor presses,** unless whoever builds the page chooses "At once". *Why:* the other website can see who the visitor is. The panel says so, and that the privacy policy should.
- **A video from another website behind a section** can play by itself (`backPlays`), with the same choice and the same warning. A visitor who has asked for less motion gets the button. Everybody can pause it, unless the next point is chosen.
- **The button that stops a video can be left out** (`backPause`), for both kinds of video, as in a carousel. The founder asked for it on 2 January 2027. The panel says what it costs: some visitors can't stop what moves, which WCAG 2.2.2 asks for when it lasts more than five seconds. Whoever has asked for less motion always gets the button.

#### Beside the version before

- **0.10.0 keeps what it doesn't know,** and shows the page without the map, and an element with new settings is left out, for those seconds or after going back. A film behind a section waits for the button there.
- **There's no migration.**

### What the next steps need to know

- **The core in the browser uses the built-in elements only.** When packs exist, the editor must get the same set as the page was made with, and say so when the server has another.
- **When packs from others come,** their CSS needs a real parser. `css.rs` refuses what we would never write, and that's enough only for our own.
- **The migrations of 0.3.0 are written down** in `released/0.3.0.sha256`, and never change once it's out. Ours belong to 0.4.0.

### Beside the version before

Versions change while the site runs ([record 0012](0012-updates.md), Decision 30), so 0.3.0 and 0.4.0 answer from one database for some seconds. **Ours, approved on 28 December 2026.**

- **There's one migration, the table `saves`.** 0.3.0 can go on writing while it runs and after it, because it's a new table that 0.3.0 never asks for. It writes no rows that exist. So it has no mark, and the site doesn't stop for it.
- **What 0.3.0 does with a built page:** it reads it, keeps everything in it, and shows visitors the words and pictures without the layout, for those seconds or after going back. It can't change the settings of elements that it doesn't know.
- **A window from before the change** saves as an API client does, with its version and nothing else, and is told what it writes over as in 0.3.0. What it kept in the browser is read by 0.4.0.
- **Words kept in the browser have a new name in 0.4.0,** `componentor kept …`. The editor of 0.3.0 can't read the new form, and an entry with such words wouldn't open in it. So it never sees them: after going back, they wait in the browser until 0.4.0 or later runs again.
- **The price:** an entry that 0.3.0 deletes for good in those seconds leaves its row in `saves`. Nobody can read it through the site.
