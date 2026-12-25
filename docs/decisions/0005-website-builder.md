# 0005: The website builder and themes

- **Status:** Approved by the founder on 2026-12-22, with the four answers at the end. Nothing is built yet.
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
    | `template.html` | the HTML, with simple `if`, `each` and value placeholders |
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
    - **An exception:** if a plugin that runs only on the server changes an element's output (0001/D58), the editor asks the server for that element.
16. **A missing element never destroys anything.** If a pack is removed or a version is too new:
    - its data stays on the page, untouched
    - visitors still see the elements inside it, and nothing else in its place
    - the editor shows a box with its name and a button to install it
    - removing a pack first shows which pages use it.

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
    | `get_page` | the outline first, details on request |
    | `edit_page` | a list of actions, all or nothing; can be tried without saving |
    | `check_page` | errors and advice |
    | `preview_page` | a private link, and a picture where possible |
    | `publish_page` | separate permission |

    *Alternative:* letting the AI send HTML. The result can't be edited properly in the panel.
38. **Keeping AI from making broken or ugly pages:**
    - **Broken is refused.** Every action is checked. The error says what is allowed, so the AI can correct itself, as MCP recommends (verified, version 2026-07-28).
    - **Good building blocks:** ready-made sections, tokens and named styles. AI tools get only tokens, not free values, unless the site owner allows more.
    - **A design check** looks for overflow, low contrast, too many text sizes, uneven spacing, missing image texts and tiny buttons, at all three widths. Problems go back to the AI first.
    - Rules catch what is broken, not what is dull. Taste still needs a person.
    - Text on a page is never an instruction (0004, Decision 14).
39. **Preview before publishing:** AI changes stay in the draft, with changed elements marked. A person can keep some and undo others. AI can publish only if the site owner allows it (question 1).
    - The preview link lasts 15 minutes (0001/D56).
    - **Pictures** come from the open editor or a browser on the server. Without either, the AI gets only the check results. **Unverified:** that the editor can make good pictures in all browsers.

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

42. **A theme is a folder** (0001/D68): `theme.json`, tokens, named styles, templates, example pages, images, fonts and `languages/`. It lists the element packs it needs.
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

44. **Later:** live co-editing in the same text, popups, mega menus, a timeline for motion, extra breakpoints, formulas, showing elements by visitor or time, A/B tests, making new elements without code, and import from design programs.

---

## Testing

45. **What must be proven:**
    - **Property tests:** any series of actions followed by undo gives the same page. Any tree survives saving and loading. Format steps work both ways. Two people's actions end the same on every copy.
    - **On all four databases:** drafts, publishing, template rules, and pages at the size limit.
    - **In three browsers:** dragging, touch, keyboard, right-to-left, reduced motion, and no JavaScript.
    - **Accessibility:** automatic checks, and a person with a screen reader before release.
    - **Attacks:** scripts in fields and pasted content, CSS that leaks data, hostile elements, and an AI beyond its permissions.
    - **AI:** a fixed set of requests per release, judged by people.

## Build steps

1. **Two tests first:** dragging into the isolated frame, and size and speed of the renderer in the browser. If one fails, Decision 15 or 26 changes.
2. **Page format, actions, checks and `drafts`.** The IDs and `drafts` should come already in piece 2, because translation and the ordinary editor need them.
3. **Element format, renderer, styles and the first basic elements.** The guides are drafted here (0001/D81).
4. **The editor:** canvas, panel, structure, undo, autosave, phone.
5. **AI tools** for the same actions.
6. **Templates, content lists and dynamic values.**
7. **Motion, the remaining elements, and custom code.**
8. **Themes:** export, activation, and our first ones.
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
