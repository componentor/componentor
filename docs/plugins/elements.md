# Elements

*An element is something that people drag to a page. A plugin brings its own in the folder `elements`, with one folder for each. A test builds the note below, so the example always works.*

An element is a folder with four parts. There is no code in it, so it can't harm a site.

| File | What it says |
|---|---|
| `element.json` | What can be set, what it holds, and which styles people can change |
| `template.html` | Its HTML |
| `style.css` | Its look, made from the site's own design |
| `languages/en.ftl`, `languages/nb.ftl` | Its name, and what its settings are called |

We make a note: a box with a title that can hold other elements. It's for a plugin called `acme`, so its folder is `elements/note`, and `plugin.json` has `"elements": { "note": {} }`.

## 1. Say what it is

```json
{
  "type": "acme/note",
  "version": 1,
  "group": "text",
  "icon": "M5.5 4.5h13v15h-13ZM8.5 9h7M8.5 13h4",
  "settings": [
    { "name": "title", "type": "text", "max": 120 },
    { "name": "look", "type": "select", "choices": ["calm", "loud"] }
  ],
  "holds": "anything",
  "styles": ["padding", "background", "border"],
  "starts": { "base": { "radius": "radius.m" } },
  "example": {
    "props": { "title": { "en": "Good to know", "nb": "Godt å vite" }, "look": "calm" },
    "slots": { "default": [
      { "type": "core/paragraph", "props": { "text": { "en": "We are closed on Mondays.", "nb": "Vi holder stengt på mandager." } } }
    ] }
  }
}
```

- **`type`** is the `slug` of your plugin and the name of the element.
- **`group`** can be `basic`, `text`, `media` or `layout`. In the builder, all elements of a plugin are together under the plugin's name.
- **`icon`** is its drawing in the panel, as the `d` of an SVG path: 24 by 24 units, drawn with one line.
- **`settings`** can be `text` (with `max`), `rich_text`, `number` (with `min` and `max`, and `"whole": false` when it can have decimals, from 0.10.0 on), `true_false`, `select` (with `choices`), `image`, `link`, `icon` or `video`. A `rich_text` must be called `text`, an `image` must be called `picture`, and an `icon` must be called `icon`, or from 0.10.0 on something that begins with `icon-`. With `"required": true`, the element can't be without it. The panel, the checks, the API and what AI tools are told all come from this list.
- **A setting that comes in a later version of the element** says it with `"since": 2`, from 0.11.0 on, and the element's own `version` becomes 2. Elements that are on a page already can have it too, and nothing changes for those that don't use it. So without it the element must look as it did before, and it can't be `required`. A change that isn't only more settings needs a folder of its own beside the old one.
- **`holds`** is what can be inside: `"anything"`, or a list such as `["core/paragraph", "acme/step"]`. Without it, nothing can. **`only_in`** lists the elements that it can be inside, when it can't be anywhere else. **`"alone": true`** is for what stands on the page itself and in nothing else, from 0.8.0 on.
- **`styles`** are the groups that people can change: `typography`, `icon`, `background`, `padding`, `margin`, `border`, `line`, `size`, `height`, `space`, `layout`, `direction`, `columns`, `place`, `hiding`, `picture` and `ratio`, and from 0.10.0 on also `behind`, `frame` and `bullets`. **`starts`** is what they begin with.
- **`example`** is what a new element begins as, however it comes to a page: dragged, clicked, written in the code or made by an AI tool. **Write its texts in every language that you know:** `{ "en": "Good to know", "nb": "Godt å vite" }`. The site takes the language of the page, so a Norwegian page doesn't get English questions that somebody must translate. English must be there, and is what other languages get. A plain text is the same in all languages. This works for every setting in `props`, also of the elements in `slots`, and for what is in `given`.
- **`named_by`** is for something that people press: the settings that say what it is, such as `["text", "label"]`. When all of them are empty, whoever publishes the page is told.

## 2. Write its HTML

```html
<div class="{% if look is loud %}is-loud{% end %}">{% if title %}<strong>{{ title }}</strong>{% end %}{{ inside }}</div>
```

- **Everything is in one tag.** That tag gets the styles that people choose, and from 0.8.0 on their motion too, such as fading in. You do nothing for that. Its `::before` and `::after` are used when it changes color or is lifted, so put your own on something inside.
- Everything a person wrote is escaped for you.

| | |
|---|---|
| `{{ title }}` | A setting |
| `{{ inside }}` | The elements inside this one |
| `{{ t.show }}` | One of the element's own texts, in the language of the page |
| `{{ symbol.clock }}` | An icon of the site's |
| `{{ site.name }}`, and `href="{{ site.home }}"` | What the site is called, and its front page |
| `{% if title %}…{% else %}…{% end %}` | Only when the setting says something. `{% if not title %}` too. |
| `{% if look is loud %}` | Only with that choice |

- You can use `a`, `blockquote`, `button`, `details`, `div`, `em`, `fieldset`, `figcaption`, `figure`, `form`, `h1` to `h6`, `hr`, `input`, `label`, `legend`, `li`, `nav`, `ol`, `option`, `p`, `section`, `select`, `small`, `span`, `strong`, `summary`, `textarea` and `ul`.
- A `button` can have a `name` and a `value`, to say which one was pressed, and `formnovalidate`. An `option` can be `selected`, and `details` can be `open`.
- Scripts, `onclick`, `style="…"` and addresses that nobody has checked are refused when the element is loaded. The message says what is wrong.

