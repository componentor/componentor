# Publish your *first page*

You have [installed Componentor](install.md) and have a link. From here on, everything happens in the browser.

## Set up your site

1. Open the link. Choose **English**. It becomes the language of the dashboard, and the first one on your site.

2. Fill in **Name of the site**, **Your name** and **Your email address**. You can keep the email address you always use. Visitors don't see it.

3. Choose **Create the site with a passkey**. Your device asks for your face, your fingerprint or its PIN. That's how you sign in from now on, so there's no password to remember.

<!-- from 0.3.0 -->
   If your device can't do that, choose **Use a password instead**, and make up one of at least 12 characters. If the page asks for a password at once, your browser has no passkeys. A password works just as well there.
<!-- always -->

4. You get ten recovery codes, for the day you lose that device. Print them or keep them in a password manager. Then type one of them, and choose **I’ve saved them**.

Your site is ready when you see **Dashboard** at the top, and a welcome with your name.

## Write and publish

1. Choose **New page**.

<!-- before 0.4.0 -->
2. Write a title where it says **Title**, such as “Opening hours”, and then some text below it, where it says **Write here**. There's no button to save with. It happens by itself, and **Saved** at the top tells you when.

3. If you like, add a picture: drag one into the text, or choose the button **Picture** above it. Write a **Description** of what it shows, for those who can't see it.

4. Choose **Publish**. You see **It’s published.**
<!-- from 0.4.0 -->
2. Write a title where it says **Title**, such as “Opening hours”.

3. Choose one of the sections that the page offers, such as **Welcome**, or **Begin with an empty section**. Under **Add** at the side are texts, pictures, buttons and more sections. Drag what you want to where you want it, or press it.

4. Press a text on the page twice, and write. There's no button to save with. It happens by itself, and **Saved** at the top tells you when.

5. If you like, add a picture. Write a **Description** of what it shows, for those who can't see it.

6. A button leads to what you choose under **Goes to**. Write a part of a title to find a page or a post, or any address. A link in a text works the same way.

7. Choose **Publish**. You see **It’s published.** If something is missing, such as a title, the page says what.
<!-- always -->

Your page now has an address made from its title, such as `http://localhost:8000/opening-hours`. The front page of your site, `http://localhost:8000`, has it in its menu.

<!-- from 0.3.0 -->
You can also [choose what the menu has](menus.md).
<!-- from 0.4.0 -->

## Settings of the page

<!-- before 0.9.0 -->
When nothing on the page is chosen, the side has **About this page**: its address, the page that it's under, and the picture that people see where somebody shares a link to it. The button with the same name at the top leads there too.
<!-- from 0.9.0 -->
When nothing on the page is chosen, the side has **About this page**: its title, its address, the page that it's under, and the picture that people see where somebody shares a link to it. The button with the same name at the top leads there too.

A page without a title is called what its first heading says, and the front page is called what your site is called. You see it in grey in the title field until you write something else.
<!-- from 0.4.0 -->

A page that you made with an older version opens in the same way, and looks as it did until you change it. Posts are written as before.
<!-- from 0.9.0 -->

## Make it the front page

Choose **Use as the front page** in **About this page**. You can do that before the page is published: visitors then see your newest posts until it is. The front page has the address of the site itself, so there is no address to write.

You can choose another page at any time, there or in **Settings** under **Front page**.
<!-- always -->

## Change it afterwards

Write in the page again. Visitors keep seeing the old text until you choose **Publish changes**.

Everything can be taken back. The three dots at the top lead to **History**, which has each change that you or anyone else made.

<!-- from 0.5.0 -->
You can also make your own [header and footer](templates.md), and choose what [search engines](search-engines.md) show.
<!-- always -->

## Who can see it

On your own computer, only you. For others to visit, Componentor must run [on a server with its own address](install.md#on-a-server-with-its-own-address).

## If something doesn't work

### The passkey isn't accepted

Look at the address at the top of your browser. For a site on your own computer, it must start with `localhost`. With numbers such as `127.0.0.1`, you only get a page that shows the right address. If that isn't it, try another browser.

<!-- from 0.3.0 -->
You can also use a password. Choose **Use a password instead** when you set up the site or accept an invitation. When you're signed in, you find **Add a password** in your profile.
<!-- always -->

### You can't sign in any more

<!-- from 0.3.0 -->
Do you have one of your recovery codes? Choose **Lost your passkey, or forgotten your password?** on the page where you sign in. The code signs you in once, and then you can choose a new password or add a new passkey.

Otherwise, this helps:
<!-- always -->

Get a link that signs you in once. Let Componentor run, open one more terminal window, and write:

```sh mac linux
~/componentor-{version}/componentor-server login
```

With Docker:

```sh docker
docker exec componentor /app/componentor-server login
```

### The browser can't open the page

Then your site isn't running. [Start it again](install.md) as you did the first time. Your pages are still there.
