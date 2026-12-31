# 0015: The builder for content types

- **Status:** The founder asked for it on 2026-12-28: "a drag and drop post type builder", better than the ones people know. The details here are ours and **not yet seen by the founder.** Steps 1 and 2 of decision 20, the form for writing and the page for making types, are built (decisions 22 to 49). So are the templates of step 4, and all fields on the site (decisions 50 to 62). What isn't built yet is under “Not built yet”. Step 3 isn't begun.
- **Date:** 2026-12-28
- **Scope:** The page in the dashboard where people make content types and their fields, the form that comes out of it, and how the fields reach visitors. It comes after the templates of 0005 (step 6), because a field that no template shows is of no use to visitors.

**In short:** you build the form itself. Drag a field onto it, and it looks and works at once as it will for whoever writes. A type can then be shown on the site without code. A rename or a new type of field never loses what was written.

---

## Decided

- Content types and fields are built into the core, with one schema for the dashboard, plugins, themes and AI tools. The types of field, conditional logic, options pages, files for git and safe renames are in 0001/D22.
- Every operation is one thing behind the dashboard, the API and the AI tools (0006). Several people can work at once (0006).
- Fields can be bound to elements in the website builder (0001/D22, 0005).

## What exists

- **The core has all fifteen types of field,** with checks, limits, conditions (`show_when`) and field groups on content types, taxonomies and users (0002, "As built"). AI tools can make a type.
- **The dashboard can fill in all of them.**
- **Missing:** moving the values when a field gets another name in code or another type, and showing fields on the site.

## The page

1. **You build the form, not a list of settings.** The middle is the real form for an entry. The fields to choose from are on the left, and the settings of the chosen field on the right. *Why:* people otherwise save, open an entry, look, and go back.
2. **Three ways to do everything:** drag, buttons and the keyboard, and code. Whatever is dragged has a ghost at the cursor. Code is the schema as JSON, and changes the same draft.
3. **Fields go beside each other and into sections and tabs by dragging.** Width and place are part of the definition, but never change what is stored. On a phone they are under each other.
4. **A field goes into another by dragging:** into a group, a repeater or a kind of row in flexible content, at most five levels deep. A place that can't take it says why.
5. **Only a label is needed.** The name for code comes from it, and is shown under the advanced settings. Nobody has to think of keys or prefixes.
6. **Conditions are sentences:** "Show this when *Kind of event* is *Online*". They are built by choosing, and tried in the same form.
7. **Trying it is a switch.** With it, the form behaves as for whoever writes, with an entry that already exists if you like, and nothing is saved.
8. **It starts with something.** Events, people, projects, recipes, products to show, questions and answers, or empty. They are ordinary types that can be changed.
9. **A group of fields can be used by several types.** The page says where a group is used before it's changed.

## Safe changes

10. **A type has a draft and a published version,** like a page. Those who write see the published one until the new one is published. It has a history, undo, and a way back.
11. **Publishing says what it does to what is written:** "42 events have a price. It becomes a number. 3 can't: show them." Nothing is changed before that.
12. **A rename or a new type of field moves the values,** in the background and in small parts, while the site answers. The code reads both until it's done. What can't be moved is kept and listed.
13. **A removed field keeps its values** for as long as nobody deletes them, and comes back with them. Deleting them is its own action, which asks first and says how many.
14. **A type that has entries can't be deleted,** only hidden from the menu. A new type without entries can be undone, also when an AI tool made it.

## On the site

15. **A new type asks how it's shown:** pages of their own with an address, a list, both, or only inside other pages. The template for each is made with its fields already in it, as an ordinary template to change.
16. **Every field is among the dynamic values of the website builder,** and a repeater can be a list there.
17. **The API and the AI tools have it at once.** The same types, checks and texts of help.

## Who may

18. **A right of its own, for administrators at first.** AI tools need their switch, as now, and make a draft that a person publishes.
19. **Types from plugins and themes are shown, but not changed here.** Fields can be added to them in a group of the site's own.

## Order

20. **Four steps, each usable:**
    1. The form for writing: relations, groups, repeaters, flexible content, galleries and files, with rows that can be dragged.
    2. The page for making types and fields, with draft, history, trying and AI tools.
    3. Moving values at renames and changes of type.
    4. Showing on the site: templates made for a new type, options pages, and files for git.
21. **Before release:** everything on all databases, in three browsers, with only the keyboard, by touch, with two people at once, and with 50,000 entries while a field changes type.

## The form for writing, as built