## 3. Give it a look

```css
.acme--note { display: grid; gap: var(--space-2); padding: var(--space-6); border-inline-start: 3px solid var(--color-rule); background-color: var(--color-surface); }
.acme--note.is-loud { border-color: var(--color-accent); }
```

- Every rule starts with the class of the element: your plugin, two dashes and its name. The site puts that class on the outermost tag.
- **Use the site's design,** such as `var(--color-surface)`. Then the note is right in light and dark, and follows when somebody changes the colors.

  | | |
  |---|---|
  | `--color-…` | `page`, `surface`, `text`, `soft`, `faint`, `rule`, `line`, `accent`, `on-accent`, `focus` |
  | `--size-…`, for text | `xs`, `s`, `m`, `l`, `xl`, `2xl`, `3xl`, `4xl`, `5xl` |
  | `--space-…` | `0`, `1`, `2`, `3`, `4`, `5`, `6`, `8`, `10`, `12`, `16`, `20`, `24`, `32` |
  | `--radius-…` | `s`, `m`, `l`, `full` |
  | `--shadow-…` | `s`, `m`, `l` |
  | `--width-…` | `text`, `wide` |

- `url()`, `@import`, `!important`, comments and `position: fixed` can't be in it.
- **In a `@media`, write `1024px` for where a tablet begins and `768px` for a phone,** such as `@media (width<768px)`. From 0.10.0 on a site can choose other widths, and those two are changed to them.
- **Say start and end, not left and right.** Then it's right in Arabic and Hebrew too.

## 4. Name it

```ftl
name = Note
description = A box for something that people shouldn’t miss.
setting-title = Title
setting-look = Look
choice-look-calm = Calm
choice-look-loud = Loud
```

People see these in the panel, and AI tools read the same. Write the description so that both know when to use it.

- Each setting needs `setting-<name>`, and each choice `choice-<setting>-<choice>`. `setting-<name>-help` is a line below it, if you want one.
- **`languages/en.ftl` must be there.** `languages/nb.ftl` is Norwegian. Without it, people read the English texts.

## 5. Give it something from your code

Your plugin can give an element something that only the plugin knows, such as the newest orders. The element says in `given` what it gets, and `plugin.json` says which function gives it: `"elements": { "orders": { "function": "orders" } }`.

```json
{
  "given": { "total": "text", "items": { "title": "text", "address": "link", "is_new": "true_false", "picture": "picture" } },
  "example": { "given": { "total": "2", "items": [{ "title": { "en": "Rye bread", "nb": "Rugbrød" }, "address": "/rye", "is_new": true }] } }
}
```

- **What it can be given:** `text`, `link`, `true_false`, `picture`, and lists of those with at most 200 things in them. What your function leaves out is empty.
- **The function** gets `elements::Asked`: what somebody has set in the builder, the language, and the page that the element is on. It answers with the same names as in `given`.
- **In the template** it's `{{ given.total }}` and `{% each given.items %}{{ item.title }}{% end %}`, and it's escaped like everything else.
- **A picture** is one of the site's own, by its id, such as from a field of an entry. `{{ item.picture }}` is a small `<img>`, and your style says how big. The site finds its files each time it's shown, so one that somebody has replaced or deleted is right at once. `{% if item.picture %}` holds only when it can be shown. It has no description, so say in words beside it what it is.
- **The builder shows the example** until the site has asked the plugin.
- **A form** is `<form to="send">`, where `send` is one of the addresses in `plugin.json`. Nothing else can say where a form goes. The `name` of a field is a word of your own, or `{{ element.id }}`: that is another one for each element, so two of the same can be in one form. [Pages, addresses and AI tools](pages-and-addresses.md#a-form-on-the-site) says how to get what people fill in.

## In a list, and around every page

People can also put your element in a list of posts, or in the header, the footer or another template of the site. You don't have to do anything for that, but it's good to know what happens:

- **A setting can come from the entry.** People choose it in the panel, such as the title or a field of the post. Your template and your function get what it says there, as if somebody had typed it.
- **In a list,** the element is shown once for each entry, and your function is asked once for each. `asked.entry` is then that entry, and not the page that the list is on.
- **In a list from a field,** such as the stops of a trip, it's shown once for each row, and a setting can come from the row. `asked.entry` is the entry that has the list. It doesn't say which row it is, so take what you need as a setting.
- **In the header and the footer,** `asked.entry` is `None`: what is there is about the site, and the same on every page. So one answer is enough for all of them.
- **With `remembers`** in the header or the footer, only the pages of those whom the plugin remembers can't be kept by a cache.
- **With `each_visitor`** in the header or the footer, no page of the site can be kept by a cache. Only use it there when it must be so.

## When you change it

**When you only add settings,** raise the `version` and write `since` at each of them, as above. **Otherwise, give it a new `version` in a new folder** when you remove or change a setting, or change a style, and keep the old folder beside the new one, such as `note` and `note-2`. Both are in `plugin.json`. Pages that have the old version go on as they were, also if somebody goes back to an older version of your plugin. The class of the new one is `acme--note-v2`.

The template, the look and the texts can change without a new version.
