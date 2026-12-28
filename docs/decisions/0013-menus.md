# 0013: Menus

- **Status:** The founder decided the main points in 0001, Decision 24, and in 0004, Decision 8. The details here are ours and **not yet seen by the founder.**
- **Date:** 2026-12-25
- **Scope:** What a menu is, where it shows, who may change it, the page Menus in the dashboard, the API and the AI tools. For version 0.3.0.

**How to read it:** **Decided** points come from earlier records. Everything else is a recommendation with its reason.

**In short:** a menu is a tree of links with a draft and a published version, like a page. An item that points to a page follows it. The site has two places for menus, the header and the footer. The header shows the site's pages by itself until somebody chooses a menu.

---

## Decided

- A menu is a tree of items, edited by dragging, with buttons for touch and the keyboard. Themes declare where menus go (0001/D24).
- One menu serves every language. An item points to a page in the visitor's language, and is left out where the page isn't translated. A language can have a menu of its own (0004/D8).
- Every operation is one thing behind the dashboard, the API and the AI tools (0006).

## What a menu is

1. **A menu has a draft and a published version.** Visitors see the published one until somebody publishes again. *Why:* pages work like this, and it's what lets an AI tool prepare a menu, show it, and leave the decision to a person.
2. **An item is one of three things:** an entry of the site (a page, a post or any other type), the front page, or an address of one's own.
   - **An entry is followed.** Its title and address are looked up each time a page is shown, so a new title or a moved page is right at once. The item means the entry in every language, not one of its versions.
   - **Addresses of one's own** can be `https`, `http`, `mailto`, `tel`, or a path on the site. The rule and the code are the ones for links in a text. Everything else is refused. The rule is asked when an address is shown too, because a restore or an import can bring anything.
   - **Categories and archives wait.** They have no public pages today, so an item would lead nowhere.
3. **Visitors never get a dead link.** An entry that is a draft, is in the trash, is deleted or isn't translated is left out. The items under it take its place, because their pages are still there. The dashboard says at each item why visitors don't see it.
4. **An item can have a name of its own in each language.** Without one, an entry has its title and the front page is called "Home" in the visitor's language. An address of one's own must have at least one name.
   - **A missing translation:** an entry shows the title of that language's version, never a name from another language. An address shows the name of the main language, or else the first there is. *Why different:* the entry has a right answer, and for an address a name in another language is better than no link.
5. **Three levels, and 200 items.** More levels can't be used well on a phone, and most designs have no place for them.
6. **No "open in a new tab".** Visitors can choose that themselves with any link, and a tab they didn't ask for takes away the way back, above all for people who can't see that it happened.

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
18. **Everything works without a mouse:** the arrow keys on the handle, and "Move up", "Move down", "Move in" and "Move out" in each item's menu. All of it is also a plain form, so it works without scripts.
19. **Every step is saved at once in the draft,** and can be undone. Others who have the page open see it.

## What visitors get

20. **No scripts, as on every public page.** Submenus and the phone's menu are the browser's own popovers: Escape closes them and the focus goes back to the button. While the phone's menu is open, the page behind it can't be reached. Browsers from before popovers show the menu open. Pages in a language that is written from right to left are laid out that way, with their menus.
21. **A long menu becomes a button on a wide screen too,** when its first level doesn't fit on one line. The server decides from the length of the names.
22. **In the header, an item with others under it is a link and a button beside it,** so that both its own page and the submenu can be reached.

## AI tools

23. **Three new tools, and six that learn a new thing.** `get_menus` reads, `save_menu` makes and changes a menu by sending its whole tree, and `place_menu` chooses where it shows. `publish_content`, `trash_content`, `get_preview`, `list_changes` and `undo_changes` also take the id of a menu, and `get_site` says which places there are. *Why the whole tree:* it's small, and an AI makes fewer mistakes with "this is how it should be" than with a list of moves.

## What waits

- Categories, archives, headings without a link, and pictures or fields on items.
- Places that themes and plugins declare, and how each shows on phones (0001/D24).
- A choice of the front page, and a language switcher.
- Hidden levels and mega menus (0005/D44).