22. **Every row has an id and keeps it,** as elements on a page do: in a repeater, in flexible content and in a gallery, under `_id`, which no field can be called. A list that was stored without them gets ids from the places of its rows, the same each time it's read, and stores them at the next save. A caller that sends a whole list without ids keeps those that are there, row by row.
23. **A value inside others has a place:** `address.street`, or `steps.#k3v9x2m7qa.text`, where `#` and an id is a row. Two versions are compared by those places, without the definitions, so that it can also be told of old versions. What two people do in different rows, or in different fields of one row, is kept. The order of rows is a part by itself.
24. **Rows have edits of their own,** with the words that elements have: `add_row`, `move_row`, `duplicate_row` and `remove_row`, at `before`, `after`, `start_of` or `end_of`. `set_field` takes a place. The dashboard, the API and the AI tools send the same. *Why:* whoever sends a whole list writes over what others did in it.
25. **A row is found where it is now.** What somebody writes in a row while somebody else moves it is written in the row, wherever it went. Where a row is, is nothing that whoever writes in it writes over, so an AI tool isn't refused for it. When one takes a row away and the other writes in it, or in a row inside it, the dashboard puts it back with all that was in it. The API and AI tools hear that the row is gone, and read the entry again. *Why:* a row too many is seen and removed again, and words that are gone are not.
26. **Rows can be five deep.** The most levels of fields are six, so that the innermost row has something in it. 0.6.0 reads five, so a site that has a form with six and goes back by hand can't open the builder there. The guide says so.
27. **A row is folded to one line that says what is in it:** the first things that somebody filled in, by what they are called and not how they are stored, and a picture if it has one. A new one is open. What is in a row is made when it's opened, so that a long list is quick.
28. **Everything about rows can be done by dragging, with the menu of a row, and with the keyboard:** the arrows on the grip move a row, and from the end of a list on into the next one like it. A row goes into another list of the same field that has the same fields. Undo is in the message after a removal, and `Ctrl` or `⌘` and `Z` on a row. There is one way of dragging in the dashboard, for menus and for rows.
29. **Fields that hold others are below the text,** as wide as it is, and not at the side. In the website builder they are in the panel.
30. **What a field points at is found by its name,** like where a link goes: entries that the person may read, terms, and people who write here. Others who have an account are only found by those who may see the list of them.
31. **A gallery takes several pictures at once,** from the library or dropped on it, and each has its description there. **A file is something in the library,** which holds only pictures so far. What is deleted from the library for good goes from the fields too.
32. **A list can have its own word for a row.** `add_label` is what the button says, such as “Add a stop”.
33. **Text with formatting is a field like any other,** also in rows and groups. It's written with the editor that pages have, with what fits in a field: paragraphs, headings, lists, quotes, bold, italic and links. It's stored as elements and never as markup, and what doesn't belong there is refused, with what is wrong. When two people write in it at once, what each did to other paragraphs is kept.

## The page, as built

34. **The draft is in the row of the type itself,** so it has the history, the undo and the news to others that everything else has. What is live stays in the group of fields, as for a type that was made in one go, so nothing else had to change to read it, and no migration was needed. Posts and pages get a row when somebody begins to change their fields.
35. **In the draft, every field has an id that it keeps,** as rows of an entry do (22). It can be renamed and moved while somebody else changes its settings. The ids aren't published.
36. **The name in code follows the label until the field is published,** or until somebody writes another. After that it stays, whatever people call the field, because what is written is kept under it. *Why:* decision 12 isn't built, and a rename that loses what is written can't be allowed before it is.
37. **A few edits are one step, done to the draft as it is now.** All of them or none: `add_field`, `change_field`, `move_field`, `duplicate_field`, `remove_field`, `bring_back` and `set_type`. The dashboard, the API and the AI tools send the same. Who sends what they saw along with a setting is told what they wrote over, and it can be undone.
38. **Publishing says what it takes away,** as decision 11 wants: each field and each choice that goes, or was moved out of its place, with how many entries have something there. It counts those in the trash too. Inside lists it reads up to 2,000 entries and says “or more” after that.
39. **What is taken away is kept and comes back.** The values stay in the entries, and the page has the last 50 fields that were taken away, with **Bring back**. Taking back that something was published works too, as long as nothing was published since.
40. **The type of a field can't be changed.** Whoever wants another takes it away and adds one, and is told what goes. *Why:* step 3 moves the values. Until then a change that looks like it keeps them would be a lie.
41. **The form in the middle is made by the same code that makes the form for writing,** so that the two can't differ. It can't be filled in there.
42. **Fields are called what people want, not what they are:** “Short text”, “One of several”, “List”, “Mixed list”. There are 20 of them in five groups, where the core has fifteen types, because a long text and several choices are what people look for. Two of them aren't offered where they would only be a dead end: a file, until the library takes other files than pictures, and terms, until the site has any. A field that is one already keeps working, and the API and AI tools have both.
43. **Three choices at first: name, help, and whether it must be filled in.** A choice also needs its choices, and a link to others what it can lead to. The rest is under **More**. A new field is chosen at once with its name marked, so that one just writes. Each setting is saved when it's left, one save after another, and what somebody is typing is never replaced by what others do.
44. **On a phone, the fields are chosen in a window, and the settings are below the form.** The field that they are about is brought into view above them, whichever way it was chosen. The page needs scripts: it says so without them.
45. **AI tools change the draft, and a person publishes.** `get_content_type` and `change_content_type` are new, and `list_changes` and `undo_changes` take the name of a type. It takes the permission to make content types. `create_content_type` is as it was: it makes a type that is there at once, because a tool that is asked for recipes also has to write them. It's what still differs from decision 18.
46. **What a field can point at is found in one place,** for the dashboard, `GET /pointable` in the API and `find_for_field` for AI tools. It takes the `to` and `only` of the field. Entries are those that the person may read, and an AI tool gets no more than the person behind it. What is pointed at that they may not know of is there as `hidden`, so that nobody thinks that it's gone. Only those who write here can look.
47. **It takes the right to change the site's settings,** as making a type did. A right of its own (18) can come with other roles.
48. **Nothing can be pressed before the page hears it.** The form, the kinds and the settings are `inert` until their script runs. *Why:* on a slow connection a press did nothing, and nobody was told.
49. **What somebody types in the form for the first type stays when somebody else makes it first.** The form keeps its place and its key (`data-key="new"`) when the empty state goes. The page of the menus had the same fault, and does the same now.

