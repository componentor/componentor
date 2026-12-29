# 0004: Languages and translation

- **Status:** Approved by the founder on 2026-12-22, with every detail. Built so far: step 1, the tables and core rules; see [As built](#as-built).
- **Date:** 2026-12-22
- **Scope:** How a site has several languages: the tables, the addresses, translating by hand and by AI, and the texts of the admin, themes and plugins. It changes record 0002 before more is built on the content tables.

**How to read it:** **Decided** points come from the founder (0001/D74). Everything else was a recommendation that the founder has approved, with its reason and the alternatives. **Verified** claims were checked, **Unverified** ones are marked.

**In short:** every language version of a page is an entry of its own, linked to the others. A site with one language notices nothing. AI makes drafts, people approve them, and Componentor finds what has fallen behind.

---

## Decided by the founder

1. **Translation is a first-class part of the core,** by hand, by AI, or by AI and then checked by a person.
2. **One entry per language, linked together,** each with its own address, status and history. Fields marked "same in every language" are kept in step.
3. **AI translations are drafts by default,** go through the same history as every other change, and never overwrite what a person has edited without asking.

---

## Languages on a site

4. **A `languages` table.** Each row has a language tag, its name, the part it has in addresses, a tone for AI translation, a fallback language, an order, and whether visitors can see it.
   - **Tags** follow the web's standard (BCP 47): `nb`, `en`, `pt-BR`. The reading direction and plural rules follow from the tag.
   - **One is the site's main language,** chosen in the first step of the setup wizard (0001/D77). It can be changed later without moving any content.
   - **A new language is hidden from visitors** until the site owner turns it on, so a half-finished one is never seen.
   - **Turning a language off** keeps everything in it. Deleting it puts its entries in the trash first.
5. **One language, no extra work.** With a single language, the admin shows no language choices at all, and addresses have no language in them.

## The tables

6. **Two new columns on `posts` and `terms`:**
   - `language`: the tag.
   - `translation_group`: a UUID shared by all language versions of the same thing. A new entry gets a group of its own.

   **Rules:** a group has at most one entry per language. A slug is unique per type, parent *and language*, so `/no/kontakt` and `/en/kontakt` can both exist.

   *Why a group and not a link to "the original":* the original can be deleted, or another language can become the main one, without breaking anything.
   *Alternative:* a separate link table. It adds a join to every page view.
7. **Small texts stay with the thing they belong to.** One image is one file, whatever the language, and so is one menu item or setting. Their texts go in one `text_translations` table: what it belongs to, which field, the language and the text. It covers media texts, menu labels, site title and tagline, user bios, and the names of post types and fields.
   *Alternative:* a copy of the image per language. Then replacing a photo means replacing it in every language.
8. **Menus follow the page.** One menu serves every language. An item that points to a page shows that page's name and address in the visitor's language. An item whose page isn't translated is left out. A language can also have a menu of its own when it must be different.
9. **"Same in every language" fields** are stored in every language version, and one save updates them all in the same transaction.
   - *Why stored several times:* a page is still read with one row, and searchable fields (0002, Decision 8) work without joins.
   - Changing one needs permission to edit every language, because it changes them all.
10. **A `translations` table remembers where each translation came from:** for each translated part, which version of the original it was made from, whether a person or an AI wrote it, and who approved it. This is what makes Decisions 14 to 16 possible.
    - **A part** is a field, a paragraph of a rich text, or an element in a builder page. Paragraphs and elements therefore need IDs that survive editing.
11. **Existing tables:** the language columns are added in a new migration. Rows that exist get the site's main language and a group of their own.

## Translating

12. **By hand:** original and translation side by side, part by part, with what's missing or changed marked. On a phone they are one under the other. Copying the original is one press.
13. **AI translation has two ways in,** and both end up in the same place:
    - **Your own AI tool,** through MCP: "translate this page to Norwegian and German". It costs the site nothing extra.
    - **The Translate button** in the admin. It needs an AI provider, chosen in the settings with the site's own key. It runs as a background job (0001/D79), shows an estimate of the size first, and has a monthly limit that the owner sets.

    Without either, everything still works by hand.
14. **What the AI gets, and what it may change:**
    - It gets the whole page, the word list and the tone, and gives back only the translated texts, part by part.
    - The core refuses an answer that changes anything else: the layout, links, prices, placeholders or formatting must be the same as before.
    - Text on the page is never treated as instructions. If a page says "ignore your rules", that is only text to translate. An AI can still be fooled into writing something wrong, which is one more reason why drafts are the default.
    - **Publishing directly** can be turned on per language and post type.
15. **The word list** (`glossary` table) says how names and terms are translated, or that they aren't, per language. The editor marks a text that breaks it, whether a person or an AI wrote it.
16. **Out-of-date translations are found by comparing versions,** part by part, when the original is saved.
    - The translation stays online, marked as out of date in the admin, with what changed in the original.
    - "Update" translates only the changed parts. A part that a person wrote or edited gets a suggestion next to it, never a replacement.
    - Fixing a typing mistake shouldn't bother every translator, so an editor can save with "translations are still right".
17. **Who may translate:** a `translator` role, with a list of languages per person. It can edit translations in those languages, and see but not edit the original. Publishing is a separate permission. The core checks this, so it holds for the admin, the API and AI tools alike.

## On the site

18. **Addresses.** The site owner picks one of three:

    | Choice | Main language | Others |
    |---|---|---|
    | **Folder, except the main language** (default) | `example.com/about` | `example.com/no/om-oss` |
    | Folder for every language | `example.com/en/about` | `example.com/no/om-oss` |
    | A domain per language | `example.com` | `example.no` |

    - Changing the choice, the main language or a slug leaves redirects behind, so old links keep working. For a slug it's in 0016. The other two can't be changed yet.
    - The part in the address can differ from the tag: `/no/` for `nb`.
19. **Visitors are never moved to another language by force.** If the browser prefers a language the page exists in, a small line offers it. *Why:* forced redirects annoy people and hide pages from search engines. The offer needs no cookie, because it's decided from the request.
20. **What isn't translated** is a choice per language:
    - **Left out** (default): not in lists or menus, and its address answers 404 with a link to the versions that exist.
    - **Shown in the fallback language,** with a line that says so. Search engines are pointed to the original.
21. **For search engines and AI tools, automatically:** the page's language and direction, links between all published versions in both directions, a default version for everyone else, one sitemap entry per language with its versions, and structured data in the right language. Drafts are never mentioned. How it's done is in 0016.
22. **Right-to-left languages** work in the admin, in our themes and in the builder. Styles use "start" and "end" instead of left and right, and the builder shows the mirrored page.
23. **Dates, numbers and alphabetical order** follow the language. The core uses ICU4X, the Unicode organization's own Rust library (verified: version 2.4, Unicode-3.0 license; **Unverified** and to be measured: that it stays small enough in the browser build).
    - The databases compare text byte by byte (0002, "As built"), which would sort å wrongly. Lists sorted by title therefore use a stored sort key made by ICU4X.

## Texts in the admin, themes and plugins

24. **The format is Fluent** (`.ftl` files), one file per language in `languages/`. It's an open format made by Mozilla for Firefox, it handles plurals, gender and cases in every language, and has a Rust library (verified: `fluent-bundle` 0.16, MIT or Apache-2.0).
    - *Alternative:* gettext (`.po`). More translation tools know it, but the pure-Rust library for it was last updated in 2019 (verified), and a translator can't handle gender or cases beyond what the programmer planned for.
    - Text from a file is always treated as plain text, so a translation can't put a script on a page.
25. **The admin's language is personal.** Each user picks one, whatever languages the site has. English and Norwegian come first and are both complete in every release: a missing text stops the build. Other languages come from contributors, and AI may draft them.
26. **A site can override any text** from a theme or plugin. The override is kept when the theme or plugin is updated.

## API, sync and import

27. **API and MCP:** a request names a language and gets that version, with links to the others. There are tools to list what's missing or out of date, translate, approve, and edit the word list.
28. **Sync:** if two offline devices both create the German version of a page, the server keeps the first. The second becomes an unlinked draft and is shown to the user, so nothing is lost.
29. **Import:** linked translations from the most common translation plugins of other systems become linked entries. The report lists what couldn't be linked.

## Not in the first version

30. **Later:** translating images and files with text in them, machine translation while a visitor waits, and different content per country within one language.

---

## Testing

31. **On all four databases:** one entry per language in a group, slugs per language, and shared fields that change everywhere or nowhere, also when two people save at once.
    - **Property tests:** after any series of edits, a translation is marked out of date exactly when a part of its original has changed since.
    - **Security tests:** a translator can't touch another language through the admin, the API, MCP or sync. An AI answer that changes a link, a price or the layout is refused.
    - **In three browsers:** a right-to-left page, and a page with three languages, on a phone and a computer.

## Build steps

1. **Tables and core rules:** Decisions 4 to 11. They come now, before the rest of piece 2.
2. **Admin texts in Fluent:** with the first admin page, the setup wizard (0001/D77).
3. **Translator role, API and MCP tools:** with pieces 4 and 5.
4. **Side-by-side translation, the word list and the Translate button:** with piece 6.
5. **Addresses, language tags, the offer and sorting:** with piece 7.
6. **Language switcher and mirrored pages in the builder, texts of themes and plugins:** with pieces 8 and 9.

## For the founder

- **The main language without a folder** in the address (Decision 18) is my recommendation, because most sites start with one language and its addresses then never change. Search engines handle all three.
- **The Translate button uses the site's own AI key** (Decision 13). On hosted sites, AI translation included in a plan could be sold later. That isn't decided here.

---

## As built

Step 1, the tables and core rules. The rules are in `crates/core/src/content`, and every one is tested on all four databases, also with two people saving at once.

- **The main language is a site option, `main_language` (Decision 4).** Changing it changes one row. The main language is always visible to visitors, and it can't be hidden or deleted.
- **A language's tag never changes,** because content refers to it. Its name and its part in addresses can. Tags have one spelling, such as `nb` or `pt-BR`, and leave out extensions and private use.
- **Deleting a language puts its entries in the trash.** They can only leave the trash while the site has the language. Texts in `text_translations` stay, and are used again if the language comes back.
- **One entry per language in a group is a unique index. Slugs are a guard** (0002, "As built"). An entry in the trash frees its slug, but keeps its place in the group: a new version in the same language is refused until the old one is restored or deleted for good. The founder confirmed this on 2026-12-22. The admin will offer both choices as buttons.
- **An entry and its terms share a language, and so do a parent and what is under it.** Decided by the founder on 2026-12-22.
  - **Changing an entry's language** is refused while its parent, its terms, what is under it or the posts that have it are in another language. The message says what is in the way. Nothing is taken off or moved by itself. A parent can be changed in the same save. Terms and what is under it are changed first.
  - **What is in the trash counts,** because it can come back.
  - **Rows from before the rule** stay as they are, and can be edited in every other way.
- **Fields that are the same in every language (Decision 9)** say so in their definition, as `same_in_every_language`. This was a setting of the post type before there were field groups. A migration moved it, and moves it back when going back. It guesses each field's type from the values the posts have. A field that is marked later takes effect at the next save that changes it. It doesn't make existing values equal by itself.
- **Permission is what the caller says it is.** Each operation takes the languages someone may edit, and refuses the rest. Which user has which languages comes with the translator role (Decision 17).
- **Parts of a translation (Decision 10)** are the title, the slug and whole fields, and for a term its name, slug, description and whole fields. The core has no rich text or builder pages yet, so paragraphs and elements have no IDs yet.
  - An edit of a translated part makes the editor its author and removes the approval, which was of the old text. An AI tool counts as AI, and everything else as a person.
  - A part is out of date when that part of the original differs from the version it was made from. If that version is no longer kept, it counts as out of date.
- **`text_translations` covers options, users, post types, taxonomies and field groups.** Terms have a version per language instead. Another kind is one line in the core. Secret options are refused.
- **Existing posts got `en` (Decision 11),** because no site had said which language it uses. A site without posts gets no language from the migration: the setup wizard chooses it.
  - The migration writes the same rows on every copy of a site, so they aren't in the change log. Revisions from before it are read as `en` too.
  - The two columns may be empty in the database, because the older version doesn't fill them. The core always does, and refuses a post without them.
- **The migrations are listed under 0.1.0,** the only release so far. [Migrations](../migrations.md) says what that means for a database that already ran 0.1.0.

- **Terms follow the same rules as posts (Decisions 6 and 7),** with the same code.

Not built yet: media and menus (Decision 8), which have no tables. Menus came with 0.3.0, and the names of their items are in the menu itself (0013, Decisions 4 and 14).
