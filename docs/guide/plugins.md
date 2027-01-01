# Add a *plugin*

A plugin adds something to your site: an element for your pages, a page in the dashboard, or a tool for an AI. Each one runs apart from the rest of the site, and may only do what you have said yes to.

Four come with Componentor, and do nothing until you install them:

- **Email** sends the invitations to your site, through your own mail server or a supplier. [Send email](email.md) says how.
- **Forms** lets you make forms in the page builder, such as a contact form, and shows you the answers.
- **Shop** is for selling: products with stock and variations, a cart, a checkout, and orders.
- **Stripe** lets people pay by card in the shop. It's only for testing so far, so no real money is moved.

## Install one

1. In the dashboard, choose **Plugins**.

2. Under **Comes with Componentor**, choose **Install Email**, **Install Forms**, **Install Shop** or **Install Stripe**.

3. Read **What it wants to do** and **What it adds**. A plugin can't do anything else.

4. Choose **Approve and install**. It's tried first. If it doesn't work, your site stays as it is.

If it says **It needs its settings first**, open **Settings** and fill them in.

## Make a form

Install **Forms**, and open a page in the page builder. Drag **Form** into it, and change the questions as you change any other text. The answers come to **Answers** in the menu of the dashboard. In the settings of the plugin, you can choose an address that hears about each new one. That takes the plugin **Email** too.

## Show products

Install **Shop**, and choose your currency in its settings. In the menu of the dashboard, **Products** is now under **Shop**.

1. Choose **Products** and then **New**. Write the name and a text, and add a picture.

2. Open **General** and write the price. For something that comes in sizes or colors, choose **With variations** as the kind of product. Then write what it differs in under **Attributes**, such as *Size* with one choice on each line, and turn on **Use it for variations**.

3. Under **Stock and variations**, choose **Make every variation**, and give all of them a price. If you turned on **Count how many there are**, write the number there too.

4. Choose **Publish**. The product has a page of its own, with its picture, price and text.

To show several on another page, drag **Products** into it in the page builder.

A product that's sold somewhere else can have a button that leads there: choose **Sold at another address**.

## Sell them

Nobody can buy before you turn on a way to pay. **Home** under **Shop** shows what is left to do.

1. Open **Shipping**, and make a zone with the countries you send to. Then add a way to send: a fixed price, free from a certain amount, or picked up at your place.

2. If you charge taxes, turn that on in the settings of the plugin. Then open **Taxes** and choose **Fill in the usual rates**. **Check them:** you know best which taxes your shop must charge.

3. Open **Payments** and turn on **Pay on invoice**. You send the invoice yourself, and write on the order when it's paid.

Install **Email** too, or nobody gets a receipt. Each order comes to **Orders**. There you write that it's paid and sent, add a note, or pay money back. An order that's cancelled gives its things back to the stock.

**Drag Small cart into the header of your site** so that people find the way back to their cart.

**You must have your own terms.** Write them on a page, and write its address in the settings of the plugin. Then people must agree to them before they order. What the law says about buying online where you are, such as the right to return things, is yours to follow.

## One from somebody else

There is no marketplace yet. If somebody gives you a plugin, it's a file that ends with `.tar.gz`. Choose it under **Add a plugin**.

Then the page says **We don't know who made this**, and shows a long number, the fingerprint of the key that it's signed with. Ask whoever made it if the number is right. Only go on if you trust them: a plugin can't do more than you approve, but it can misuse what you do approve.

[Make one yourself](https://github.com/componentor/componentor/tree/main/docs/plugins) if you can write some Rust.

## Turn it off, go back or remove it

- **Turn off** stops it at once. It keeps everything. What its elements show on your pages stays as it was for as long as it's right, and nobody can change it before you turn it on again.
- **Go back** brings the version before, after an update.
- **Remove** puts it aside for 30 days. Until then you can bring it back. After that it's deleted with everything that it has kept, so choose **Get a copy** first if you may need it.

**Email, Forms, Shop and Stripe follow Componentor's own updates.** If a new version wants to do more than you've approved, the old one goes on until you've looked at it.

## If something goes wrong

- **A plugin that fails again and again is paused,** and the page says why. Your site goes on without it.
- **If the site itself has trouble,** whoever runs the server can start it with `componentor-server --without-plugins`. Nothing about them changes, and they're back the next time.

## What it knows about people

When somebody asks what you have about them, choose **Look for a person** under **Plugins**, and type their email address. You see what each plugin has, and can download or delete it.
