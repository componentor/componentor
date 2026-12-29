# Draft: make an element

*A guide for people who make elements, drafted while the format was built (record 0001, Decision 81). **Not published yet:** a site can't load elements from others until element packs exist. A test in the core builds the element below, so the example always works.*

An element is a folder with four parts. There is no code in it, so it can't harm a site.

| File | What it says |
|---|---|
| `element.json` | What can be set, what it holds, and which styles people can change |
| `template.html` | Its HTML |
| `style.css` | Its look, made from the site's own design |
| `languages/en.ftl`, `languages/nb.ftl` | Its name, and what its settings are called |

We make a note: a box with a title that can hold other elements.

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
    "props": { "title": "Good to know", "look": "calm" },
    "slots": { "default": [{ "type": "core/paragraph", "props": { "text": "We are closed on Mondays." } }] }
  }
}
```

- **`type`** is the name of your pack and of the element. `core` is ours.
- **`icon`** is its drawing in the panel, as the `d` of an SVG path: 24 by 24 units, drawn with one line.
- **`settings`** can be `text`, `rich_text`, `number`, `true_false`, `select`, `image`, `link`, `icon` or `video`. The panel, the checks, the API and what AI tools are told all come from this list.
- **`styles`** are the groups that people can change. **`starts`** is what they begin with.
- **`named_by`** is for something that people press: the settings that say what it is, such as `["text", "label"]`. When all of them are empty, whoever publishes the page is told.

## 2. Write its HTML

```html
<div class="{% if look is loud %}is-loud{% end %}">{% if title %}<strong>{{ title }}</strong>{% end %}{{ inside }}</div>
```

- Everything a person wrote is escaped for you.
- Scripts, `onclick`, `style="…"` and addresses that nobody has checked are refused when the element is loaded. The message says what is wrong.

## 3. Give it a look

```css
.acme--note { display: grid; gap: var(--space-2); padding: var(--space-6); border-inline-start: 3px solid var(--color-rule); background-color: var(--color-surface); }
.acme--note.is-loud { border-color: var(--color-accent); }
```

- Every rule starts with the class of the element: your pack, two dashes and its name.
- **Use the site's design,** such as `var(--color-surface)`. Then the note is right in light and dark, and follows when somebody changes the colors.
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

## When you change it

**Give it a new version** when you add, remove or change a setting or a style, and keep the old folder beside the new one. Pages that have the old version go on as they were, also if somebody goes back to an older version of your pack.
