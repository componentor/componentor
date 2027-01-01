# 0013: Menus

- **Status:** The founder decided the main points in 0001, Decision 24, and in 0004, Decision 8. The details here are ours and **not yet seen by the founder.**
- **Date:** 2026-12-25, and 2026-12-28 for the simpler page Menus in 0.4.0 (Decisions 24 to 31) and everything that an item can have (Decisions 32 to 43)
- **Scope:** What a menu is, where it shows, who may change it, the page Menus in the dashboard, the API and the AI tools. For version 0.3.0, and 0.4.0.

**How to read it:** **Decided** points come from earlier records. Everything else is a recommendation with its reason.

**In short:** a menu is a tree of links with a draft and a published version, like a page. An item that points to a page follows it. The site has two places for menus, the header and the footer. The header shows the site's pages by itself until somebody chooses a menu.

---

## Decided

- A menu is a tree of items, edited by dragging, with buttons for touch and the keyboard. Themes declare where menus go (0001/D24).
- One menu serves every language. An item points to a page in the visitor's language, and is left out where the page isn't translated. A language can have a menu of its own (0004/D8).
- Every operation is one thing behind the dashboard, the API and the AI tools (0006).

## What a menu is

1. **A menu has a draft and a published version.** Visitors see the published one until somebody publishes again. *Why:* pages work like this, and it's what lets an AI tool prepare a menu, show it, and leave the decision to a person.
2. **An item is one of four things:** an entry of the site (a page, a post or any other type), the front page, an address of one's own, or since 0.4.0 only a heading (Decision 33).
   - **An entry is followed.** Its title and address are looked up each time a page is shown, so a new title or a moved page is right at once. The item means the entry in every language, not one of its versions.
   - **Addresses of one's own** can be `https`, `http`, `mailto`, `tel`, or a path on the site. The rule and the code are the ones for links in a text. Everything else is refused. The rule is asked when an address is shown too, because a restore or an import can bring anything.
   - **Categories and archives wait.** They have no public pages today, so an item would lead nowhere.
3. **Visitors never get a dead link.** An entry that is a draft, is in the trash, is deleted or isn't translated is left out. The items under it take its place, because their pages are still there. The dashboard says at each item why visitors don't see it.
4. **An item can have a name of its own in each language.** Without one, an entry has its title and the front page is called "Home" in the visitor's language. An address of one's own must have at least one name. The dashboard shows the name that visitors see, with "Front page" as the small line below it.
   - **A missing translation:** an entry shows the title of that language's version, never a name from another language. An address shows the name of the main language, or else the first there is. *Why different:* the entry has a right answer, and for an address a name in another language is better than no link.
5. **Three levels, and 200 items.** More levels can't be used well on a phone, and most designs have no place for them.
6. **"Open in a new tab" is a choice, and off.** *Changed in 0.4.0:* it wasn't there at first, because a tab that visitors didn't ask for takes away the way back, above all for people who can't see that it happened. The founder asked for it. So visitors are told: a small arrow after the name, and "(opens in a new tab)" for screen readers. The link has `rel="noopener"`.

## Where menus show

7. **The places are declared in one list** in the core (`content::menu::LOCATIONS`), today *Header* and *Footer*. A theme brings its own list later (0005). What was chosen for a place that the site doesn't have at the moment is kept.
8. **Each place says what it shows when nobody has chosen.** The footer shows nothing. The header shows up to 8 published pages that aren't under another page, as it did before there were menus. *Why:* a new site has a working header from the first page on, and no site loses its header with this version. The dashboard shows this as a choice of its own, "The site's pages", next to each menu and "Nothing".
9. **A menu that isn't published yet, or is in the trash, doesn't count.** The place then shows what it does when nobody has chosen.
10. **Choosing a menu for a place is seen at once,** so it takes the right to publish. So does everything else that visitors see at once: moving a menu that shows on the site to the trash, and bringing it back.

## Who may do what

11. **Whoever edits everyone's pages edits menus:** editors and administrators. The rights are `edit_others_pages`, `publish_pages` and `delete_others_pages`. *Why not `edit_theme_options`,* which administrators have: an editor who publishes a page also has to get it into the menu, and existing sites would need new rights in their roles.
12. **An AI tool may do what its person may, and what its connection was given,** as with pages: read, write in the draft, publish and place menus, and move them to the trash. Publishing also takes the site's own switch. Deleting for good and throwing a draft away are for people. It can undo only what it did itself.

## How it's stored

