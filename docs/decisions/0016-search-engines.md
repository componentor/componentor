# 0016: Search engines and AI crawlers

- **Status:** The founder decided the main points in 0001, Decision 6, and in 0004, Decisions 18 and 21, and gave the list of what to build. The details here are ours and **not yet seen by the founder.**
- **Date:** 2026-12-28
- **Scope:** What a site made with Componentor says to search engines, to those who show a link that somebody shares, and to AI crawlers. From 0.5.0.

**How to read it:** **Decided** points come from earlier records and from the founder's list. Everything else is a recommendation with its reason.

**In short:** a site is easy to find with nothing to set up. Old addresses lead to the new ones, and `/sitemap.xml`, `/robots.txt` and `/llms.txt` follow what is published. Whoever writes can choose other words for a page, or keep it out.

---

## Decided

- When the address of a published entry changes, the old one leads to it. Taken off the site, it gives nothing away.
- A sitemap with every published language version and its alternatives, `robots.txt`, `llms.txt`, and structured data.
- Title, description and sharing picture of its own for each entry, all optional, with a preview. A switch that keeps an entry out, and one for the whole site.
- Everything in the dashboard is in the API and the AI tools too, with the same rights (0006).

## Old addresses

1. **What is kept is a place:** the last part of an address and the page it was under, for each language. When a page moves, the pages under it need no rows of their own: `/about/team` is found through the old place of `/about`. *Why not whole addresses:* one page with a thousand under it would write a thousand rows.
2. **The new address is looked up when somebody asks.** So any number of moves is one step, and there is no chain to repair.
3. **An address belongs to whoever is there now.** When somebody else publishes at an old address, it's theirs, and it stays so if they later leave it. The row is only marked, because pages that were under the old one can still be found through it.
4. **Only what visitors could see leaves an old address.** A draft that changes its address leaves none.
5. **A draft, something in the trash and something deleted answer as if they never were,** at the old address too. Published again, or brought back, the old addresses work again. What is deleted for good is forgotten.
6. **301, and no cache keeps it** (`no-cache`). *Why:* browsers otherwise remember a 301 for good, and point 3 couldn't be kept.
7. **It isn't history.** The rows have no versions and don't go into the change log. Undoing a change of address is a new change, which leaves an old address like any other.
8. **Addresses that changed before this version aren't filled in.** The history has them, but nobody can say which of them visitors ever saw.

## The lists

9. **All of them are made when somebody asks,** from what is published at that moment, with an `ETag`. *Why:* there is nothing to update, so nothing can be out of date. A part of the sitemap takes three queries and one for each level of pages above, and no page is read.
10. **The sitemap is in parts of 500 entries.** Up to that, it's one file. What is the same in several languages is always in the same part. *Why 500 and not the 50,000 that is allowed:* each answer stays small and quick on a small server.
11. **When it last changed** is when visitors last got something new. Work on a draft isn't in it.
12. **`robots.txt` keeps programs out of the dashboard, the API and the addresses for AI tools.** It hides nothing that a password doesn't already protect.
13. **`llms.txt`** has the title, the description, up to 200 pages and the 100 newest of everything else for each language, and a link to the sitemap. *Why not everything:* it's read from the top by a program that pays for each word.

## What a page says

14. **A title and a description of its own are fields that every content type has:** `search_title`, `search_description`, `search_picture` and `search_hidden`. *Why fields:* history, undo, drafts, translation, the API, the AI tools and backup already know them. They count when the entry is published, like the rest.
15. **Without them:** the title with the site's name after it, the start of the text, and the main picture. A title of one's own is shown as it is, without the site's name.
16. **Structured data says only what the site knows.** A post is an `Article`, everything else a `WebPage`, and the front page a `WebSite`. Pages under others have their way there (`BreadcrumbList`), with published pages only. *Left out:* the author, because writers haven't agreed that their names are shown, and a publisher, because the site doesn't know who that is.
17. **It's the only `<script>` on a page for visitors,** and it's data. Browsers never run it, and the page's policy still refuses every script. `<`, `>` and `&` are escaped in it, so no text can end it.
18. **`x-default` is the version in the main language,** or else the first there is.
19. **Kept out** is `noindex` on the page and in its headers. It's gone from the sitemap, `llms.txt` and the alternatives of its other languages. Visitors, menus and links aren't touched. *Why isn't it in `robots.txt`:* that would tell everyone the address, and a search engine that may not read the page never sees that it should leave it out.

## The whole site

20. **A page of its own under Settings:** a description for each language, the switch for a site that isn't ready, and how the front page can look, made by what makes it for visitors: a page that was chosen is shown with its own title and description.
21. **With the switch on,** every page says `noindex`, and there is no sitemap and no `llms.txt`. Programs may still read the pages, for the same reason as in 19.
22. **When the front page is shared,** it shows the first picture among the posts on it. *Why no setting:* there is nothing to set up, and a page that is chosen as the front page (0017) has a picture of its own.
23. **Those who write can see it, and administrators change it** (`manage_options`). It's seen at once, so an AI tool also needs what publishing takes: the site's switch, and its own. An AI in the browser, on somebody's own page, doesn't get this tool.

## Together with the front page and templates

- **A page that was chosen as the front page (0017)** is told as the site: `WebSite` beside `WebPage`. It says what somebody wrote for that page, or else what the site is about, or else how its text begins. It's in the sitemap once, as `/`, and pages under it have the site as their first step.
- **`/post` is in the sitemap** when it's an address of its own and there are posts. A list of posts names the lists in other languages, and a page its own translations.
- **A template (0005) changes nothing in what others are told.** All of it is made from the entry and the settings, and a test holds that. The list of posts keeps its picture for sharing with a template too, for a few more questions to the database there. Templates have none of these fields, are in no list and leave no old addresses.
- **AI tools read once which fields every type has,** as `every_type_has` in `get_site`, because they pay for each word.

## How it's stored

24. **The table `old_addresses`,** with nothing but places. An earlier version doesn't know it, so going back sets it aside for 30 days as 0010 says, and it's there again after the next update. Moves made in the meantime by the earlier version leave no old address. Those that both versions knew are right, because the present address is always looked up, and always comes first.
25. **The site's settings are one row in `options`,** as the design is. The fields are in the entry. An earlier version keeps both and shows neither.
26. **A backup has all of it.** Comparing a site with a backup leaves out old addresses: whoever misses an entry finds it by the entry.

## What waits

- Old addresses when the main language or the way of writing addresses changes (0004/D18). Neither can be changed in the dashboard yet.
- Pages as Markdown for AI tools, and archives and categories in the lists. They have no public pages today.
- A picture for the front page that somebody chooses.
- Telling search engines about a change at once. It would mean that a site calls others by itself (0008).
