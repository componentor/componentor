# Add a *plugin*

A plugin adds something to your site: an element for your pages, a page in the dashboard, or a tool for an AI. Each one runs apart from the rest of the site, and may only do what you have said yes to.

Two come with Componentor, and do nothing until you install them:

- **Email** sends the invitations to your site, through your own mail server or a supplier. [Send email](email.md) says how.
- **Forms** lets you make forms in the page builder, such as a contact form, and shows you the answers.

## Install one

1. In the dashboard, choose **Plugins**.

2. Under **Comes with Componentor**, choose **Install Email** or **Install Forms**.

3. Read **What it wants to do** and **What it adds**. A plugin can't do anything else.

4. Choose **Approve and install**. It's tried first. If it doesn't work, your site stays as it is.

If it says **It needs its settings first**, open **Settings** and fill them in.

## Make a form

Install **Forms**, and open a page in the page builder. Drag **Form** into it, and change the questions as you change any other text. The answers come to **Answers** in the menu of the dashboard. In the settings of the plugin, you can choose an address that hears about each new one. That takes the plugin **Email** too.

## One from somebody else

There is no marketplace yet. If somebody gives you a plugin, it's a file that ends with `.tar.gz`. Choose it under **Add a plugin**.

Then the page says **We don't know who made this**, and shows a long number, the fingerprint of the key that it's signed with. Ask whoever made it if the number is right. Only go on if you trust them: a plugin can't do more than you approve, but it can misuse what you do approve.

[Make one yourself](https://github.com/componentor/componentor/tree/main/docs/plugins) if you can write some Rust.

## Turn it off, go back or remove it

- **Turn off** stops it at once. It keeps everything, and its elements disappear from your pages until you turn it on again.
- **Go back** brings the version before, after an update.
- **Remove** puts it aside for 30 days. Until then you can bring it back. After that it's deleted with everything that it has kept, so choose **Get a copy** first if you may need it.

**Email and Forms follow Componentor's own updates.** If a new version wants to do more than you've approved, the old one goes on until you've looked at it.

## If something goes wrong

- **A plugin that fails again and again is paused,** and the page says why. Your site goes on without it.
- **If the site itself has trouble,** whoever runs the server can start it with `componentor-server --without-plugins`. Nothing about them changes, and they're back the next time.

## What it knows about people

When somebody asks what you have about them, choose **Look for a person** under **Plugins**, and type their email address. You see what each plugin has, and can download or delete it.
