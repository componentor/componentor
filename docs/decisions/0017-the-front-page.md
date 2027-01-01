# 0017: The front page

- **Status:** Asked for when 0.4.0 was tried by hand: somebody had built a page and published it, and `/` still said "Nothing here yet". What it must do is decided. The details are ours and **not yet seen by the founder.**
- **Date:** 2026-12-29. True from 0.4.0. Changed on 2026-12-31: a page can be chosen before it's published, and shows no address of its own (points 12 and 21 to 25).
- **Scope:** What visitors get at the address of the site itself, and where the newest posts are when that is a page.

**How to read it:** **Decided** points were given with the task or come from earlier records. Everything else is a recommendation with its reason.

**In short:** the front page is the newest posts, as before, or a page that somebody chose. It's one press where the page is built, in the list of pages or in the settings. If that page isn't there, or isn't published yet, visitors get the newest posts, and never an error.

---

## Decided

- **A front page needs no address of its own** (the founder, 2026-12-31: "root pages should not need a slug"). Nobody has to publish it somewhere else first.
- The front page is the newest posts or a page that is published, in each language with its own translation.
- The page's own address leads to `/`, and links, menus, the canonical address and `hreflang` say `/`.
- If the page is unpublished, put in the trash or deleted, the newest posts show again. The person is told before it happens.
- Those who may change the site's settings choose it. The API and the AI tools can do the same, with the same rights (0006).
- When templates come in 0.5.0, a page that was chosen wins over a template for the front page.

## What is kept

1. **One setting, `front_page`, with the translation group of the page.** An item in a menu keeps a page the same way (0013). So there is nothing to choose for each language, and a new translation is the front page in its language as soon as it's published.
2. **No migration.** The setting is a row like the design. It's in the history, in the Event log ("Changed what the front page shows") and in every backup.
3. **"The newest posts" and "nobody has chosen" are two things.** They look the same to visitors. Only the second one makes the dashboard offer the first page (point 11).
4. **The choice stays when the page goes.** If the page is published again, it's the front page again. A page that is deleted for good leaves an id that nothing has any more. It says nothing about anyone, so nobody cleans it up, and it's gone with the next choice.

## Addresses

5. **The newest posts are at `/post`,** and in Norwegian at `/nb/post`, whenever a page is the front page in that language. *Why:* each post is under it already, as `/post/our-bread`. The name of a content type can't be the address of a page, so nothing can be in the way on any site. *Alternatives:* `/posts` or `/blog` can be a page that exists, and a word in the site's own language would have to be moved when somebody renames it. If types get addresses of their own later, this one follows along.
6. **There is one address for one thing.** Without a chosen page, `/post` leads to `/`. With one, `/?older=…` leads to `/post?older=…`, so links to older posts that others have kept still work. All of these are 301 with `no-cache`, because browsers otherwise remember a 301 for good, and somebody can choose again tomorrow.
    - **Links that somebody wrote before say `/` too.** A link in a text, on a button or in a menu is an address, and stays as it was written. When visitors get the page, one that leads to the chosen page's own address is made to say `/`, also with a `#` or `?` after it. When something else is chosen, it's right again by itself.
    - **Whoever looks for a page to link to** finds the chosen one once, by its title or as "Front page", with `/`. The newest posts are there too, with `/post`.
7. **Pages under the front page keep their addresses.** With `/welcome` as the front page, `/welcome/team` is still there. *Why:* otherwise a choice would move many addresses at once, and two pages could end up in the same place.
8. **A language where the page isn't published shows its newest posts.** *Why not the main language's page:* the address says which language it is, and nobody should get another one there.
9. **A menu that nobody chose gets "Posts" at the end** when a page is the front page and there are posts. *Why:* otherwise nothing on the site leads to them. In a menu that somebody made, `/post` is an address like any other.

## Where people choose it

