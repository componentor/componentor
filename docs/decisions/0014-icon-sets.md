# 0014: Icon sets

- **Status:** The founder asked for it on 2026-12-28: people must be able to import icon sets of their own. The details are ours and not yet seen.
- **Date:** 2026-12-28. True from 0.4.0.
- **Scope:** The icons that a site can use, wherever it uses them: the built-in ones and those that people bring.

**How to read it:** **Decided** points come from the founder or from earlier records. Everything else is a recommendation with its reason.

**In short:** the built-in icons are the first set, and a site can have more. They come in as SVG files or as one ZIP file. What was sent is never kept: the server reads the shapes and the colors, and writes the icon anew from those.

---

## Decided

- People can bring icon sets of their own (the founder, 2026-12-28).
- Our own icons come first, and nothing is drawn with emoji (0001, D61).
- An AI tool has no more rights than the person that it acts for (0006).

## What there is

1. **One library of built-in icons, for menus and for pages.** It has 102 icons, in `crates/core/icons`, with names and search words in English and Norwegian. *Before:* the menus and the website builder each had one while they were being made, and some icons were in both with different drawings.
2. **A set belongs to the site, not to a menu or a page.** It has a name and up to 1,000 icons, and a site has up to 50 sets. Each icon has an id that stays, so a menu or a page keeps its icon when a set gets another name, or when an icon gets a newer drawing. The sets are in two tables, `icon_sets` and `icons`, with history like everything else. *Alternative:* the files in the media library. It has pictures of any size with copies for screens, and an icon is a part of the page itself, so that it can have the color of the text.

## Reading what people send

3. **The file is never kept and never sent to anyone.** An SVG file goes through the same strict reader as the drawings in the media library (0009). From that, an icon is made from a short list of shapes, with a short list of attributes, each with values that are checked. That is what is stored, as data and not as text with tags. The text for a page is made from it each time, and what is in a backup or in the database is checked the same way.
4. **What can't be an icon is left out, and the rest comes in.** Scripts, event attributes, links, outside addresses, entities, HTML inside, pictures, text, and effects such as blur: the file isn't repaired, because then it would look different from what the person expects. The answer names the files and says why.
5. **Styles are read and not kept.** Many programs write colors as a style inside the file. The reader takes the colors from it, as attributes.
6. **There are limits for everything.** A file is at most 128 KB, with 1,000 parts and 32 levels. At once: 1,000 files and 16 MB, and 32 MB unpacked. Reading is stopped after a while, and two people's files are read at the same time. The paths in a ZIP file aren't used, only the last part as a name, and a ZIP file inside another isn't opened. *Differs from pictures:* they are read in a program of their own (0009). Here the files are small and there can be a thousand of them, so they are read in the server itself.
7. **Names come from the files.** `arrow-left.svg` is "arrow left". In one import, two with the same name and different drawings can't both come in, so the second is left out and named.

## How they look

8. **One color becomes the color of the text, and several stay.** So line icons and filled icons follow light, dark and the look of the site. Each icon keeps its own frame (`viewBox`) and says itself how it's drawn, so the style for our own icons doesn't change it. Names inside an icon, for example of a gradient, are made anew for each place on the page, so that two icons never take each other's.

## Who may do what

9. **Those who edit everyone's pages add, rename and delete.** These are the same people as for menus. Others who write may see and use the sets. An AI tool with the right to write may add icons and rename a set. It can't replace a drawing, because visitors may see it at once, and it can't delete, because that is for good. Everything is in the log.
10. **An icon with the same name takes the place of the one that was there.** This is how a newer version of a set comes in: the same ZIP file once more changes what is new, and the menus and pages follow.
11. **Before something is deleted, the page says where it's used:** in which menus, and in which pages and posts, also those that aren't published. It's deleted all the same if the person wants that. Then the words are left: an item in a menu shows its name, a button its text or what it's read aloud as, and an icon on a page its description. Nobody ever sees a broken mark.
12. **An icon that is gone stops nobody.** The element keeps its id. So a page with it can still be saved, published and brought back from its history, and whoever builds it sees "The icon is deleted" and chooses another. *Differs from pictures (0009):* an element with a picture that is gone is taken off when the page is published. A button without its icon is still a button. An id that never was an icon is refused.

## On pages

13. **An element names an icon as an item in a menu does,** in the setting `icon`: the name of a built-in one, or the id of one of the site's own. So it's the same in the code, over the API and for AI tools, and the format of pages hasn't changed. How it's drawn is looked up when the page is shown, so another drawing is on every page at once. In the API, an entry has `icons` beside `pictures`.
14. **Which pages have which icons is in the index that pictures have** (0009, Decision 25). It's written with the page, for what is live and for what is being worked on.

## Where people meet it

15. **Under Media, in "Icons",** and where an icon is chosen, for an item in a menu and for an element in the builder. Files can be dropped in all of them. A ZIP file becomes a set with its name, and loose files go in "My icons". The sets of the site come first, and then the built-in icons: whoever brought icons wants those, and there are 102 of the others. A search looks in all. When some files were left out, that is said mildly beside what came in, because it went well.
16. **The API and the AI tools do the same.** `/api/v1/icon-sets` takes icons as SVG text, not as ZIP files. The AI tools are `get_icons` and `save_icon_set`.

## Going back

17. **0.3.1 can be put back.** It doesn't know the sets, so they and their history wait in the database until the next update (0013, Decision 16). An item with an icon of one's own is without it there. The rows of the index say meanwhile that they point at pictures, because that version can't read them otherwise. If a page is saved there, its rows come back when it's saved in the new version.

## What waits

- Sets that plugins and themes bring.
