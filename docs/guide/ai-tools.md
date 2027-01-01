# Connect *an AI tool*

Then you can ask it to write and change things on your site. It works in drafts: you see what it did, keep it or take it back, and publish it yourself.

## Claude Code

It can use a site on your own computer. You need [Claude Code](https://claude.com/product/claude-code) and [a site that runs](install.md).

1. Open a terminal, and tell Claude Code where your site is:

   ```sh claude
   claude mcp add --scope user --transport http my-site http://localhost:8000/mcp
   ```

   If your site has another address, use the one you find in the dashboard under **Settings** and **AI connections**.

2. Connect them:

   ```sh claude
   claude mcp login my-site
   ```

3. Your browser opens. Choose what Claude Code may do. Reading and writing drafts are on, and the rest is off. Then choose **Connect**.

4. Look whether it worked:

   ```sh claude
   claude mcp list
   ```

   ```text
   my-site: http://localhost:8000/mcp (HTTP) - … Connected
   ```

5. Start Claude Code with `claude`, and ask for something:

   > On my-site, change the opening hours: we close at 14 on Saturdays.

## Claude, ChatGPT and Gemini in the browser

They reach your site over the internet, so they need [a site with its own address](install.md#on-a-server-with-its-own-address), and can't use one on your own computer.

In the dashboard, go to **Settings** and **AI connections**. There you find the address to paste into the tool. Under **How to connect** are the steps for each one.

We have connected Claude Code ourselves, and not the other three yet. For now, Google offers this for Gemini only in the US and in English.

## An AI in the browser itself

Browsers are beginning to let an AI in them use the page that you have open. Where yours has that, the dashboard offers it the same things as above. There is nothing to connect: it works as you, on the page that you see, and only as long as you are signed in there.

- **It works on the page that is open.** You see each change at once, and **Undo** takes it back. What you are writing yourself stays.
- **What it did is marked** as made by a tool in the browser, and it's in the **Event log**.
- **Our page asks you first** when it wants to publish, move something to the trash, or do anything else that isn't only in a draft. Publishing must be on for the site too.
- **It can't get to** users, connections, passkeys, settings, updates or backups.

This is new, and few browsers have it. Chrome is trying it out, and asks for a token for the address of your site. Get one from Chrome under [Origin trials](https://developer.chrome.com/origintrials/), for “WebMCP”, and give it to your site as `BROWSER_TOOLS_TOKEN`, in the same way as `APP_URL` in [the long line](install.md). It's only sent with the pages of the dashboard. Without it, everything works as before.

## See what it did

Open the page. What the tool changed is marked, and you can choose **Keep** or **Undo** for each change. Visitors see nothing before you publish.

The **Event log** in the menu shows everything that each tool has done, and what it wasn't allowed to do.

## What it may do

- **You decide, for each tool.** Publishing and moving to the trash are off until you turn them on. It never gets to do more than you can.
- **It can take back what it did itself.** A draft that it made goes to the trash then, as long as nobody else has worked on it and it was never published.
<!-- before 0.5.0 -->
- **It can make a new kind of content, such as recipes, if you allow it.** Visitors see the title, pictures and text of each one, but not its fields yet, and there is no page that lists them.
<!-- from 0.5.0 -->
- **It can make a new kind of content, such as recipes, if you allow it.** Visitors see the title, pictures and text of each one. Its fields, and a list of them, are shown where you put them, on a page or in a [template](templates.md).
- **It can change the header, the footer and other [templates](templates.md), if you allow it.** They are around every page, so that is off until you turn it on.
<!-- from 0.7.0 -->
- **It can also change [content types](content-types.md) that are there,** with the permission to make them. It changes the draft, and only a person can publish it. If it may work on templates too, it gets a ready design with every field of the type, and a page that lists them, and makes them for you.
<!-- from 0.10.0 -->
- **It can write [CSS](css-and-fonts.md), if an administrator allows it.** CSS for the whole site is live at once, so for that it must be allowed to publish too.
<!-- always -->
- **Some things it never can:** change users or how people sign in, and delete anything for good.
- **It ends by itself** after 30 days unless you renew it, or after 7 days without use.
- **You can end it at any time** with **Disconnect**, under **AI connections**.

## If something doesn't work

### It says “Needs authentication”

The connection isn't finished, or has ended. Do step 2 again.

### It says “Failed to connect”

Your site isn't running, or has another address. [Start it](install.md), and compare the address with the one under **AI connections**.

### The tool says that it may not

That's your choice at work. Under **AI connections**, choose **Change** beside the tool. For publishing, **AI tools may publish** must be on for the site too.
