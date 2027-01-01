# Your own *CSS* and *fonts*

When you have a look to follow that the choices in the page builder don't reach, you can bring your own fonts, and write CSS. Both are for administrators.

## Bring your own fonts

1. Open a page in the page builder, choose **Design**, and find **Letters**.

2. Choose **Add fonts**, and choose the files. You can choose several at once, such as one for each weight. Files of one family are put together by themselves.

3. Choose the font for **Headings** or **Text**, in the same place. The page shows it at once.

4. Choose **Save for the whole site** when you like it. Visitors see nothing before that.

WOFF2, WOFF, TTF and OTF work, also variable fonts, where one file has all the weights. A file can be up to 10 MB. It's made smaller before visitors get it, and it comes from your own site, never from another company.

**You must have the right to use a font on a website.** The licence that you got with it says so.

The font can also be chosen for one element, under **Style**, and in CSS. To delete one, choose the bin beside its name. If something uses it, you're told where before anything happens.

## Write CSS

CSS is for what nothing else can do. There are three places for it, and each reaches only as far as it says:

| For | Where to find it | When visitors see it |
|---|---|---|
| One element | Choose it, then **Advanced** | When you publish the page |
| One page, header or footer | The settings of the page | When you publish it |
| The whole site | **Design** | When you choose **Save for the whole site** |

You see it as you write. Ctrl and space shows what can come next. When something in it can't be read, the line and the character are said, everything stays as it was, and what you wrote is kept until it's right.

### For one element

Properties by themselves are for the element, and `&` is the element too:

```text
transition: translate .2s;
&:hover { translate: 0 -4px; }
& p { max-width: 40ch; }
```

It can't reach anything outside the element.

### Names of your own

Under **Advanced** you can give an element names of your own, such as `card`. Then CSS for the page or the site finds it as `.card`, wherever it is.

### The colors, sizes and fonts of your site

What is in your design is there as variables. So your CSS follows when you change the design, in light and dark:

```text
.card {
  background: var(--color-surface);
  border-radius: var(--radius-l);
  font-family: var(--font-heading);
}
```

A font of your own also works by its name: `font-family: "Family Name"`.

### Pictures

Choose **Put in a picture**, and choose one from your library. It's written as `url("picture:…")`, and keeps working when the site gets another address or comes back from a backup.

### Two things that are often needed

A header that stays at the top, and gets a background as somebody scrolls. Write it as the CSS of your header:

```text
header { position: sticky; top: 0; z-index: 10; background: var(--color-page); }

@supports (animation-timeline: scroll()) {
  header {
    background: transparent;
    animation: shown linear both;
    animation-timeline: scroll();
    animation-range: 0 12rem;
  }
  @keyframes shown { to { background: var(--color-page); } }
}
```

Something that moves by itself. Ask first whether the visitor wants less motion:

```text
@media (prefers-reduced-motion: no-preference) {
  animation: float 4s ease-in-out infinite alternate;
}
@keyframes float { to { translate: 0 -8px; } }
```

## What can't be written

- **Addresses of others.** `url()` is only for files of your own site, and there's no `@import`. So nobody else is told who visits you.
- **`@font-face`.** Bring the font as a file instead.

## In code, and with an AI tool

In **Code**, CSS for an element is the attribute `css`, your own names are `class`, and CSS for the page is an element of its own:

```text
<css>
.card { background: var(--color-surface); }
</css>

<section class="card" css="&:hover { translate: 0 -4px; }">
```

A [connected AI tool](ai-tools.md) can write CSS when an administrator has allowed it for that connection, under **Write CSS**. It's off from the start. What it writes for a page is in the draft. CSS for the whole site is live at once, so the tool needs to be allowed to publish too. It can also bring a font from a file or an address.

## When something looks wrong

- **One element:** take its CSS away under **Advanced**.
- **A page:** choose an earlier version under **History**.
- **The whole site:** open **Design**, and take away or change the CSS there.

CSS and fonts are in every [backup](backup-and-upgrade.md).
