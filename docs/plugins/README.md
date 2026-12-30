# Plugins

A plugin adds something to a site: an element for its pages, a page in the dashboard, a tool for an AI, or a change to what the site does. **Anybody can make one,** and give it to others or use it only on their own site.

**Begin here: [make your first plugin](first-plugin.md).** It takes an afternoon.

| Then | |
|---|---|
| [Everything in `plugin.json`](plugin-json.md) | What a plugin says about itself, and what it can be allowed |
| [Elements](elements.md) | What people drag to their pages |
| [What your code can ask the site](asking.md) | Settings, tables, other servers, secrets, emails and what is published |
| [Pages, addresses and AI tools](pages-and-addresses.md) | Pages in the dashboard, forms on the site, and what others send |
| [Hooks](../api/hooks.md) | Change a title, stop somebody from publishing, or hear what has happened |
| [Hand out a plugin](handing-out.md) | Your key, new versions, and what to say to people |
| [Without the SDK](other-languages.md) | The interface itself, for other languages than Rust |

## How it works

A plugin is a set of functions in WebAssembly. The site calls one of them when it needs to, such as when somebody opens a page. The function gets JSON and answers with JSON.

- **It's shut in.** A plugin has no files, no network and no clock. All it can do is ask the site, and the site says no to what an administrator hasn't approved.
- **It never writes HTML.** It says what is to be shown, and the site draws it. So everything looks right, works on a phone and with a screen reader, and nobody can put a script in it.
- **Every call starts afresh.** What a function leaves in memory is gone in the next call. Put what it must remember in a table.
- **It has limits.** While a visitor waits, a call may take 100 ms of its own, 2 seconds with what it waits for, 64 MB, and 100 questions to the site. When somebody saves something in the dashboard, it's 1 second, 10 seconds and 500 questions. In the background, it's 60 seconds, 10 minutes, 256 MB and 10,000 questions.
- **When it fails, the site goes on.** A visitor gets the page without it. After 20 failures in a row, the plugin is paused, and the administrators read why.

## What plugins can't do yet

- Send a visitor on to another website after a form, such as one where they pay
- Change the site's own content
- Show their pages in the dashboard to apps, through the API
- Give their tools to an AI in the browser. They're for AI tools that people have connected.
- Let people write an element's texts on the page itself in the builder. They write them in the panel at the side.

**Until version 1.0, things may change** in what is written here. A site refuses a plugin that needs something it doesn't have, and says so.
