# 0001: Foundation

- **Status:** Accepted (approved by the founder on 2026-12-21). Every decision is approved, including Decisions 49–58. Decisions 60–85 are the founder's. Their details are approved too, except those of Decision 85, which are new.
- **Date:** 2026-12-21
- **Scope:** Piece 1 of the build order: what Componentor is, its architecture, the build targets, and the rules every later piece follows.

Every decision below was agreed in the founding conversation. Items marked **Proposed** are recommendations that haven't been confirmed yet. Items marked **Approved** were Proposed at first and the founder has since approved them.

Decision numbers are stable, so later references stay valid. Decisions added after the first draft (43 onwards) sit in the section they belong to, out of numeric order. Decisions 3, 5, 9, 14, 32, 34, 35, 36, 37, 38, 39, 41, 48 and the build order were later revised by the founder; the current wording replaces the original.

---

## Context

The systems that run most websites today have two structural weaknesses:

- **Plugin security.** Plugins run arbitrary code with full database access.
- **No AI-native interface.** There is no built-in way for an AI tool to operate the site.

Componentor aims to be the new standard: a CMS built for AI from the start, familiar from the first minute, safe by construction, and able to run anywhere. It's open source and self-hostable. The hosted service on componentor.com earns money mainly through the plugin marketplace.

**Constraints set by the founder:**
- Built from scratch, one piece at a time. No code, UI or accounts are reused from the founder's earlier projects.
- Everything in Rust, and buildable for WebAssembly so it can also run in the browser.

---

## Decisions

### Product