**The fields on the site (decisions 15 and 16), in 0.7.0:**

50. **A field has one name everywhere,** for the builder, the code, the API and AI tools: `field.price`, and `field.address.street` in a group. What there is of each type of field is in one table, at the top of `crates/core/src/page/fields.rs`. The tiles in the builder, the ready designs and what AI tools get are all made from it.
    - **Yes or no** is "Yes" or "No", and `field.sold.label` is the name of the field, only for a yes. *Why:* "Sold out" is what a visitor needs to read, and nothing otherwise.
    - **What another entry is called** is the value of a relation to one, with `.link` and `.picture` beside it.
51. **Lists are shown by an element, `core/rows`,** with what is inside it once for each row. Its names begin with `row.`, also in a list in a row. In a mixed list the kind is in the name, `row.quote.words`, and what another kind of row has isn't there, so an element for it isn't either. A gallery and a relation to several are lists, too. *Why not a value:* a list has no one place where it could be a text.
52. **Text with formatting is shown by an element, `core/formatted`.** It's written with the entry, so nobody changes it where the page is built.
53. **Nobody sees what they shouldn't.** An entry that a field points at must be published. A field that its condition hides isn't shown, whatever was written in it before. A person is only a name.
54. **What is empty isn't there:** the element, the button whose link has nothing, and with **Hide the section** the heading too. Whoever builds sees it, and why visitors don't.
55. **A type gets its design with one button, on its own page.** It's a draft of an ordinary template for that type, with every field in it, and another button makes a page that lists the entries. *Changed from 15, which wanted to ask:* a question before there is a form has no good answer, and both buttons can be pressed later. A second press opens the one there is. A field that is added later isn't put in by itself, because the design is the person's own by then. A color isn't put in either, because its code says nothing to a visitor. The page gets an address of its own, such as `/all-trips`, because `/trips` is where the entries are, and no page can have it.
56. **"Only shown inside other pages" is a setting of a type.** Its entries have no address, aren't in the sitemap and lead nowhere, and lists and fields show them as before. It has a draft and is published like the rest.
57. **A field can only be dropped where there is one.** What is in a row can't leave the list, and a field of a trip can't stand beside the list of trips. The line that shows where it lands only comes at places that have it. *Why:* one that landed elsewhere would show nothing, and nobody would know why. The ghost shows what it will say there.
58. **AI tools find both designs in `get_design`,** as `fields-trips` and `list-trips`, and make them as drafts.

**Put right in 0.8.0, and not yet seen by the founder:**

59. **When a page lists the type, the button leads to it.** One that visitors have comes before a draft, and of several it's the one that was changed last. Only pages that this person may change count. Asking for a page through the address gives the one there is, too.
60. **A group is shown with its name.** The name is a value of its own, `field.address`, which is there only when something in the group is. In a ready design, what is in no group comes first, because it would look like a part of the group above it. A list from a group has the name of the group in its heading: "Hotel: Rooms".
61. **The history says what moved,** with as few fields as can explain the new order, and when the name or a setting of the type itself changed.
62. **The overview asks once for all types.** It asked for three lists for each type, and each of them read every type and every draft, so the work grew with the square of them. A test counts the questions.

## Not built yet

**On the site:** the time of a field with a date and a time, because a site has no time zone of its own yet. Only the date is shown. An element of a plugin in a row gets what its settings say, but not which row it is. Terms have no pages, so a field that points at one shows its name without a link.

From the page: fields beside each other, sections and tabs (3), trying it (7), types to begin with (8), a group of fields for several types (9), and code (2). The API has the form as JSON.

## Not in this

- Formulas between fields, and forms that visitors fill in. The forms are a plugin (0014).
- Tables of one's own beside the entries.
