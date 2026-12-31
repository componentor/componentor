# Let something *move*

A page can move a little when somebody reads it: a section that slides in, a button that lifts, a picture that grows into the next page. You choose from what is made already, so there's nothing to draw and no code to write.

## Choose a motion

1. Open a page in the page builder, and click on what you want to move.

2. In the panel, choose **Motion**.

3. Choose what happens. It's shown at once, and **Play** shows it again.

4. Choose **Publish** when you like it. Visitors see nothing before that.

Everything stands still while you build, until you press **Play**. That way nothing moves away from under your hand.

## What there is

- **When it comes into view:** it fades in, slides in from below or from a side, or grows into place. With **One after another**, what is inside comes one by one, such as the pictures in a grid.
- **While somebody scrolls:** a picture moves slower than the page.
- **When somebody points at it:** it's lifted, changes color, or both. The same happens for whoever goes there with the keyboard, or presses it with a finger.
- **Progress line** is an element of its own, under **Add**. It's a thin line at the top of the window that shows how far down the page somebody is. A browser that can't do that yet shows the page without it.

**How much**, **How fast** and **Wait first** have a few steps to choose from. They are the same on the whole site, so your pages move alike.

In a language that is read from right to left, what comes from a side comes from the other one.

## Between two pages

Open **Design** in the page builder, and find **Motion**. Under **Between pages** you choose what visitors see when they go from one page to another: nothing, one page that fades into the next, or the picture of a post that grows into its page. It's for the whole site. A browser that can't show it just opens the page.

In the same place you change how fast, how much and how late the steps are.

## For those who want less motion

Some people get dizzy or unwell from things that move. They can ask their phone or computer for less motion, and then your pages stand still for them. It's always so, and can't be turned off.

- What is on the screen when a page opens is there at once. It never waits for a motion.
- If a script doesn't run, everything is there, without motion.
- Your own device can be set to less motion too. Then **Play** says so, and nothing moves for you.

## In code, and with an AI tool

In **Code**, motion is one attribute:

```text
<section motion="seen: from-below; speed: speed.slow">
```

A [connected AI tool](ai-tools.md) can do the same. Ask it, for example:

> Let the pictures on the front page fade in one after another, calmly.

It changes the draft. You look at it, publish it, or take it back. How the whole site moves, and what is seen between pages, only a person changes.