13. **The tables `menus` and `menu_locations`.** *What differs from 0002/D4:* that record has a third table, `menu_items`. The items are now a document in the menu, as the elements of a page are. *Why:* a menu needs two whole versions of its tree. A change of a tree is one thing, and must never be half there. With one row, versions, undo, the change log, backup and conflicts work as they do for pages, and a visitor's page needs one row and not a hundred.
14. **The names of items are in the item,** and not in `text_translations` as 0004/D7 says. A translated name has to wait for "Publish" like the rest.
15. **Changes are put together by item.** Whoever saves says which version they saw. What others did to other items since stays. If two people changed the same item in different ways, nothing is written, and the second one reads it again. Undo works the same way, so it keeps what came later. A window that is open stays about what was there when it opened: the person sees what the other one wrote, and chooses.
16. **Going back to 0.2.0** sets the tables aside for 30 days. The history of menus is set aside too, in `changes_for_later` and `revisions_for_later`, because 0.2.0 can't read a change of something it doesn't know. Later versions with new kinds of things can use the same two tables. The header then shows the site's pages.

## The page Menus

17. **The list is flat, with indents.** Dragging sideways chooses the level, and a copy of the item follows the pointer. A line shows where it lands.
18. **Everything works without dragging:** the arrow keys on the handle, and "Move up", "Move down", "Move in" and "Move out" in each item's menu. All of it is also a plain form, so it works without scripts.
19. **Every step is saved at once in the draft,** and can be undone. Others who have the page open see it.

### Simpler, since 0.4.0

The founder tried it and said that it must be simpler to use, also on touch devices: a + button above and below the tree, a way to duplicate, and an easy way to change which page or type an item is. So the page changed.

24. **The tree is the page.** The section "Add to the menu" with its list of checkboxes is gone. A way to add is right above the tree and one is right below: the upper one adds first, the lower one last. An empty menu is one large way to add. *Why:* what one adds is seen where it lands, and there's one thing to look at.
25. **One window to choose in, for everything.** It has one field that finds pages, posts and other content, and takes an address when that's what was typed. One press adds, and the window stays open, because a menu is mostly filled with several things in a row. The next goes after the one before it. *Why no checkboxes:* they made every single addition two steps, and hid where it would go. Enter does the next thing: from an address to its name, from the name to the menu, and back to the search field. The window asks the database about all content types in one question, so it opens as fast on a site with many of them.
26. **What an item leads to is changed in the same window.** Any kind becomes any other, and the item keeps its id, its place, what is under it, and its settings. A name that somebody wrote stays. Without one it follows the new page, and an address gets the name that the item showed until then. It's saved with the rest of the item, so it's one change and is undone as one.
27. **Without a name of its own, an item says so:** the title stands there as its name, with "Follows the title" and a button to write another. An empty field looked like something that was missing.
28. **Items and whole menus can be duplicated.** A copied item is right after the first, with everything under it. A copied menu is a draft with a name of its own, and shows nowhere. *Why:* it must never change what visitors see. The core does it (`copy_item` and `copy`), and copies get new ids. An AI tool does the same by sending items without their ids, so it needs no new tool.
29. **Touch comes first.** Everything to press is at least 44 pixels. The handle drags at once. Holding a finger on the rest of the row lifts it, and until then the finger scrolls the page. The ghost is above the finger and says in words what the item lands under, that item has a frame, and a line shows where.
30. **What was just done can be taken back where it's said,** and something new shows itself: the page goes there, and marks it for a moment.
31. **What a person does on the page goes in the order that they did it.** One queue sends everything, also a form or a link that leads to another page. *Why:* browsers stop the requests of a page as soon as it's on the way to another. The page took that for a lost connection and showed itself again, and that stopped what the person had pressed: "Publish" right after a move could do nothing at all. A form's version is read when it's its turn, so it's about the menu after the person's own changes.

### Everything that an item can have, since 0.4.0

The founder asked for wide panels, an icon for each item, links in a new tab, and a choice of who sees an item. All of it is one shape in the core (`content::menu::Extras`), with one place that reads it, merges it, checks it and stores it.

32. **The window shows all that an item can have:** its name and "Leads to" first, then how it opens, its icon, a new tab and who sees it. It scrolls when it must, and its buttons stay in sight. *Why not behind "More choices":* it was so at first, and people who looked for an icon or for who sees an item didn't find them.
33. **A heading leads nowhere,** and gathers what is under it. For visitors it's a button when it opens something, and plain text in a panel, in the phone's sheet and in the footer. One with nothing under it isn't shown, and the dashboard says so. It must have a name.
34. **An item on the first level says how it opens:** as a list, or as a wide panel. In a panel, each item under it is a column, with its name as the heading, and those under that are its links. Items next to each other with nothing under them and no picture share a column, so that a few short links don't stand each at the top of an empty one. The three levels stay. *Room for more:* "How it opens" is a word in the item, so a panel made in the page builder can be a third answer. A version that doesn't know the word shows a list.
35. **A panel is one of the browser's popovers, like a submenu.** It opens by pressing and by keyboard, Escape closes it and the focus goes back, and it needs no scripts. It's as wide as the header, stays inside the window, and scrolls when it's higher. It doesn't open when the mouse passes, because submenus don't. The footer has no panels.

    On phones, and where the menu is a button, it's a part of the sheet, with descriptions and without pictures. In the sheet, each item on the first level with others under it opens and closes. It starts closed, except the one with the page that the visitor is on. It's the browser's own `details`, so it needs no scripts either. *Why only the first level:* closed, the whole menu fits on a phone's screen. What is inside is short enough to be seen at once, with the column titles in bold.