10. **In three places, with the same words:** in what is known about the page in the builder, in the row's menu in the list of pages, and under Settings, "Front page". The list marks the page that is the front page, with a small house and the words. Settings also shows what visitors get now in each language, and where the newest posts are.
11. **The first page that is published is offered.** "Should 'Welcome' be the front page?", with "Use as the front page" and "Keep the newest posts". It's asked in the builder and in the list, however the page was published, as long as it's the only published page and nobody has chosen. An answer is kept, so it's asked only once.
12. **A page can be chosen before it's published** (changed on 2026-12-31). It then says "The front page isn't published", and that visitors see the newest posts until it is. Settings and the list have drafts among the pages to choose. *Before,* only a published page could be chosen, because pressing the button would otherwise seem to do nothing. But then a front page had to be published at an address that it wasn't for, and be moved from there. What the button did is said now.
13. **Before the front page is taken off the site or put in the trash, a page asks,** names it and says what visitors get instead. It's asked by the server, so it's the same with and without scripts, from the builder and from the list, also for many at once. Deleting for good asks already, and now says so too when the page was chosen.
14. **It counts at once,** and isn't a part of the page's draft. In the builder, nothing is loaded again and the steps to undo are kept. Other open windows follow.

## Before it's published, and its address

Added on 2026-12-31. The first of them is what the founder asked for. The others are ours.

21. **The page shows the address of the site instead of a field to write in,** as soon as it's chosen: `example.com`, or `example.com/nb` in another language. The site still makes one from the title inside, as for any page. So the pages under it have theirs (point 7), and it has a place when another page is chosen. Then the field is there again, with that address. Something can be wrong with it, such as that another page has it. Then the field is shown, or nobody could mend it.
22. **Whoever may publish the page publishes it,** also when they may not choose the front page. *Why:* somebody who may has chosen it already, and a translation has always worked this way (point 1). The builder tells everybody who works on the page that it's chosen.
23. **A page that visitors have isn't taken from them without a word.** When the one that is chosen isn't published where another page is the front page now, a page asks first, as in point 13. It names both, and says that visitors see the newest posts until the new one is published there. That's so in the builder, in the list and in the settings. *Alternative:* keep showing the old one until then. It would take a second thing to keep, that an older version doesn't know, and "what is the front page" would have two answers.
24. **It needs no title and no heading either** (2026-12-31). It's the site, so it's called what the site is called: in the window, in search engines and where somebody shares it. The address that is kept for it comes from its title, its first heading or the name of the site, whichever is there first, and is made free like every other. How a page without a title is called elsewhere is in [record 0005](0005-website-builder.md).
25. **In the API and for AI tools,** a draft is chosen in the same way, with the same rights. The answer has the page with its status, and what visitors get now in each language. `choose_front_page` also says in words that visitors get it when it's published. It doesn't ask first, but its description says what happens.

## The API and AI tools

15. **`GET` and `POST /api/v1/front-page`.** A change takes the id of a page in any language, or `null`, and the version that was seen. When somebody else was first, it answers `read_again`, as for the design.
16. **`choose_front_page` for AI tools,** and `get_site` says what it is now. Visitors see it at once, so it takes what publishing takes: the site's own switch and the permission of the connection, and a person who may change the settings. What an AI reads about all tools stays under the same limit, because what several settings of a style have alike is said once now.
17. **`trash_content` says no the first time when it's the front page,** and asks the tool to tell the person. With `sure` it's done. *Why not in the API too:* a program that calls it has nobody to tell, and `GET /front-page` says it.

## Together with other work

18. **Templates (0005, 0.5.0).** The order at `/` is: the page that was chosen, inside the template for pages (`single`). Without one, the newest posts, inside the template `list`. At `/post`, the newest posts are inside `list` too. So `list` is the look of the list of posts, wherever it is. In the rules of a template, `front` means whatever is at `/`: a header that is only for the front page then shows on the chosen page, and not at `/post`.
19. **Search engines (0016, from 0.5.0).** The sitemap gets `/` instead of the page's own address by itself, because all addresses are made in one place. `/post` is in it too from 0.5.0, when there are posts there.

## Going back

20. **0.3.1 can be put back.** It doesn't know the setting, leaves the row alone, and shows the newest posts at `/` and the page at its own address. The choice is there again after the next update. While both run side by side during an update, each of them answers with what it knows, and nobody gets an error. **0.4.0 to 0.8.0 know a page that is chosen and isn't published,** because one could always be taken off the site afterwards. `/post` isn't there in 0.3.1.

## What waits

- Choosing a list of another type as the front page, and lists of other types at `/type`. That comes with the templates.
- A feed for news readers. The site has none so far, so there was nothing to move. When it comes, it belongs under `/post`.
