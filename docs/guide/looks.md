# Backgrounds, numbers and *slides*

A page can have a picture behind the words, a soft glow, a number that counts up, slides that turn, and questions that open. You choose it in the panel, on every width by itself, and there's no code to write.

## Put something behind a section

1. Open a page in the page builder, and click on a section or a container.

2. Choose **Style**, and find **Picture or video behind**.

3. Choose a picture. What else can be chosen is shown then: how it fills the place, which part of it is seen, and a color on top of it that makes the words easy to read.

4. Choose **Publish** when you like it.

- **A small pattern:** choose **Again and again, as a pattern**, and say how wide each one is.
- **A gradient:** choose **Gradient** under **Background**. It can go from one color to another, or be **A soft glow** behind a heading. Buttons can have one too. In **Your own, in several layers** you write as many as six, with the one on top first.
- **A video of your own:** choose **Send a video**. It plays by itself, without sound, and starts again when it comes to the end. Under **More** you can say from which second to which. A picture from its beginning is seen until it plays. MP4 works, up to 50 MB, and shorter is better: visitors on a phone wait for all of it.
- **A video that is somewhere else:** paste the address of one on YouTube or Vimeo. It's only fetched when a visitor presses the button for it, and until then the other website is told nothing. So choose a picture too, which is seen until then.
<!-- from 0.11.0 -->
- **Without the button:** choose **Plays by itself** under **A video from another website**. Then the other website hears of everybody who opens the page, so say that in your privacy policy. Visitors who have asked for less motion still get the button.
<!-- always -->

While a video plays there's a button that stops it.
<!-- from 0.11.0 -->

**Without that button too:** choose **Not shown** under **Button that stops the video**. Then some visitors have no way to stop what moves, and a website that must follow WCAG needs the button when the video plays for more than five seconds. Visitors who have asked for less motion always get it.
<!-- always -->

**Is it easy to read?** The builder looks at every color in a gradient, and says so when the words are hard to see on one of them. Of a picture it can't know, and says that too.

## Pictures

- **As wide as you say.** Under **Size** a logo can be 200 px wide, and **How much is seen** makes it fainter.
- **Out to the edge.** Put a picture beside a text in a grid with two columns, and choose **Fills the other half of the section** under **Out to the edge**. It's as high as the text then. On a phone it's above or below the text, and **Comes** says which. When the grid has one column on a tablet, choose **Stays in its place** for that width.
- **A frame with a gap** is a line around a picture or a container, with some room between the two.

## A number that counts

Choose **Counter** under **Add**, and write the number. What is before and after it has fields of its own, such as “over” and “+”. The number is written the way the language of the page writes numbers. It counts up when it comes into view. The real number is on the page all the time, so search engines and screen readers get the right one.

<!-- from 0.11.0 -->
It can also start from another number than 0, start and end slowly, and have a mark of your own choice between the thousands.

## A map

1. Put in the element **Map**.

2. Under **Where**, write the coordinates of the place, such as `59.9109, 10.7523`. In most maps, a right click on a place gives them. Google Maps also takes an address.

3. Choose how close it is, and how high under **Style**.

The map comes from OpenStreetMap or Google Maps, and only when a visitor presses it. Until then that website is told nothing. You can choose that it shows **At once** instead. Then everybody who opens the page also fetches something from there, so say that in your privacy policy.
<!-- always -->

## Slides

Choose **Carousel** under **Add**, and put anything you like in it. Each thing is a slide.

- **How many are seen at once**, and the room between them, is chosen for each width.
- **They turn** when somebody swipes, drags with the mouse, uses the arrows, the dots or the keyboard. Write a number of seconds, and they also turn by themselves.
- **They wait** while somebody points at them. When somebody has chosen a slide with a dot or an arrow, they don't turn by themselves any more.
- **The button that stops them** is there when they turn by themselves. You can take it away. Think twice first: it's the only way for some visitors to stop what disturbs them.

For somebody who has asked their phone or computer for less motion, nothing turns by itself. Without scripts it's a row that can be scrolled.

## Questions that open

Choose **Accordion** under **Add**, or the ready section **Questions that open**. Each part is a heading, and what is under it when somebody opens it. Put anything you like there.

- **Open from the beginning:** none, the first, or all.
- **When one is opened,** the others can stay as they are, or the one that was open closes.
- **The icon** can be another one, before or after the heading. With one icon for closed and one for open, such as a plus and a minus, it changes. Otherwise it turns.

While you build, all of them are open, so that you can reach what is in them. It works without scripts, and when a visitor searches in the page, what is folded away is found too.

## Exactly as large as you say

The panel shows a few good steps first, and they follow the design of the site. When you need something exact, choose **Your own** at the end of the list and write it: `61px`, `1.5rem`, `50%`, `9vw` or `40ch`. It works for text, line height, room, width, height and corners, and on each width by itself.

## What counts as a tablet and a phone

Open **Design**, and then **Screens**. A window is a tablet below 1024 pixels and a phone below 768, until you say something else. Everything changes there at once: all pages, the menu, the pictures, and the widths here in the builder. To count a window of exactly 1024 pixels as a tablet, write 1025.

## Your own colors and corners

Open **Design** in the page builder. Under **Colors** you can add one of your own and give it a name, such as “brand”. It can be chosen wherever a color is chosen, and changing it there changes it on the whole site. Corners work the same way.

## In code, and with an AI tool

In **Code**, all of it is in the same attributes as the rest of the look:

```text
<section style="gradient: linear(120deg, #0f0520, #3b1a6b); radiusBottomStart: 80px">
  <counter number="3000" after=" loaves"/>
</section>
```

A [connected AI tool](ai-tools.md) can do the same. Ask it, for example:

> Put a soft glow behind the first heading, in our own color.

It changes the draft. You look at it, publish it, or take it back.