1. **Name:** the product is **Componentor**. *Why:* the domain, the GitHub org and the npm org are already owned.
73. **Position:** Componentor is the new standard CMS, built for AI. Everywhere else than in the two exceptions, it's described by what it does, never by comparing it with another product. *Why:* the founder decided this.
    - **A migration guide** for people moving from a named system. It's written together with the importer, so that it describes something that works.
    - **A comparison page** on componentor.com (the founder's idea, for people searching for an alternative). *Approved:* it's published when the website builder and plugins work. It compares only what exists on both sides, links to a source for each claim about the other product, shows the date it was checked, and says where the other product is the better choice.
2. **License:** MIT for everything (core, SDK, apps). *Why:* the founder's choice, for maximum adoption. The protection comes from the trademark, the marketplace and the quality of hosting, not from the license.
3. **Familiarity:** the concepts and the admin UI should feel familiar to anyone who has run a website.
   - **Admin layout:**
     - a top admin bar
     - a left sidebar with Dashboard, Analytics (Decision 78), Posts, Media, Pages, Menus, Themes, Plugins, Users, Tools and Settings
     - under Tools: Jobs and Event log (Decision 79)
     - Menus and Themes are pages of their own, and there is no Comments page, because Componentor has no comments (Decision 72)
   - **Plugin hooks:** plugins use the familiar "actions" and "filters" vocabulary.

   *Why:* moving to Componentor should feel like coming home.
4. **Design:** clearly better than today's systems, and mobile-first.
   - The admin is fully usable on phones, and every action has a touch-friendly path.
   - Sites are responsive by default, and the builder edits per breakpoint.
   - A small design language of our own (tokens and components) comes before any admin screen.

   *Why:* design quality is a key way to stand out.
60. **Motion:** the interface feels smooth. Transitions and motion effects are a standard part of the design, used wherever they add something. *Why:* the founder decided this; it is a large part of what makes an interface feel good.
    - **Details (Approved):**
      - Motion has a job: showing where something came from, what changed, or that an action worked. It never makes people wait.
      - Durations and easings are design tokens, shared by every platform like the others (Decision 17).
      - On the web it uses platform features only, such as CSS transitions, the Web Animations API and View Transitions (Decision 46).
      - It respects the system's reduced-motion setting, and must run smoothly on an ordinary phone.
61. **SVG icons:** every icon is an SVG, never an emoji, an icon font or a bitmap. Componentor ships a broad icon set for the admin menu and the rest of the interface. The whole set is drawn from scratch, to a high standard, with no third-party icons. *Why:* the founder decided this; SVGs stay sharp at every size and follow the theme's colors.
    - **Details (Approved):**
      - Every icon has a stable name and follows one style: the same grid, stroke and use of the current text color.
      - Plugins and element packs pick icons from the set by name, for example for their admin menu pages, or supply their own SVG. Supplied SVGs are sanitized, because an SVG can contain scripts.
      - The icon picker shows the drawn icons and can be searched.
      - The same set is exported for the native apps.
5. **Built from scratch:** nothing is reused from earlier projects, with one exception (`@componentor/fs`, Decision 65), and every piece is built carefully, one at a time. Each piece follows the same steps:
   1. A decision record.
   2. The interface first.
   3. The implementation, with tests.
   4. A security review.
   5. Deployment to beta.

   *Why:* the founder requires it, and it keeps quality and ownership clear.
6. **SEO and AI optimization by default:**
   - Public pages are served as prerendered HTML.
   - Sites include structured data for search engines (schema.org), sitemaps and an `llms.txt` file for AI crawlers.
   - URLs are clean.
   - Core Web Vitals (Google's page-speed scores) are a hard target.

   *Why:* sites should be easy to find by default.

### Architecture

7. **Server framework:** Laravel for Rust is the base of the server. It's the official Laravel project, built on Axum and Tokio, MIT-licensed and in beta. It provides:
   - routing
   - sign-in, including Google and GitHub
   - database access for PostgreSQL, MySQL and SQLite
   - migrations
   - background jobs
   - mail
   - S3-compatible file storage
   - live updates over WebSockets

   *Why:* the founder's choice, and it covers most of the server plumbing we would otherwise build ourselves.
8. **Beta risk:** Laravel for Rust is pinned to an exact version and wrapped behind our own thin layers, so a breaking change touches one place. *Why:* versions before 1.0 may change APIs and configuration.
9. **Laravel for Rust in WebAssembly:** Laravel for Rust itself must also compile to WebAssembly, as both `wasm32` and `wasm64` (Decision 64). *Why:* the founder requires every target to run on the same stack.

   **Spike S-001 outcome.** The spike looked at `wasm32` only, before `wasm64` and `@componentor/fs` were decided:
   - **Today:** Laravel for Rust 0.4.0 doesn't build for `wasm32`. `wasm64` hasn't been tried; the same blockers are expected there, and some dependencies may need more work.
   - **Feasibility:** `wasm32` can be made to work. The first browser proof covers routing, sessions, one model query on SQLite stored in OPFS, and one media file saved through `@componentor/fs` (Decision 65). The spike estimated 2–4 focused weeks, without the media file or `wasm64`. That estimate is unverified.

   | Blocker | Fix route |
   |---|---|
   | Tokio features that are always on (`net`, `process`, `rt-multi-thread`, `signal`, `fs`), which pull in `mio` | Make the features depend on the target |
   | Axum default features, which include the hyper server | Turn the defaults off in WebAssembly builds. `Application::into_router()` is a plain `axum::Router` (a tower Service), so a Service Worker can call it directly. |
   | The SQLite driver (`rusqlite` with bundled C code, plus a `std::thread` worker per connection) | A new browser SQLite (OPFS) driver variant, single-threaded. See Decisions 20 and 65. |
   | `aws-lc-sys`, pulled in through rustls → reqwest | Use reqwest's fetch backend in WebAssembly builds |
   | `getrandom` | Its `wasm_js` backend, set by configuration |
   | Terminal and file-logging crates (`crossterm`, `errno`/`io-extras`, `tracing-appender`) | Keep them out of WebAssembly builds |
   | Expected after these (taken from precedent, not yet hit): `SystemTime`/`Instant` panics, Tokio timers, `Send` bounds on futures, `inventory` registration | Gated replacements (`web-time`, browser timers) |

   - **Precedent:** upstream issue #708 shows a community fork of 0.1.5 serving routes, sessions, CSRF, validation and views on Cloudflare Workers. It took about 780 changed lines across 14 crates. Upstream closed that issue, and the related wasm PRs (#766, #769, #803, #809, #812), without merging them.

   **Decided route: no fork. Vendor the framework in this repo.**
   - `laravel/rust-framework` lives under `vendor/laravel-rust` as a squashed git subtree.
   - It's kept current with `git subtree pull`.
   - Our wasm changes are made there in place. Each is gated behind `cfg(target_family = "wasm")`, so native behavior is unchanged.
   - Every change is listed in `vendor/laravel-rust/COMPONENTOR_PATCHES.md`.
   - Once the app builds for `wasm32` and `wasm64`, CI builds both on every change, so the patches can't drift silently.
10. **Portable core:** `componentor-core` is pure Rust and compiles for every target. It holds:
    - the content model: post types, fields, taxonomies, revisions and menus
    - permission logic
    - validation
    - rendering
    - sync

    *Why:* one core, so the browser, desktop, mobile and server can never drift apart.
11. **Ports:** the core never touches the outside world directly. It reaches it through small interfaces called ports, and each platform supplies an adapter for each one:
    - **Storage:** the database
    - **Files:** media
    - **Time:** the clock
    - **Randomness**
    - **Crypto**
    - **HTTP:** outgoing network calls

    *Why:* this is what keeps one core running on every platform.
43. **Hooks:**
    - **Actions:** Laravel events (`#[derive(Event)]`, `#[listener]`) serve as actions.
    - **Filters and priorities:** a small hooks registry of our own adds both. A filter passes a value through a chain of handlers, and each handler can change it. Laravel listeners return nothing, and the docs mention no listener priorities.

    *Why:* the familiar actions/filters vocabulary from Decision 3 needs both.
12. **Crate layout (Approved):**

    | Crate | Role |
    |---|---|
    | `componentor-core` | Portable domain: content, schemas, permissions, rendering, sync |
    | `componentor-server` | A Laravel for Rust app. Handles HTTP, authentication, background jobs, mail, the MCP endpoints and the plugin host. Builds the core in. |
    | `componentor-control-plane` | The componentor.com service: accounts, organizations, billing, marketplace, site creation, the capacity gate |
    | `componentor-plugin-host` | The WebAssembly plugin runtime: Wasmtime on native targets, the browser's own WebAssembly engine in the browser |
    | `componentor-plugin-sdk` | What plugin authors build against |
    | `componentor-platform-browser` | Browser adapters: a Service Worker as the HTTP layer, files through `@componentor/fs`, SQLite in OPFS (the browser's private file storage), the browser's own crypto |
    | `componentor-platform-desktop` | The Tauri app shell |
    | `componentor-platform-ios` / `-android` | UniFFI bindings to Swift and Kotlin |

### Targets

13. **Server:** native binary, with PostgreSQL, MySQL or SQLite.
14. **Browser:** WebAssembly (`wasm32` and `wasm64`, Decision 64), with SQLite stored in OPFS and media files stored through `@componentor/fs` (Decision 65).
    - **Version 1:** a full, local try-it instance with no signup, exportable.
    - **Sync** to a server is designed into the data model from piece 2, and ships later.

    *Why:* the best possible first impression, at zero server cost.
64. **Both `wasm32` and `wasm64` for the browser:** the browser build ships in both versions. *Why:* the founder decided this. `wasm32` can address at most 4 GB of memory; `wasm64` goes beyond that, for very large sites and heavy work such as big imports.
    - **Details (Approved):**
      - `wasm32` is the default, because it runs in more browsers and is usually faster. The page picks `wasm64` only when the browser supports it and the work needs it. Both read and write the same data.
      - Browser support for `wasm64` starts at Chrome 133, Firefox 134 and Safari 27.3 (MDN compatibility data, 2026-12).
      - Rust has no ready-made standard library for `wasm64` yet (a "tier 3" target), so that build alone uses a pinned nightly compiler. Everything else stays on stable.
      - Wherever these records say `wasm32` for the browser, the same rule applies to `wasm64`. Platform checks in code use `target_family = "wasm"`, never `target_arch = "wasm32"`.
    - **Today:** the core builds and runs as both. Laravel for Rust builds as neither yet (Decision 9).
65. **Browser files use `@componentor/fs`:** our own open-source library (MIT) for files in OPFS is the base of the browser's Files port. *Why:* the founder decided this; it already solves sharing one file system between tabs in Chrome, Firefox and Safari. It is an exception to Decision 5.
    - **Details (Approved):**
      - **Media and other files:** its promise API, in `vfs` mode. That needs no special headers.
      - **The database:** SQLite needs synchronous file access, in a worker. A test decides between running SQLite on `@componentor/fs` and SQLite's own OPFS storage. It compares speed, several tabs at once, and whether data survives a tab being killed in the middle of a write. Every write that must last is flushed explicitly.
      - **Synchronous calls need a cross-origin isolated page,** which restricts embedded content from other sites and sign-in windows. Only the pages that need it get those headers, never the public site.
      - **Service workers:** the browser build has its own for answering requests, and the library has one for connecting tabs. They must be shown to work side by side.
      - The version is pinned, and its files are served by us. It is JavaScript, so it stays behind the port in the browser adapter; the core and the other platforms never see it.
15. **Desktop:** a Tauri app that runs a full local Componentor server, plugins included, with offline editing and sync. *Why:* Tauri is native Rust.
16. **iOS and Android:** fully native apps, built with SwiftUI on iOS and Jetpack Compose on Android. They call the Rust core through UniFFI bindings.
    - The admin is schema-driven, so the native apps render post types, field groups and settings with native components.
    - A web view is the fallback only for truly custom plugin screens.

    *Why:* the founder chose fully native apps.
17. **Shared design tokens:** colors, spacing, type and radius are defined once and generated for CSS, Swift and Kotlin. *Why:* one design language on every platform.

### Data

18. **Three databases:** PostgreSQL, MySQL and SQLite are all supported on the server. Client builds use SQLite. *Why:* the founder requires it, and it covers every hosting situation.
19. **Hard merge rule:** a change merges only if every test passes on **all three databases**. No feature may exist on only one of them. Where they really differ (full-text search, for example), the core gets its own port. *Why:* the founder's decision. A database that isn't tested constantly will break.
20. **One schema source (Approved; the browser driver it depends on is still to be built):**
    - Laravel migrations are the single source of the database schema.
    - A build step applies them to SQLite and ships the resulting schema snapshot with client builds.

    *Why:* one schema definition, never two copies drifting apart.

    **What S-001 found:**
    - **The database layer is Laravel's own crate,** `laravel-rust-database`, on `rusqlite`, `tokio-postgres` and `mysql_async`.
    - **Its drivers are a fixed set** (the internal `DriverConn` enum), so a browser SQLite (OPFS) driver variant has to be added inside the vendored crate itself.
21. **Typed post types, not key-value meta:** post types declare typed fields, and values are validated when saved. There is no untyped key-value table. A field marked as searchable gets a real database index on all three databases. *Why:* untyped key-value data is slow and gets messy.
22. **Custom fields and custom post types are built in, with one schema system.** Post types and field groups can be written in code by plugins and themes, or built in the admin with no code. Both produce the same schema.

    | Area | What's included |
    |---|---|
    | Field types | text, rich text, number, date, select, true/false, image, gallery, file, link, color, relations (to posts, terms or users), groups, repeaters, flexible content |
    | Location rules | post types, pages and templates, taxonomy terms, users, menu items, options pages, builder elements |
    | Behavior | conditional logic, validation, defaults, help text |
    | Options pages | global settings screens, built the same way |
    | JSON sync | every schema exports to versioned JSON files for git and staging-to-production moves |
    | Managed migrations | renames and type changes are migrations with a preview and rollback, and never orphan data |
    | AI | AI can create post types and field groups through MCP |
    | Builder | fields can be bound to builder elements |

    *Why:* almost every serious site needs custom fields, and building them into the core makes them first-class.
23. **Content basics:** taxonomies (categories, tags, custom ones), revisions and statuses. *Why:* site owners expect them.
24. **Menus:** a menu is a tree of items, and each item links to a post, a term, an archive or a custom URL.
    - **Locations:** themes declare menu locations, and a menu is assigned to each.
    - **Responsive rendering:** set per location, for example a bar on desktop and a drawer on mobile.
    - **Editing:** drag and drop with a visible drag ghost on desktop; move, indent and outdent controls on touch screens.

    *Why:* familiar, but works properly on mobile.
25. **Portable export:** "download your data" always produces one portable SQLite file, whichever database the site runs on. It can be imported into any of the three. *Why:* leaving and self-hosting must be easy.

72. **No comments.** Componentor has no comment system: no table, no admin screen, no import and no plugin of ours. *Why:* the founder decided this.
    - **Others may build it:** anyone can make a comments plugin with the ordinary plugin tools: its own tables, admin page and builder elements. The core has nothing special for it.
    - An import report says how many comments were left out, so nobody loses them without knowing.

### Languages

74. **Translation is a first-class part of the core.** Everything can be translated by hand, by AI, or by AI and then checked by a person. *Why:* the founder decided this.
    - **Details (Approved):**
      - **What can be translated:** posts, pages and every custom post type, categories and tags, menus, media texts, site settings, SEO texts, builder pages and templates, and the texts of themes and plugins. The admin itself is translated too.
      - **One entry per language, linked together.** Each language version of a page has its own address, status and history, so the Norwegian page can be live while the German one is a draft. Fields marked "same in every language", such as a price, are kept in step automatically.
        - *Alternative:* all languages inside one entry. It's simpler to store, but every language would share one status, one address and one history, and each language would make the entry bigger.
      - **AI translation** goes through the same API and history as every other change, so it can be undone. The AI gets the whole page as context, the site's word list (names and terms that must be translated one way, or not at all) and the chosen tone. By default the result is a draft that a person approves. The site owner can choose to publish directly.
      - **Out-of-date translations are found automatically.** When the original changes, its translations are marked, with the changed parts shown. Only those parts need translating again, and text that a person has edited is never overwritten without asking.
      - **By hand:** original and translation side by side, on phones too. A translator role can edit only the languages it's given.
      - **On the site:** an address per language (`/no/…`, or a domain per language), the right language tags for search engines, a language switcher in the builder, fallback rules for what isn't translated yet, and right-to-left languages.
      - **For developers:** themes and plugins ship translation files in `languages/`, in a standard format with correct plural forms.
    - **It affects record 0002:** language and translation links are added to the tables before more is built on them. The details have their own record: [0004](0004-languages.md).

### Website builder and themes

70. **The website builder is part of the core, and free.** It's a full visual, drag-and-drop builder. *Why:* the founder decided this. Building the whole site visually is the main reason to choose Componentor, so it isn't an add-on.
    - **Details (Approved):**
      - **Editing:** elements are dragged onto the real page. A side panel holds the elements and their settings.
      - **Settings:** content, style and advanced for each element, with separate values for desktop, tablet and phone.
      - **The whole site:** headers, footers, single posts, archives, search results and the 404 page are designed in the same builder as pages.
      - **Global styles:** colors, fonts and spacing are set once and used everywhere (the design tokens in Decision 47).
      - **AI in the same editor:** a requested change happens visibly on the page and can be undone.
      - **Familiar, not copied:** anyone who has used a visual site builder should feel at home. The look, the name and the code are our own.
    - Before any code, the builder gets a decision record of its own.
71. **Themes are designs made in the builder.** *Why:* the founder decided this. Nobody needs to write code to make or change a theme.
    - **Details (Approved):**
      - **What's in one:** global styles, templates and example pages. There is no server code, so a theme can't harm a site.
      - **Its folder,** `themes/<slug>/`, is the package that is downloaded, exported or sold.
      - **Activating a theme copies its design into the site,** where it's edited. An update to the theme never overwrites those edits, so child themes aren't needed.
      - **Anyone can save their site's design as a theme,** to share or sell in the marketplace.

### Plugins

26. **Sandboxed WebAssembly plugins:** each plugin is a WebAssembly module with a permission manifest that says what it may do, for example "reads posts, writes its own tables, calls api.stripe.com". Plugins have no direct database access. *Why:* this removes the biggest security weakness of today's plugin systems.
27. **Plugins run everywhere:** on the server, in the browser and on iOS. A build-time environment variable can disable them for iOS builds (**Approved name:** `COMPONENTOR_PLUGINS=off`). *Why:* the founder decided this. Apple's rules on downloaded code make the switch necessary.
68. **Every plugin has its own folder.** *Why:* the founder decided this. A plugin is easy to find, inspect, back up and remove.
    - **Details (Approved):**
      - **On a site,** the folders sit side by side, named by slug:

        ```text
        plugins/
          contact-form/
            plugin.json      name, version, permissions, hooks and admin pages
            plugin.wasm      the compiled code
            signature        proves who published it and that nothing was changed
            README.md
            admin/           the plugin's own admin screens, if any
            elements/        elements for the builder, if any
            assets/          icons, images and styles
            languages/       translations
        themes/<slug>/       designs made in the builder (Decision 71)
        elements/<slug>/     element packs
        ```
      - **Code and data are kept apart.** The site never writes inside a plugin's folder. Its data is in its own tables (`p_<plugin>_<table>`, record 0002) and its uploads are in `storage/`. An update replaces the whole folder in one step and keeps the previous version, so it can be undone.
      - **A folder alone runs nothing.** A copied-in folder shows up in the admin as not installed. An administrator must approve its permissions, and its signature must be valid. In local development, unsigned plugins are allowed.
      - **The same layout everywhere:** server, desktop, and the browser through `@componentor/fs` (Decision 65).
      - **In this repository,** our own plugins get one folder each in a top-level `plugins/`, with their source code. They use only the public plugin SDK, like everyone else's.
69. **Our two Laravel apps follow Laravel for Rust's standard folders** (`vendor/laravel-rust/docs/structure.md`). *Why:* the founder wants the framework's structure, so anyone who knows it can find their way.
    - **What goes where:** static files in `public/`, page templates in `resources/views/`, request handlers in `src/http/handlers/`, middleware in `src/http/middleware/`, and route files in `src/routes/` that only point to handlers.
    - **Deliberate differences:**
      - The apps are `crates/server` and `crates/control-plane` in one workspace, because they share the portable core (Decision 12).
      - There is no `package.json` or Vite, because we use no frontend framework (Decision 46).
      - Site content has no `src/models/`; it goes through the storage port (0002, Decision 9).
      - The control plane's library isn't named `app` (0003, Decision 10).
28. **Marketplace review:** every plugin is reviewed before release, in three layers:
    1. automated checks
    2. an AI review
    3. a human review

    *Why:* security is a top priority.
29. **Free and paid plugins:** paid plugins are sold through the marketplace, with payouts through Stripe Connect. Self-hosted sites connect to the componentor.com marketplace by default for installs, updates and licenses. *Why:* the marketplace is the main source of revenue.
44. **The commerce plugin runs the marketplace:** our first-party commerce plugin also powers the plugin marketplace. componentor.com's marketplace *is* that plugin, pre-installed there.

    It supports:
    - digital products with signed, versioned releases
    - licenses and activations
    - storefronts for many sellers, with Stripe Connect payouts and automatic commission
    - a mandatory review gate (Decision 28)
    - the install-and-update API that every site's **Plugins → Add New** screen uses

    *Why:* building on our own product proves the plugin system can carry anything.
84. **AI tools can build and publish plugins and themes,** through the same kind of connection that edits a site. *Why:* the founder decided this. It fits "built for AI", and it helps fill the marketplace. **Details (Approved on 2026-12-22):**
    - **Themes are made on the person's own site.** They ask for a design, look at the preview, and ask the AI tool to package it as a theme (Decision 71).
    - **Plugins are made in a workshop on componentor.com.** The AI tool writes the code there, and the workshop builds and tests it in a closed environment. An AI tool in a browser can't be counted on to build a finished plugin by itself. *Alternative:* only on the developer's own computer. That stays possible, with the `componentor` commands, but leaves out everyone who isn't a developer.
    - **It's tried on a test copy of the site first.** Only a person can install it on the real site, after approving what it may access (Decision 26).
    - **Publishing takes a person too.** The AI tool prepares the name, description, pictures and price. The person confirms with a passkey. Then it goes through the same review as every other plugin (Decision 28), human review included.
    - **Two limits:**
      - **Building:** a free monthly allowance for each account, with more for paying customers. The workshop runs strangers' code on our servers.
      - **Waiting for review:** a limit on how many each account can have waiting, because AI makes it easy to send in many poor plugins.
    - **To decide when it's built:** the size of both limits, and how the closed environment works. The environment gets a security review of its own.
    - **Order:** themes with piece 8, the workshop with piece 9, publishing with piece 10. The AI connection in [0006](0006-dashboard-and-ai-editing.md) is designed so that this fits in.
45. **Plugin stores:**
    - **The default:** componentor.com is the default store, and the only one trusted out of the box.
    - **Other stores:** a site owner may add another store, for example an agency's private store, after a clear warning.
    - **Verification:** every package must be signed. Every site checks the signature and the permission manifest before installing, whatever the package's source.

    *Why:* it stays open, while security is enforced by the installing site and componentor.com stays the public marketplace.

54. **Subscriptions in the commerce plugin, starting with Stripe:** Stripe subscriptions are built into our commerce plugin. *Why:* the founder decided this; componentor.com should run on its own product.
    - **Hosting is sold through it:** componentor.com sells its hosting plans as subscription products in the commerce plugin. Payment confirmed → the control plane provisions the site's container. Upgrades, downgrades and cancellations take the same path. A cancelled site is offered an export before it is switched off.
    - **Marketplace products:** a plugin or element pack can be a one-time purchase or a subscription license (monthly or yearly, including updates).
    - **For every site owner:** anyone running the commerce plugin can sell subscriptions (memberships, SaaS plans, boxes).
    - **Card data never touches our servers:** payment uses Stripe's hosted Checkout, and billing changes use the Stripe Customer Portal.
    - **Webhooks:** every webhook is verified and processed exactly once.
    - The exact Stripe setup (how Connect charges and subscriptions combine) is designed in the commerce piece against Stripe's current documentation.
55. **Multiple payment providers:** the commerce plugin is not tied to Stripe. *Why:* the founder decided this; shops need local payment methods.
    - **Gateway interface:** the commerce plugin defines a payment-gateway interface. Each provider is its own sandboxed plugin that may only reach its own provider's servers.
    - **Declared capabilities:** each gateway declares what it supports: one-time payments, refunds, saved payment methods, native subscriptions, split payouts, and which payment methods and countries it covers. The commerce plugin only offers options the gateway can handle.
    - **Subscriptions belong to the commerce plugin:** scheduling, renewals and failed-payment retries live in the commerce plugin. It uses a provider's native subscriptions where they exist (such as Stripe Billing) and otherwise charges the saved payment method itself, so subscriptions work on almost any gateway.
    - **Order:** Stripe first. Candidates after it: Vipps MobilePay, PayPal, Mollie, Klarna, Adyen and Coinify.
    - **Marketplace payouts:** paying out marketplace sellers needs split payouts, which only some providers offer (Stripe Connect, Adyen for Platforms, PayPal's platform product, Mollie Connect). componentor.com's marketplace launches on Stripe Connect. A shop selling its own products can use any gateway.
    - **PCI scope:** gateways must use the provider's hosted checkout or embedded payment fields, which keeps every Componentor site out of the strictest PCI scope.

85. **Sending email is a plugin of its own, with several suppliers to choose from.** *Why:* the founder decided this on 2026-12-23. People already have a supplier, and prices and rules differ between countries. **Details (Proposed):**
    - **One plugin, `email`, free and from us.** The rest of Componentor, and other plugins, only say what to send and to whom. They never know who the supplier is.
    - **The first suppliers:** SendGrid, and SMTP, which almost every supplier and mail server speaks. Candidates after them: Scaleway, Amazon SES, Resend, Postmark and Mailgun.
    - **Other plugins can add a supplier** through the same interface as ours, as with payment providers (Decision 55).
    - **Each supplier says what it can do,** such as reporting emails that weren't delivered. Whoever sends gets the same answers from all of them.
    - **The plugin may only reach the supplier that was chosen,** and read its own settings. Keys are encrypted and never shown again.
    - **Waiting, trying again and keeping what is unsent** belong to the core, so an email isn't lost when the plugin is updated or the supplier changed.
    - **A site works without it.** Then it says that it can't send email, and invitations are links, as now.
    - **componentor.com uses the same one** ([0007](0007-email-and-notices.md)).
    - **Before the plugin sandbox exists** (piece 9), it's a package of its own that is built in. It gets only what a sandboxed plugin would get, so it can move into the sandbox without a change for those who use it.
50. **The marketplace also sells element packs:** besides plugins, the marketplace lists packages of web components ("element packs") for the drag-and-drop builder. *Why:* the founder decided this.

    **Details (Approved):**
    - **Their own product type:** element packs are not plugins. They contain only elements in the declarative element format (Decision 47), with no server code. They install into the site's element library without the WebAssembly plugin host, and they work in the builder preview, the browser build and the native apps.
    - **Sold like plugins:** the same signing, versioning, licensing, free and paid pricing, Stripe Connect payouts and stores (Decision 45), sold through the same commerce plugin (Decision 44).
    - **A lighter review:** element packs have no server code, but their behavior JavaScript runs in visitors' browsers. So:
      - the review checks that JavaScript
      - each element must declare any external network origins it uses, and sites enforce this with a Content Security Policy
      - each element must declare its mobile behavior, the same as plugin elements
    - **Plugins can include elements:** a plugin may bundle elements in the same format.

57. **Plugin admin UI:** plugins can extend the whole admin. *Why:* the founder decided this; it is what lets an ecosystem grow.
    - **What plugins can add:** menu pages and submenus, settings pages, dashboard widgets, boxes on the edit screen, columns in content lists, admin bar items, notices and full screens of their own.
    - **Declarative first:** a plugin describes a page as data (settings fields, tables, forms, widgets). Declarative pages are preferred because they render natively everywhere, including the iOS and Android apps, and the AI can generate them.
    - **Custom UI is isolated:** a plugin's own web components run in a sandboxed, isolated frame, never directly inside the admin. They reach the admin only through a bridge that enforces the plugin's own permission manifest, so a plugin's screen can do exactly what the plugin may do and nothing more. The admin's design tokens are passed in so it blends in. In the native apps, custom screens show in a web view.
58. **Broad hooks and filters** (extends Decision 43): every core operation is hookable, not a sample. *Why:* the founder decided this; hooks are what make a CMS extensible.
    - **Coverage:** lifecycle and scheduled events (cron, run on Laravel's queues), content (`save_post`, before and after insert, update, delete, status change, validation, revisions), queries (changing a query before it runs, like `pre_get_posts`, and filtering results), rendering (`the_content`, `the_title`, head tags, element output, templates, sitemaps, structured data), users and capabilities (login, registration, roles, a `map_meta_cap` equivalent), API and MCP (registering endpoints and tools, filtering requests and responses), admin (menus, screens, columns, notices, widgets), media (uploads, image sizes, metadata), commerce (prices, cart, checkout, orders, subscriptions, gateways) and email (outgoing messages, templates). Names are the familiar ones where the concept matches.
    - **Typed payloads:** every hook's data has a declared shape, and the hook reference documentation is generated from it.
    - **Priorities and ordering** between handlers.
    - **Budgets:** every hook call runs with a time and fuel budget. A slow or broken plugin is cut off and logged instead of hanging the site.
    - **Sensitive hooks need a permission:** hooks such as capabilities, login and payments must be declared in the plugin's manifest, and get extra scrutiny in the marketplace review.
    - **Deferred actions:** an action can be pushed to the queue so slow work doesn't delay the request.
    - **Everywhere:** hooks run wherever plugins run (server, browser, iOS).

### Site rendering

46. **Web components, rendered on the server, with no external frameworks:** sites are built from web components using only web platform APIs. There is no Lit, React, Vue or other frontend framework. Pages are rendered on the server. *Why:* the founder decided this. It gives SEO-ready output with no framework weight.
47. **Rendering details (Approved):**
    - **Declarative Shadow DOM for server rendering:** text content lives in the light DOM and slots, so search engines see it.
    - **Element format:** each element is an HTML template, typed props bound to field schemas, CSS, and an optional behavior class in plain JavaScript.
      - The Rust renderer renders it on the server.
      - The same renderer, compiled to wasm, renders the builder preview, so the output is identical.
    - **JavaScript only where needed:** static elements ship no JavaScript, and interactive ones are upgraded lazily (islands).
    - **Next/Nuxt-level features, built on the platform:**
      - layouts and nested routes from the CMS
      - cross-document View Transitions
      - Speculation Rules prefetching
      - a render cache invalidated exactly when content changes, instead of time-based regeneration (ISR)
      - responsive images (srcset, AVIF/WebP) generated on the server
      - head, meta and structured data from the server
      - forms that work without JavaScript
      - design tokens as CSS custom properties

    *Why:* Next/Nuxt capabilities using only the platform.

56. **Decoupled frontends and sites as apps:** the public site is not tied to the CMS. *Why:* the founder decided this; it is part of no lock-in.
    - **Three hosting modes for a site's frontend:**
      - **Static export:** every page rendered to plain files, rebuilt automatically when content changes. Runs on any static host.
      - **Standalone frontend:** a small `componentor-frontend` program with the same renderer, reading content from the CMS API. Runs natively or as WebAssembly at the edge.
      - **Bring your own frontend:** any framework, using the generated TypeScript SDK (Decision 48).
    - **Credentials:** published content is public, so most frontends need no credentials. Draft previews use 15-minute preview tokens. An unattended frontend that needs a private API gets a registered post-quantum key pair, never a stored secret (Decisions 51 and 52). Forms, search and checkout call the CMS's public endpoints, with rate limiting and spam protection.
    - **Every site is a PWA by default:** installable, offline-capable, with push notifications. This is part of the site-rendering piece.
    - **Native app export (later, paid add-on "Publish as app"):** generated iOS and Android projects with the Rust renderer, a synced content snapshot for offline use, native navigation, push and deep links, and elements rendered in a web view. Built after the native admin apps, reusing their pipeline.
      - **Risks:** Apple guideline 4.2 rejects apps that are just a wrapped website, so approval is never guaranteed. Customers need their own Apple and Google developer accounts; the app is published in their name. iOS builds need a macOS build machine.
      - **Not planned:** fully native rendering of elements. They are web components, so a web view is their home.

### API

48. **Headless-first API:** the public API is the product.
    - **One API for everyone:** the admin UI, the builder, the MCP server, the desktop, iOS and Android apps, and third-party frontends all use the same public API. There are no private back doors.
    - **Format:** JSON over HTTP, versioned (`/v1`).
    - **Generated from schemas:** every post type, taxonomy, field group, menu and options page gets its endpoints automatically from its schema.
    - **Generated documentation and clients:** an OpenAPI spec is generated from the schemas, and typed client SDKs are generated from that spec, for TypeScript, Swift and Kotlin.
    - **Authentication:** OAuth for third-party apps, plus per-user app credentials (which replace application passwords). There are no static API keys; see Decision 52.
    - **GraphQL:** not in core. It could come later as a plugin.

    *Why:* if everything we build uses the same API that outsiders get, the API stays complete and well-tested.
49. **Real-time (Approved):**
    - **In core:** a stream of change events. Core needs it anyway for sync, cache invalidation, and multi-user editing and locks.
    - **As a first-party plugin:** the public real-time API. It uses WebSockets, with Server-Sent Events as a fallback. Clients subscribe to channels per post type, per post or per user, with the same permission checks as the HTTP API. It's built on Laravel for Rust's broadcasting.

    *Why:* the events are infrastructure, while the public real-time API is a product feature. The founder said "maybe as a plugin".

### Security

51. **Quantum-ready tokens and signatures:** tokens and signatures must stay secure against quantum computers. *Why:* the founder decided this. Data and signatures made today must survive future quantum attacks, including "harvest now, decrypt later", where traffic recorded today is decrypted once a quantum computer exists.

    **Details (Approved):**
    - **Bearer tokens:**
      - **Which tokens:** sessions, API and app credentials (Decision 52), and OAuth and MCP access and refresh tokens.
      - **What they are:** opaque 256-bit random values.
      - **What the server stores:** only a hash (SHA-256 or SHA-512). App credentials use Argon2id.
      - **Revocation:** every token is revocable.
      - **No asymmetric JWTs for our own tokens:** ES256 and RS256 break under Shor's algorithm.
    - **Symmetric crypto:** 256-bit keys or more only. AES-256-GCM or XChaCha20-Poly1305 for cookies and data at rest, and HMAC-SHA-256 or stronger. Grover's algorithm halves symmetric strength, so 256-bit keys keep a 128-bit margin.
    - **Signatures:**
      - Plugin and element-pack signatures, store manifests and sync payloads use hybrid Ed25519 + ML-DSA-65 (FIPS 204).
      - The marketplace root key uses SLH-DSA (FIPS 205) and is held offline.
    - **Transport:** TLS uses hybrid X25519MLKEM768 key exchange, in rustls and in front of our own servers, to defeat "harvest now, decrypt later".
    - **Crypto agility:** every token, signature and ciphertext carries an algorithm id and a key version, so algorithms can be rotated without breaking anything. The `Crypto` port in `componentor-core` is shaped this way already.
    - **Implementations behind the crypto port:**
      - **Native:** an audited implementation, aws-lc-rs, with FIPS-validated ML-KEM and ML-DSA.
      - **`wasm32`:** pure-Rust RustCrypto (`ml-dsa`, `ml-kem`). These are not yet audited.
      - **One API for both:** the port hides which one is in use.
    - **Limits outside our control:**
      - Sign-in with Google, GitHub and Apple relies on their own cryptography, which we can't make quantum-safe. We use their answer once at login and immediately exchange it for our own opaque session. Record 0003 (Decisions 16 and 39) lists exactly what is checked.
      - Apple only accepts a client secret signed with ES256. Each one we sign lives for 5 minutes.
      - Passkeys (WebAuthn) use classic signatures such as ES256. They only protect the moment of signing in, so recorded traffic doesn't help a later attacker. We adopt post-quantum passkeys once browsers and devices support them.
    - **Laravel for Rust audit (first pass, 0.4.0):** done by reading the vendored code. A full audit is still open; see the open questions.

      | What | Found | Implication |
      |---|---|---|
      | Encryption (`crates/core/src/crypt`) | AES-128/256-CBC and AES-128/256-GCM. The default is AES-256-CBC, set with `APP_CIPHER`. | Set `APP_CIPHER=aes-256-gcm`, and forbid the 128-bit ciphers. |
      | MAC (`crypt/hmac.rs`) | HMAC-SHA-256 | Acceptable |
      | Cookie name binding (`crates/http/src/cookie`) | A prefix made with HMAC-SHA-1 inside the encrypted value | Not a forgery risk on its own (the value is encrypted and authenticated), but replace it with SHA-256 in our patches. |
      | Password hashing (`crates/core/src/hash`) | bcrypt only, 12 rounds by default. No Argon2id. | Add Argon2id for app credentials. Done on 2026-12-27, in the server and not in the framework (Decision 66). |
      | Sessions (`config/session.rs`) | Idle lifetime from `SESSION_LIFETIME`, 120 minutes by default | Add the absolute cap and id rotation required by Decision 52. |

52. **No long-lived tokens:** long-lived tokens are prohibited. *Why:* the founder decided this. A leaked credential should be worth little, and only for a short time.

    **Details (Approved):**
    - **Access tokens:** bearer access tokens (API, MCP and app tokens) live at most 15 minutes.
    - **Refresh tokens:**
      - **Rotation:** a new refresh token is issued on every use, with reuse detection. A reused refresh token revokes its whole token family.
      - **Expiry:** after 7 days idle, and 30 days at most.
      - **Afterwards:** the user signs in again. For an MCP connector, that means reconnecting at least monthly.
    - **Browser sessions:**
      - **Expiry:** an idle timeout, plus an absolute cap of 14 days, even with "remember me".
      - **Rotation:** the session id changes on login and on every privilege change.
    - **No static API keys and no permanent application passwords.** They are replaced by **app credentials**, which:
      - expire after at most 30 days, and only a signed-in user can renew them
      - can only be exchanged for 15-minute access tokens
      - are scoped to specific permissions

      Server-to-server calls and CI use the same short-lived exchange.
    - **Hard rule:** no token or app credential is valid for longer than 30 days. The token issuer refuses to mint one, and a CI test enforces it.
    - **Authenticators are not tokens (Approved):** passkeys, authenticator-app secrets and recovery codes prove who a person is. They last until their owner removes them, and only ever give a normal, short session. Their rules are in 0003, Decision 42.
    - **Secrets that providers issue to us (Approved),** such as the Google client secret and the Apple signing key, are deployment settings, not tokens of ours. They are replaced at least once a year.
    - **Signing and encryption keys:** rotated on a schedule. Old keys are kept only to verify or decrypt during an overlap window.
    - **DPoP sender-constrained tokens:** DPoP (proof that the caller holds the key a token is bound to) uses classic ECDSA proofs as standardized today. A DPoP binding only matters for one 15-minute token, so this is acceptable for now. A post-quantum algorithm replaces it once one is standardized (see the open questions).

80. **Encryption is 256-bit by default, and the level can be changed.** *Why:* the founder decided this. Connections often use 128-bit keys unless the server insists. **Details (Approved):**
    - **One setting for connections, with three levels:**

      | Level | What it does | Who is shut out |
      | --- | --- | --- |
      | `compatible` | 256-bit first, 128-bit for clients that have nothing else | nobody with TLS 1.2 or later |
      | `strong` (default) | 256-bit only, and post-quantum key exchange when the browser has it | very old or limited clients |
      | `maximum` | 256-bit and TLS 1.3 only, and post-quantum key exchange required (ML-KEM-1024 when the browser has it, otherwise ML-KEM-768) | browsers without post-quantum support |

    - **Never lower than `compatible`:** TLS 1.0 and 1.1 and older ciphers can't be turned on.
    - **Where it applies:** wherever Componentor's own setup ends the HTTPS connection. Behind someone else's proxy or CDN, that service decides, and the admin says so. The self-hosting guide includes ready settings for each level.
    - **Stored data can go up, not down:** cookies, secrets and backups always use 256-bit keys (Decision 51), because a lower level would gain nothing. Signatures use ML-DSA-65 and can be raised to ML-DSA-87.
    - **On componentor.com** the level is `strong`, since 2026-12-22.

### MCP and authentication

30. **First-class MCP for Claude, ChatGPT and Gemini:**
    - Every admin action is an MCP tool, except those that are kept from AI tools: users, roles, sign-in, connections, secrets, deleting for good and scripts (0006, Decision 13).
    - A few general tools cover every post type (0006, Decision 15). This record first said that each type gets its own.
    - MCP clients sign in with OAuth.
    - The admin UI and MCP call the same core API.

    *Why:* this is what makes it the CMS for the AI era.
31. **AI changes are revisions:** every change made through MCP is saved as a revision and can be undone. *Why:* it makes it safe to hand an AI the keys.
32. **Sign-in (revised):** Google, GitHub and Apple. Google and GitHub use Laravel for Rust's built-in social login. Apple needs our own code, because Laravel doesn't support it. *Why:* the founder's choice. The iOS app also needs Apple sign-in, or an equivalent, to meet Apple's rules.
66. **One account, several ways to sign in:** a person can connect Google, GitHub, Apple and passkeys (Face ID, Touch ID, Windows Hello, security keys) to the same account. Two-factor sign-in is supported and optional. *Why:* the founder decided this. Details for componentor.com: [0003](0003-accounts-and-site-names.md), Decisions 39–46.
    - **A site also takes a password (asked for by the founder on 2026-12-27).** *Why:* not every device supports passkeys, and whoever had such a device couldn't set up their site. The founder asked for an alternative. That it's a password, and everything below, was decided by us and not by the founder.
      - **The passkey stays the first choice, and the recommended one.** The password is beside it wherever a passkey is asked for: at the setup, when accepting an invitation, when signing in, at the fresh check and in the profile. Where the browser has no passkeys, the address allows none, or the device has no lock of its own, the page asks for a password without anything having to fail first. It works without JavaScript.
      - **It counts as much as a passkey.** It's a fresh check, and recovery codes stand in for it. A forgotten one is replaced after signing in with a recovery code or with the link from `componentor-server login`. No email is sent. Nobody can remove their last way in.
      - **What we ask of one:** at least 12 characters and at most 500. Nothing about which characters, and pasting works. *Why:* length is what makes a password hard to guess, and rules about characters make people choose worse ones (NIST SP 800-63B). Refused are the most used ones, from a list inside the program, repetitions and rows of keys, and those that are just the person's address or name, or the name of the site. Nothing is sent to anybody to find that out.
      - **How it's kept:** as an Argon2id hash with 32 MiB, two passes and one lane, which is more than OWASP asks for (19 MiB, 2, 1). The hash names its own costs, so they can rise, and each hash is made again at the next sign-in. It has a table of its own, `passwords`, that no other part reads and no client gets. There is no extra key in it (a "pepper"): with one, everybody's password would stop working when `APP_KEY` is lost.
      - **At most two are compared at once,** beside the threads that answer everyone else, with a short line before them. *Why:* otherwise strangers who guess could use up the memory of a small server.
      - **Limits:** 20 wrong ones in 10 minutes from one address, and 50 an hour for one email address from anywhere. A right one doesn't count. Whoever uses up the second limit keeps the password from working for a while, but never a passkey, a recovery code or a link from the server. While signed in, it's 10 in 10 minutes for each person, counted apart.
      - **Nobody learns who is a user.** An address that nobody has gets the same answer after the same work: the same limits, a comparison with a hash that is nobody's, and as many rows written. The Event log names failures only for people who are here.
      - **Changing or removing one signs out the person's other browsers.** Adding the first one doesn't, as with a passkey.
      - **Without HTTPS** a password can be read on its way, so the page says that. Going on without any way in, and with links from the server only, is still possible at the setup. This is about sites with an `http://` address in `APP_URL`. The browser itself still needs HTTPS or `localhost` to set up and to sign in at all (0006), with a password as with anything else.
      - **What stays as it was:** componentor.com's accounts have no passwords (0003), and there are no static API keys or passwords for apps (Decision 52).
75. **Sign-in providers can be extended.** Google, GitHub and Apple come built in, and others can be added. *Why:* the founder decided this.
    - **Details (Approved):**
      - **One provider interface,** which the built-in three use too. A provider says how to start a sign-in and returns a verified identity.
      - **No code for the common case:** any provider that follows the OpenID Connect standard is added in the settings with its address and keys.
      - **Plugins can add the rest.** It's a sensitive permission: the site owner must approve it, and the marketplace review looks at it extra carefully.
      - **The core keeps control.** A provider only says who someone is. Creating the session, connecting accounts, two-factor sign-in, roles and limits always stay in the core, so a bad plugin can't hand out access on its own.
      - **On componentor.com** the same interface is used, but only we choose which providers are on.

### Setup, statistics and insight

77. **Setup in the browser, in two steps:** a new site opens a setup wizard. Step 1 chooses the language. Step 2 asks for the database, the site's title and the first administrator. It looks good and uses transitions and motion. *Why:* the founder decided this. **Details (Approved):**
    - **Step 1, language:** the browser's language is suggested, and the wizard changes language at once. The choice becomes the site's first language.
    - **Step 2, on one page:**
      - **Database:** SQLite is preselected and needs nothing filled in. Choosing PostgreSQL, MySQL or MariaDB opens the fields for it, and the connection is tested before anything is created. If the server already has a database address in its settings, this part isn't shown.
      - **Site title.**
      - **Administrator:** name, email and a passkey, or a password for those whose device has no passkeys (Decision 66, changed on 2026-12-27). Recovery codes are shown on the finished screen.
    - **When passkeys can't work:** browsers allow them only on `localhost`, or on a domain with HTTPS. Otherwise the wizard explains this and asks for a password instead (since 2026-12-27). It can also create the administrator without either. `componentor login` on the server then prints a sign-in link that works once and expires after 15 minutes. The same command helps anyone who is locked out of their own server.
    - **Nobody else can take a new site.** An unfinished setup page on the open internet belongs to whoever finds it first. So the wizard needs a one-time code, which the server prints when it starts, also as a ready-made link. On `localhost` the code isn't needed. The wizard closes for good when setup is done.
    - **If something fails,** what was typed is kept, the error says what to do, and setup can be run again safely.
    - **Motion** follows Decision 60: the steps slide into each other, the database fields unfold, and the finished site appears at the end. Setup never waits for an animation, follows the reduced-motion setting, and works without JavaScript, where it asks for a password instead of a passkey.
    - **Without a browser:** `componentor setup` does the same from the command line, for automated installs. Hosted sites skip the database part.

78. **Statistics without a cookie banner:** every site has a built-in Analytics page with basic visitor statistics. It needs no cookies and no banner. *Why:* the founder decided this. **Details (Approved):**
    - **How it counts:** the server adds one to a daily total when it sends a page. There is no script, cookie, fingerprint or visitor ID. IP addresses and browser details are never stored for statistics, not even scrambled.
    - **What it shows:** page views, visits, the most read pages, which sites visitors came from, searches on the site, missing pages (404), and how often known AI and search crawlers read the site. All of it per day, with comparison to the period before.
    - **What a visit is:** a page opened from outside the site, or directly.
    - **What it can't show:** the number of different people, returning visitors, or one person's path through the site. That needs something that recognizes a visitor.
    - **Why not the common shortcut:** many "cookieless" tools recognize visitors for a day by scrambling the IP address and browser details. The European Data Protection Board says the cookie rule can cover that too (Guidelines 2/2023, sections 3 and 3.3). Norway's rule (ekomloven § 3-15) covers every such technology, not only cookies, and its two exceptions are narrow.
    - **Legal status:** we read this as outside the cookie rule, because nothing is stored on the visitor's device and nothing is collected from it to recognize them. No authority has approved it. A lawyer checks it together with the privacy policy, before we promise "no banner needed" in public.
    - **Not counted:** known bots, pages the browser loads in advance, and signed-in editors.
    - **Several copies and cached pages:** each copy counts in memory and adds its totals to the shared database every few seconds (Decision 76). Pages from our own cache are counted. Pages served by an outside cache (CDN) aren't, and the Analytics page says so.
    - **More detail is a plugin's job.** Such a plugin must ask the visitor first.
    - **Its place in the menu:** Analytics, right below Dashboard.

79. **Jobs and Event log, under Tools:** two pages in the admin. *Why:* the founder decided this. **Details (Approved):**
    - **Jobs** shows background work: waiting, running, scheduled, failed and recently finished, with what started it, how long it took and the error. Failed jobs can be retried or deleted, one at a time or all together.
      - Laravel for Rust keeps waiting and failed jobs in tables. It doesn't keep finished ones, so we record those ourselves for 7 days.
      - A job's data can hold secrets, so the page shows only the fields the job marks as safe.
    - **Event log** shows what happened on the site: content changes, sign-ins, roles, settings, plugins, themes, exports and errors. Each line says who did it, whether it came from the dashboard, an AI tool, a plugin or the API, and when.
      - It can be searched and filtered. A content change links to its revision, where it can be undone.
      - Content changes come from the change log we already have (0002, Decision 12). The rest goes in one `event_log` table.
      - Nobody can edit or delete single lines, not even through a plugin. Old lines are removed after 12 months, IP addresses after 30 days, the same as on componentor.com (0003).
    - **Both** need the right permission, are MCP tools like every other admin action (Decision 30), and let plugins add their own jobs and events, marked with the plugin's name.

81. **Excellent documentation on componentor.com:** how to build and publish plugins, themes and element packs, and how to connect AI tools through MCP. *Why:* the founder decided this. Other people only build for a system they can learn quickly. **Details (Approved):**
    - **Where:** componentor.com/docs, linked from the top menu and the front page, in the same design.
    - **Guides:**
      - **Start here:** install Componentor and publish a first page.
      - **Plugins:** from an empty folder to a working plugin, then permissions, hooks, own tables, admin pages, jobs and tests.
      - **Themes:** design one in the builder, then package it.
      - **Element packs:** build page elements as web components, with fields, styles and server rendering.
      - **Publishing:** test, sign and send to the marketplace, prices, updates, and installing without the marketplace.
      - **Connecting AI tools:** one page each for Claude, ChatGPT and Gemini, then other MCP clients, with permissions and how to disconnect.
      - **Self-hosting:** databases, encryption levels, scaling and backups.
    - **Reference:** hooks, permissions, fields, the API, MCP tools and `componentor` commands, generated from the code, so it can't fall behind.
    - **Every example is real:** examples are complete projects in the repository. The tests build and run them, so a change that breaks an example can't be merged.
    - **Good to use:** search, copy buttons, light and dark, works on phones, one version of the docs per release, and motion where it explains something.
    - **For AI tools too:** every page is also plain Markdown, `llms.txt` lists them all, and an MCP server lets an AI tool search the docs while it writes a plugin.
    - **Written before the code:** each guide is drafted first, to test whether the design is easy to use. It's published when what it describes works. Until then the page says it's planned, and no guide shows commands that don't exist.
    - **Order:** the docs section and connecting AI tools with piece 5, themes and element packs with piece 8, plugins with piece 9, selling with piece 10.

### Versions

82. **Upgrading and rolling back is always easy,** for the CMS and for every plugin, also straight to a chosen version. Database migrations run in the right order by themselves. *Why:* the founder decided this. People stay on old, unsafe versions when updating feels risky. **Details (Approved):**
    - **One button or one command:**

      | In the admin | On the server |
      | --- | --- |
      | Updates → Update | `componentor upgrade` |
      | Updates → pick a version | `componentor upgrade 1.4.2` |
      | Updates → Go back | `componentor rollback`, or `componentor rollback 1.3.0` |
      | Plugins → a plugin → Versions | `componentor plugin upgrade contact-form 2.1.0`, and `rollback` the same way |

    - **What happens every time:**
      1. **Check:** the signature, disk space, and whether the plugins work with the new version. The admin shows which migrations will run and about how much they touch.
      2. **Backup** of the database, automatically.
      3. **Migrate,** in order, with a lock so that only one copy of the site does it.
      4. **Switch,** and check that the site answers.
      5. **If anything fails, it goes back by itself** and says why.
    - **Jumping over versions:** each release contains every migration since 1.0. Going from 1.0 to 1.9 runs them all in order, without installing the versions between.
    - **Every migration has a way back.** It's written and tested together with the way forward, and a release without it can't be built. Going back runs them in reverse order, by the newer version, because the older one doesn't know them.
    - **Going back never deletes silently.** What the older version has no place for is set aside, and comes back on the next upgrade. It's deleted after 30 days, because it can hold personal data, and the admin says when. What an upgrade removes is kept for 90 days, so that going back still works, and then deleted (decided by the founder on 2026-12-22). After that, going back can only make the table or column anew, without what was in it. It says so, and refuses unless `--without-data` is given; `--force` alone isn't enough. The deleting is built, and `migrate:status` says when; the admin page comes with piece 6 ([Migrations](../migrations.md#what-is-set-aside)). Restoring the backup is the last resort, since it also loses everything written after it, and the admin says exactly that.
    - **Add first, remove later.** A release may add to the database, but what the previous minor version uses is removed one minor version later at the earliest. Old and new can therefore run side by side, so an update doesn't take the site down (Decision 76), and going back one version needs almost no work.
    - **Plugins work the same way:** each has its own ordered migrations for its own tables, and Componentor runs them in both directions.
      - The plugin says which Componentor versions it works with. An upgrade that would break a plugin is stopped, with the choice to update the plugin too or turn it off.
      - A plugin can be locked to a version. Earlier versions stay available in the marketplace, except those withdrawn for security.
      - If one plugin's update fails, only that plugin goes back.
    - **Where the program comes from:**
      - **Installed on a server:** the last three versions are kept next to each other, and switching changes which one runs.
      - **Docker:** a container can't replace itself. Changing the image tag upgrades. Before going back, `componentor rollback` prepares the database. An older version that meets a database it can't use refuses to start, and prints the command to run.
      - **Hosted:** the same buttons; we do the rest.
    - **Automatic updates (changed by the founder on 2026-12-25):** patch releases install themselves by default, security fixes or not. Minor and major versions wait for a click. Patches can be turned off. A patch never changes the database. [Record 0012](0012-updates.md) has the details, and calls the command `update`.
    - **We build this ourselves, on top of Laravel's migrations.** Laravel for Rust only goes forward: it has no way back and no lock between servers (its migration guide says so).
    - **Tested for every release:** upgrade from every supported version and back again, on all four databases, and compare the content. Also with the old and the new version running at the same time.
    - **From version 1.0.** Alpha versions can upgrade, but going back isn't promised until then.
    - **Everything is recorded** in the Event log (Decision 79). An AI tool may check for updates, but a person starts them.
    - **When:** the way back, the order and the lock come with the next migrations in piece 2, so that none is written without them. The commands and the Updates page come with piece 6, plugins with piece 9.

### Scaling

76. **Sites can scale up:** a site can use all the cores of its server, and can run as several copies at once. *Why:* the founder decided this. How it works (**Approved**):
    - **Many cores, one process:** the server runs as one process that uses every core. Its threads share the same memory, so there is one copy of the cache per server. Laravel for Rust already works this way (Tokio's multi-threaded runtime).
    - **Heavy work stays out of the way:** image resizing, password hashing and similar work runs on separate threads or in queue workers, with a limit, so pages stay fast.
    - **Replaceable drivers:** each shared service is chosen in settings, through the drivers Laravel for Rust already has. Content and code are the same whichever is chosen.

      | Service | Default | For larger sites |
      | --- | --- | --- |
      | Cache and locks | memory in front of the database | memory in front of Redis or Valkey |
      | Sessions | database | database, or Redis or Valkey |
      | Queue | database | Redis or Valkey, with separate workers |
      | Uploaded files | local disk | S3-compatible storage |
      | Database | one server | one primary with read replicas |

    - **Redis or Valkey is never required.** A small site needs only the server and its database.
    - **The memory layer is ours to build.** Laravel for Rust has a memory store and shared stores, but nothing that puts one in front of the other and keeps several copies in step.
    - **No stale pages:** the change log already numbers every content change in the same transaction (0002, Decisions 2 and 12, `seq`). Changes to roles, permissions and settings get a number the same way. A request reads the current number from the primary database before it uses anything in memory. If the number has moved, the copy reads what changed and drops only the entries that depend on it. This costs one small read per request, works on every database, and needs no timers or polling. It is how several copies keep the promise in Decision 47.
    - **What several copies need:** a shared database (PostgreSQL, MySQL or MariaDB), shared file storage, and the same app key. SQLite sites run as one copy, which still uses every core. The server refuses the `memory` driver for sessions, locks and rate limits when it is told that it runs as several copies.
    - **Jobs that must happen once:** only one copy runs migrations, and each scheduled task runs on one copy at a time.
    - **Hosted sites:** a site starts with one container (Decision 36), and larger plans allow more. Idle sites still scale to zero.
    - **Tested:** the test suite also runs two copies against each shared database, and checks that a change made through one is visible in the next request to the other. Speed is measured with a load test before we publish any number.
    - **When:** the drivers and the numbers for roles and settings come with the rest of piece 2, the page cache with piece 7, and several copies per hosted site with hosting.

### Hosting on componentor.com

33. **Control plane:** a separate service for accounts, organizations, billing, the marketplace, site creation and the capacity gate. *Why:* it keeps the multi-tenant business logic out of the CMS.
34. **Accounts:**
    - An account is personal or an organization.
    - Storage quota is **per account**, pooled across all its sites.
    - Organization roles (owner, admin, member, billing) are separate from per-site roles (admin, editor, author).
    - Anyone can create an account and reserve a site name before hosting opens (Decision 62).

    *Why:* the founder decided this.
35. **Plans (revised):** hosting is **paid only**. There is no free hosted tier and no trial. The way in is either buying hosting or self-hosting, which is free under MIT.
    - **Paid plans:** storage per account, with an upgrade path to larger plans.
    - **Trying it free:** the browser build is the free way to try Componentor. It runs entirely on the visitor's device and costs us nothing.
    - **Free accounts:** exist only for the marketplace (browsing, buying) and for managing self-hosted sites.

    *Why:* the founder decided this. It replaces the original 1–2 GB free tier.
36. **One or more containers per site (revised by Decision 76):** each website runs in its own containers, one to begin with (running `componentor-server` plus its plugins) on our own servers, with resource limits and network policies. *Why:* the founder's choice; it isolates tenants.
37. **Infrastructure (Approved):**
    - **Databases:** one database per site in a shared PostgreSQL cluster, each with its own credentials and backups.
    - **Media:** an S3-compatible object store, divided by account.
    - **Idle sites scale to zero** and start again on the first request, as an efficiency measure.

    *Why:* pooled quotas and isolation at a sustainable cost.
38. **Capacity gate:** new hosted sites are limited to what the cluster can hold. When it's full, purchase is paused until capacity is added. *Why:* the founder requires limiting users to server capacity.
39. **Alpha on componentor.com (revised):** the founder chose to publish directly on **componentor.com**, labelled "alpha", instead of beta.componentor.com. On 2026-12-21 the old componentor.com (a static `@componentor/fs` page) was taken down and replaced by the Componentor alpha. Only its Google Analytics tag was kept. *Why:* the founder's decision.
67. **Analytics asks first:** Google Analytics loads only after the visitor agrees. *Why:* the founder decided this. Details: 0003, Decision 47.
62. **Registering for a site:** people can register for a hosted site on componentor.com. Each new site gets its own name (slug) and its own subdomain. Accounts and name reservation are built before payment and automatic site creation. There is no limit on names, but hoarding them is not allowed: the system finds likely cases, and a person decides. *Why:* the founder decided this. Details: [0003](0003-accounts-and-site-names.md).
63. **Customer sites have their own domain:** they never live on componentor.com. The domain is **componentor.app**, bought on 2026-12-21. *Why:* the founder decided this. Customers' sites run other people's code, so a separate domain protects componentor.com's logins and reputation.
53. **No lock-in:** leaving is always possible and easy. *Why:* the founder decided this; trust is the product.
    - **Export everything, any time,** in one click: content, media, schemas, menus, users and settings (Decision 25).
    - **Move both ways:** hosted to self-hosted and back, including switching database engine.
    - **Licenses belong to the buyer:** purchased plugins and element packs keep working when self-hosted.
    - **The domain stays the customer's.**
    - **No hosted-only features:** self-hosted Componentor has everything. Customers pay for running it, not for unlocking it.

### CI

40. **Build matrix:** every change is built for every target, and tested on every database.
    - **Targets:** native server, `wasm32` and `wasm64` (browser), desktop, iOS, Android.
    - **Databases:** every test runs on PostgreSQL, MySQL, MariaDB (added in record 0002) and SQLite.
    - Any dependency that doesn't build on a target is rejected.

    *Why:* a rule that is only promised doesn't survive month 18.
59. **The repository is infrastructure-agnostic:** it contains no hostnames, registries, credentials or deploy logic for our own hosting. Its CI workflow runs the test gate (Decision 40) and builds the image; publishing the image and notifying a deployment are optional steps driven only by repository variables and secrets (`IMAGE`, `REGISTRY_USER`, `REGISTRY_TOKEN`, `DEPLOY_HOOK_URL`, `DEPLOY_HOOK_TOKEN`), skipped when unset. The deploy notification is a standard `workflow_dispatch` call carrying the image and tag, and it only runs after the test gate and the build have passed. Our hosted componentor.com consumes the project exactly like any self-hoster: how our own servers are set up is kept outside this repository. *Why:* the repository is public MIT code; forks and self-hosters get a working CI with nothing to strip out, and nothing deploys without every test passing on every database.

86. **No downtime: a site answers all the time while it changes.** This holds for publishing pages, templates and themes, for installing, updating, turning on and turning off a plugin, and for updating the CMS. *Why:* the founder decided this on 2026-12-26. People should dare to change and update at any time of day. **Details (Proposed, not yet seen by the founder):**
    - **What visitors see changes in one step.** A request is answered with everything old or everything new, never with a mix, and never with an error because something was being changed.
    - **Plugins and elements need no restart.** The new version is loaded and checked beside the old one. Then new requests get the new one, and requests that have begun finish with the old one. If the new one doesn't load, the old one goes on, and the page says why.
    - **Turning a plugin off** lets what it's doing finish. Its content stays, and pages that use its elements still answer.
    - **The CMS:** the new version starts beside the old one and shows that it works before it gets any visitors. The old one finishes what it has begun. This replaces the few seconds in 0012, Decision 14.
    - **Changes to the database** must work with the old version while it still runs: add first, remove later (Decision 82). Where a database has to hold back writing for a moment, saving waits. It doesn't fail.
    - **It's tested with visitors:** requests go on without a break during each kind of change, and none may fail.
    - **What this doesn't cover:** a computer that is restarted, a database that is down, and replacing the program or a container by hand with only one copy running.

83. **Everything has automated tests.** Code without tests isn't finished. *Why:* the founder decided this. Upgrades, rollbacks and other people's plugins are only safe when a mistake is caught before it's released.
    - **Unit tests** for every rule and function that makes a decision, next to the code.
    - **Tests of the whole:** storage and HTTP on all four databases (Decision 40), pages and scripts in real browsers, and attacks on everything that protects something.
    - **A fixed bug gets a test** that fails without the fix.
    - **Coverage is measured** on every change, and the build says which lines no test runs.
    - **Plugins too:** the plugin SDK comes with test tools, and our own plugins use them.

### Business model

41. **Revenue streams:**
    - **Marketplace commission (Approved):** 0% on a developer's first $10k of sales, then 15%.
    - **Hosted plans:** paid only, with larger plans and an agency tier for many sites (Decision 35).
    - **First-party premium plugins:** memberships, for example. The shop is free (the founder, 2026-12-30, [0019](0019-shop-and-marketplace.md)), and so are Forms, which comes with the CMS, and the builder (Decision 70); themes and element packs are sold in the marketplace.
    - **AI credits:** for users without their own AI subscription. Users who bring their own AI through MCP cost us nothing.
    - **Enterprise:** support contracts, managed self-hosting, SAML single sign-on.

    *Why:* the marketplace earns even from self-hosted sites.
42. **Trademark:** register "Componentor". *Why:* under MIT, the name is the main thing protecting the business. **How others may use the name and the logo** is in [TRADEMARK.md](../../TRADEMARK.md), which the founder approved on 2026-12-25. They aren't under the MIT License. The name isn't registered yet.

---

## Consequences

- **Constrained dependencies:**
  - Nothing goes into `componentor-core` unless it compiles to `wasm32` and `wasm64`.
  - Crypto uses pure-Rust libraries.
  - Core APIs avoid anything tied to one platform (UniFFI-friendly signatures).
- **The core is untouchable by platforms:** all outside effects go through ports, and each new platform means a new set of adapters, never core changes.
- **Plugin host on every platform:** the plugin host needs two backends (Wasmtime, and the browser's engine), and both must behave the same.
- **Slower continuous integration:** the matrix is large (five targets × three databases). Plan for caching and parallel jobs from the start.
- **Three admin UIs:** the admin exists as web components (web and desktop), SwiftUI and Jetpack Compose. Keeping it schema-driven is what makes three of them sustainable.
- **Sync shapes piece 2:** sync must be in the data model from the start, even though it ships later. That shapes IDs, timestamps and revisions in piece 2.
- **Beta dependency:** Laravel for Rust may introduce breaking changes until 1.0. The thin wrapping layer is mandatory.
- **We own wasm patches to a moving framework:** upstream went from 0.1.5 to 0.4.0 in about three weeks and replaced its database layer along the way. Every `git subtree pull` may conflict with our patches. Keeping each patch small and gated behind `cfg`, plus the `wasm32` CI build, is what keeps that manageable.
- **Commerce becomes load-bearing:** because the marketplace is the commerce plugin, the plugin API must be able to carry a full commerce system early.

---

## Build order

Each piece depends only on the ones before it.

**A thin version of pieces 3 to 7 comes first,** from setup to publishing, with AI editing ([0006](0006-dashboard-and-ai-editing.md), Decision 1). Then each piece is completed in this order.

1. **Foundation:** this record, the repository, continuous integration, and the first deployment (the alpha on componentor.com).
2. **Core kernel:** the data model, the storage port, permissions, and sync-ready IDs and revisions.
   - **Built first:** the storage foundation (record 0002, "As built").
   - **Then, before the rest of this piece:** accounts and site-name reservation on componentor.com ([0003](0003-accounts-and-site-names.md)). The founder moved it up. The later pieces don't change because of it.
3. **Sign-in to a site:** the sign-in methods in Decisions 32 and 66, sessions, roles. It builds on what 0003 establishes for componentor.com accounts. The setup wizard (Decision 77) comes with it, because it creates the first administrator.
4. **Core API:** the single API behind both the admin and MCP.
5. **MCP server:** verified against Claude, ChatGPT and Gemini.
6. **Admin UI:** the familiar layout and the design language, with Jobs and Event log (Decision 79).
7. **Content and public output:** posts and pages, media, SEO output, and statistics (Decision 78).
8. **Website builder and themes** (Decisions 70 and 71). The founder moved it up from last place, so plugins can add elements to a builder that already exists.
9. **Plugin sandbox.**
10. **Commerce plugin:** it also runs the marketplace (Decision 44).

---

## Open questions

1. **GitHub repository:** answered in [0008](0008-first-test-version.md), Decision 10. The old project is renamed and archived, and a new repository, empty and private, has the name `componentor/componentor`.
2. **Plugin names:** a name for the first-party shop. Not needed before piece 10.
3. **Full Laravel for Rust crypto audit:** the first pass is recorded in Decision 51. A full audit is still needed of sessions, cookies, encryption, signed URLs, CSRF, remember-me and the OAuth flow, recording every algorithm, key size and lifetime.
4. **Post-quantum DPoP:** swap in a post-quantum proof algorithm when one is standardized for DPoP (Decision 52).
5. **Early git history:** before publishing the repository, decide whether to squash or rewrite its early history to remove infrastructure references made before Decision 59.

**Resolved:**
- Decisions 12, 20, 27, 37, 41 and 47 were approved by the founder.
- Decisions 49, 50, 51 and 52 (including their details) were approved by the founder.
- Hosting for the alpha: it runs on our own servers. How they are set up is kept outside this repository (Decision 59).
- The Laravel CLI starter question is settled: use the official CLI starter (`laravel new --rust`) as the server's conventions.