36. **An item can have a short description, in each language, and a picture** from the media library. Panels show both, and lists neither. So the window only asks for them at an item inside a panel. What an item had before it was moved out is kept, and is there again when it's moved back. The window that chooses a picture takes a new one too, by a button or by dropping a file, with the same rights and checks as the library. *Why:* an empty library was a dead end. Pictures are loaded when the panel opens, and have their size, so nothing jumps. A picture that a menu uses counts as used in the library. One in the trash is left out.
37. **An item can have an icon,** one of 102 that we drew, or one that the site has brought itself (0014). They are chosen from the drawings, with a search that knows other words for each in both languages. "Show only the icon" keeps the name for screen readers and as a tip, and the phone's sheet shows it. *What is left out:* the marks of social networks and other companies. They are trademarks with rules of their own, so we don't draw them.
38. **Nothing is sent to a site that doesn't use it.** The style for icons, headings and panels is only on a site whose menus have one of them. A page has the shapes of the icons that it shows, and no others. An icon that is deleted leaves the name of the item, also when it showed only the icon.
39. **Each choice of an item is merged by itself.** Two people who change the icon and the description of the same item both keep what they did, and each language of a description is one thing too.
40. **An item says who sees it:** everyone, only who is signed in, only who isn't, or who has one of the chosen roles, the site's own too. What is under it is hidden with it, and doesn't take its place. The window says that this hides a link and doesn't protect a page. A role that is deleted is nobody's: items for only that role are shown to nobody, and the dashboard says so. A later version may store a choice that this one doesn't know. Such an item is for nobody either.
41. **The server decides it before anything is written,** so what somebody may not see is never in the page. The API and the AI tools give all items, with who sees them, because only those who may edit menus get any.
42. **What is made for one person is never kept for others.** A site where everyone sees the same is as before: no cookie is looked at, and any cache may keep a page and ask about it. As soon as an item in the menus of a page is for some only, it goes like this:
    - **Who isn't signed in** gets the page as before, with `Vary: Cookie`. Caches may keep it and ask about it.
    - **Who is signed in** gets it with `private, no-store` and without an `ETag`. An `If-None-Match` never gets "nothing changed" either. The same goes for the page that says that something isn't there.
    - **Looking isn't using.** The session is only read: visiting the site keeps nobody signed in, and no cookie is set.
    - **The preview** shows the menu as "Signed out", "Signed in" or one of the roles that the menu names.
43. **0.3.1 can still be put back, and a menu made with 0.4.0 shows nobody too much in it.** 0.3.1 takes no notice of what it doesn't know in an item, so an icon, a panel or a new tab is simply not there. It would show an item for some only to everyone, and it can't read a heading. So such items, and those under them, are stored as links to an entry that never was, with their real target in a member that only 0.4.0 reads. 0.3.1 leaves them out, as it does with a page that was deleted. *What it costs:* a menu that is saved with 0.3.1 loses these choices, and the targets of those items. The tables are the same, so there's no migration. Menus, history and backups from before are read as they were.

## What visitors get

20. **No scripts, as on every public page.** Submenus and the phone's menu are the browser's own popovers: Escape closes them and the focus goes back to the button. While the phone's menu is open, the page behind it can't be reached. Browsers from before popovers show the menu open. Pages in a language that is written from right to left are laid out that way, with their menus.
21. **A long menu becomes a button on a wide screen too,** when its first level doesn't fit on one line. The server decides from the length of the names.
22. **In the header, an item with others under it is a link and a button beside it,** so that both its own page and the submenu can be reached.

Since 0.4.0, in the window for choosing:

- **A press counts for what was pressed.** An answer that comes while something is held down waits until it's let go. The list was replaced under the finger, and then the press was lost or counted for something else.
- **The second press of a double one does nothing in a window that the first one opened,** and doesn't close it. It's the same for every window in the dashboard. The browser says which press is a second one. *Known limit:* one that doesn't say it for a finger lets the press through. That is seen in WebKit in our tests, and not tried on an iPhone. **Chosen while building, and not seen by the founder yet.**
- **It has its title from the moment it opens,** also for screen readers, and not only once the answer is there.

## AI tools

23. **Three new tools, and six that learn a new thing.** `get_menus` reads, `save_menu` makes and changes a menu by sending its whole tree, and `place_menu` chooses where it shows. `publish_content`, `trash_content`, `get_preview`, `list_changes` and `undo_changes` also take the id of a menu, and `get_site` says which places there are. *Why the whole tree:* it's small, and an AI makes fewer mistakes with "this is how it should be" than with a list of moves.

## What waits

- Categories and archives, and fields of one's own on items.
- Panels made in the page builder, as a third way to open an item.
- Places that themes and plugins declare, and how each shows on phones (0001/D24).
- A choice of the front page, and a language switcher.
- Levels that are hidden on some screens (0005/D44).
