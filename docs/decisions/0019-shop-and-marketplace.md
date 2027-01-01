# 0019: The shop, which is also the marketplace

- **Status:** The founder decided the points under "Decided". The rest is ours and **not yet seen by the founder.** Steps 1 to 3 are built, and not in a release yet: what the plugin system needed, products, and cart, checkout and orders. Payment is off until an administrator turns it on, and Stripe is only for testing.
- **Date:** 2026-12-30. Planned to begin after motion in 0.8.0.
- **Scope:** One plugin that sells: products, orders, payment, subscriptions, and many sellers in one shop. Which data it has, what its pages and its API look like, what the plugin system lacks for it, and in which order we build it.

**How to read it:** **Decided** points come from the founder or from earlier records. Everything else is a recommendation with its reason.

**In short:** there is one plugin, `shop`. A marketplace is a shop where the part for several sellers is turned on, and componentor.com runs the same plugin as everybody else. Whoever has run a web shop before finds the same menus, the same words, the same fields and the same kind of API.

---

## Decided

- **The shop and the marketplace are one plugin** (the founder, 2026-12-30, and 0001/D44).
- **It's familiar to those who come from the most used web shop:** its admin, its data and its API (the founder, 2026-12-30).
- **The shop is free** (the founder, 2026-12-30). We earn on the marketplace and on hosting. *Why:* people expect a shop to be free, and every free shop can buy paid extensions.
- Subscriptions are built in, beginning with Stripe (0001/D54).
- Each payment provider is a plugin of its own, which reaches only that provider (0001/D55).
- Every plugin that is sold is reviewed in three steps (0001/D28). Commission is 0% on a developer's first $10,000, and then 15% (0001/D41).
- No API keys that live for ever (0001/D52).

## One plugin, with parts

1. **The parts are turned on in the shop's settings:** Several sellers, Subscriptions, and Licenses and releases. A small shop has none of them on, and sees nothing of them. *Why parts and not plugins:* they share orders, refunds and payouts. A plugin can't read another one's tables, so several plugins would each need a copy.
2. **Payment providers stay outside,** as decided. *Why it's still right:* only the plugin for Stripe can reach Stripe and use its key. A fault in the shop can't send a key anywhere.
3. **Finding and installing plugins is in the CMS and not in the shop.** **Plugins → Add new** asks a store for its list, and checks the signature itself. *Why:* a site without a shop must be able to install plugins too.

## Data

4. **A product is a type of content, `product`,** with a title, an address, a text, a short text, pictures, categories, tags and brands. *Why:* the builder, templates, lists, search engines, history and undo then work for products from the first day.
5. **What is written about a product is in its entry, and how many there are is in the shop's own table.** Prices, numbers, sizes, attributes and variations are fields of the entry, in the sections of Product data. When a product becomes live, the shop reads them and writes them in tables of its own, in the same transaction. The stock is only in the table `stock`. *Why:* a new price is then a draft like a new text: it can be seen first, published together with it, and undone. A sale must be able to say "only if there is one left", and undoing a change of the text must never bring back an old stock. *Changed while it was built:* the first plan had prices and variations only in the tables. Then a price would have gone live at once, while the text beside it waited, and history would have shown only half of what changed.
   - **The tables can always be made again** from the entries, except `stock`. So nothing is written twice by hand, and nothing can disagree for longer than a transaction.
6. **The tables and their columns have the names that people know:**

   | Table | What is in it |
   | --- | --- |
   | `products` | `type` (`simple`, `variable`, `grouped`, `external`), `sku`, `global_unique_id`, `regular_price`, `sale_price`, `date_on_sale_from`, `date_on_sale_to`, `tax_status`, `tax_class`, `manage_stock`, `stock_quantity`, `stock_status` (`instock`, `outofstock`, `onbackorder`), `backorders`, `low_stock_amount`, `sold_individually`, `weight`, `length`, `width`, `height`, `shipping_class`, `virtual`, `downloadable`, `download_limit`, `download_expiry`, `total_sales` |
   | `variations` | The same about price, stock and size, with the product and its attributes |
   | `attributes`, `attribute_terms` | Size and color, for the whole shop |
   | `orders` | `number`, `parent`, `type` (`order` or `refund`), `status`, `currency`, `total`, `total_tax`, `customer`, `billing_email`, `payment_method`, `payment_method_title`, `transaction_id`, `customer_note`, `created_via`, `prices_include_tax`, `date_paid`, `date_completed` |
   | `order_addresses` | `billing` and `shipping`, one row each |
   | `order_items` | `type` (`line_item`, `shipping`, `fee`, `coupon`, `tax`), `name`, `product`, `variation`, `quantity`, `subtotal`, `total`, and their tax |
   | `order_notes` | What happened with an order, and whether the customer sees it |
   | `customers`, `coupons`, `carts`, `reserved_stock` | As their names say |
   | `tax_rates`, `shipping_zones`, `shipping_methods` | Which rate, and which way of sending, for which places |
   | `downloads`, `webhooks`, `payment_events` | Files that a customer may fetch, who is told, and what a provider has told us, so that each is handled once |
   | `subscriptions`, `payment_tokens` | With the part Subscriptions |
   | `sellers`, `seller_entries`, `payouts` | With the part Several sellers |
   | `releases`, `reviews`, `licenses`, `activations` | With the part Licenses and releases |

   **As built,** the tables of step 2 are `products`, `variations`, `product_pages` (one row for each language), `product_terms` (what it's put under), `attributes` and `stock`. An attribute for the whole shop is a content type that has no page, `product_attribute`, with its choices as rows in it, so there is no table `attribute_terms`. *Why:* it's then written, translated and undone like everything else. `tax_status`, `tax_class`, `shipping_class`, downloads and `total_sales` come with step 3, because nothing uses them before that.

   **As built in step 3,** there is `tax_class`, and the tables `carts`, `cart_items`, `orders`, `order_addresses`, `order_items`, `order_notes`, `order_emails`, `customers`, `coupons`, `tax_rates`, `shipping_zones`, `shipping_methods` and `gateways`. Some things are not as this table says:

   - **There is no `reserved_stock` and no `payment_events`.** `stock` says how many are free. An order takes its things in the step that writes it, only if there are enough, and `holds_stock` on the order says whether it has them. They're given back once, in the step that turns that off. What a provider says is never counted: each change of an order is made only from the state it was read in, and the provider is asked how it stands. So the same news twice does nothing the second time. *Why:* two tables less that could disagree with the order.
   - **The email address of whoever bought is only in `order_addresses`,** and `customer` is a code. *Why:* it's then in one place, and deleting a person takes it away from there.
   - **An order's `id` is 32 random letters, and its `key` 64.** The page of an order is opened with the key. `number` is one more than the highest, from 1001.
   - **Not yet:** `total_sales`, `shipping_class`, downloads, how often one customer can use a coupon, and coupons for some products only.

7. **Money is a whole number in the smallest unit of its currency,** such as 24900 for 249 kroner. A line keeps what it cost when it was sold, so a new price never changes an old order. Taxes are rounded once for each line. *Why:* decimals lose øre, and the four databases round differently.
8. **An order's states are the usual ones:** `checkout-draft`, `pending`, `processing`, `on-hold`, `completed`, `cancelled`, `refunded` and `failed`. Stock is reserved while somebody pays, taken when it's `processing`, `on-hold` or `completed`, and given back when it's cancelled or fails.
   - **As built:** an order on invoice is `on-hold` until somebody writes that it's paid. One that costs nothing is `processing` at once. One with a provider is `pending` for 60 minutes, which the owner can change. Then it's stopped at the provider first, and cancelled after that. If the money comes anyway, the order takes its things again. When they're sold, it's `on-hold` with a note, and a person decides. The same goes for a wrong amount.
   - **Money back** is an amount, and the shop works out how much of it was tax. The things go back to the stock only when everything is paid back. A provider that doesn't answer is asked about the same refund again, and never for a second one.
9. **An order with things from several sellers** has one order for each seller below it, with `parent`. The customer sees and pays one.
10. **What a seller has earned is a list of entries that are never changed.** A refund is a new entry. The balance is their sum. *Why:* it can always be shown where an amount came from.

## The pages

11. **Two menus, in the order that people know:**
    - **Shop:** Home, Orders, Customers, Coupons, Reports, Settings, Status. With their parts on: Subscriptions, Sellers, Payouts, Licenses and Reviews of what is sent in.
    - **Products:** All products, Add new, Brands, Categories, Tags, Attributes.
    - **As built, they're one part of the menu with the name of the shop:** Home, Products, Attributes, Brands, Product categories and Product tags. *Why:* there's one page about the shop so far, and a menu with one place in it helps nobody. All plugins with several places have a part of their own like this. **Shop** gets its own when it has orders.
12. **The page of a product** has the text first, then **Product data** with the type at the top and the tabs General, Inventory, Shipping, Linked products, Attributes, Variations and Advanced. Categories, tags, the picture and the gallery are at the side.
    - **As built,** each tab is a section that opens, as in every other type, and works with a finger and the keyboard. Pictures, the short text and what it's put under come first, before the sections. **Stock and variations** is a panel of the shop's own below them: there people count, make every variation out of the attributes, and give all of them one price. A tab Advanced comes when something is in it.
13. **The list of orders** has a tab with a number for each state, a search, a filter for date and customer, and one action for many at once. An order shows the customer, both addresses, the lines, the totals, Refund, and the notes at the side.
14. **Settings** have the tabs General, Products, Tax, Shipping, Payments, Accounts and privacy, Emails, and Advanced.
15. **What we do better:** a new shop has four questions (country, currency, what is sold, how people pay) and then something to sell. Every page works with a finger and with the keyboard. What was changed can be undone, except money that has moved.
16. **In the builder:** products in a list, price, button to buy, choice of variation, cart, small cart, checkout, and My account. They're elements like the others, so a shop looks as its owner wants. The cart and checkout work without scripts.
    - **As built:** products in a list, price, stock, the choices, the facts (attributes, weight and size), and a button. The button is only there for what is sold at another address. *Why:* there's no cart yet, and a button that does nothing is a lie. In step 3 it becomes the one that puts something in the cart, and the choices become a choice.
    - **As built in step 3:** the choice and the button are one element, `buy`, because they're one form. With it come `cart`, `small-cart`, `checkout` and `order`. The shop has pages for the last three at once, at `/p/shop/`, and the owner can choose pages of their own. My account comes with step 4. Until then, the link in the email opens the order.
    - **The total that somebody saw goes along with the order.** If it has changed, nothing is ordered, and the new one is shown. *Why:* nobody must buy at another price than the one on the screen.
    - **After ordering, the visitor sees the order, with a link on to the provider.** That's one click more than elsewhere. *Why:* a form can only lead on to a website that its plugin was approved for, and the shop can't know those of every provider.
    - **The page of a product looks right at once,** without a template. The shop says what is around a product, and the site draws that until somebody makes a template for products. It stays when the shop is turned off, with the prices as they were, because nothing live can change then. *Changed while it was built:* the plan was to make a template in the database when the shop is turned on. Then a newer shop could never improve it, and it would stay when the shop is removed.
17. **A seller has pages of their own** on the site: products, orders, earnings and payouts. They see only what is theirs, and never get into the admin.

## The API

18. **It has the resources and fields that developers know,** under the site's own API: `products` with `variations`, `attributes`, `categories`, `tags` and `brands`; `orders` with `refunds` and `notes`; `customers`; `coupons`; `taxes`; `shipping/zones`; `payment_gateways`; `reports`; `settings` and `webhooks`. An order has `billing`, `shipping`, `line_items`, `shipping_lines`, `fee_lines`, `coupon_lines`, `tax_lines` and `meta_data`.
    - **As built, `description` isn't there.** The long text of a product is a page with elements, and it's read and written as the content of any other entry, at `/api/v1/entries/<id>`. A picture is there with its id, and `/api/v1/media/<id>` has the rest.
19. **The habits are the same too:** amounts are texts such as `"249.00"`, lists take `page`, `per_page`, `search`, `after`, `before`, `order` and `orderby`, and each resource has `batch`.
20. **One for the shop window,** for those who make their own front end: `cart`, with `add-item`, `update-item`, `remove-item`, `apply-coupon`, `remove-coupon`, `update-customer` and `select-shipping-rate`, and `checkout`. It gives a cart token, and amounts in the smallest unit with the currency beside them.
21. **What is different, and why:**
    - **An `id` is a text and not a number,** as everywhere in Componentor (0002). `number` is the running number of an order.
    - **No key and secret that live for ever.** A program connects with OAuth, as with the rest of the API. **As built,** the site's API so far only takes whoever is signed in to the dashboard, and programs that connect with OAuth get the AI tools. So other programs can't reach the products before the API takes OAuth too. That's for the whole API and not for the shop alone, and must be there before step 3 is out. **It is there now:** a program asks for the API and an AI tool for its tools, and a token for one of them opens nothing in the other. Whoever connects it also chooses whether it may use what plugins have. It never gets more rights than that person has.
    - **A program can't pay money back, and can't choose how people pay,** also when it has the rights of an administrator. It's told so with 403 and `only_people`.
    - **The cart and the checkout are open to everybody,** and each cart has a secret key that comes with the first answer.
    - **What it says is what is written now,** also when it isn't published. `has_changes` says so. A change goes live at once when the product was live and had no draft that waits. Otherwise the program must say `"status": "publish"`. *Why:* a program that corrects a number must not publish the half-written text of a person.
    - **`status` is `publish`, `draft` or `trash`,** and an AI tool makes drafts unless it's told to publish.
    - **So a program made for another shop doesn't work unchanged.** It needs a new address, another sign-in, and ids as text. The fields that it reads and writes stay.
22. **Webhooks** have the usual topics (`order.created`, `order.updated`, `order.deleted`, and the same for products, customers and coupons, and `product.published`). Each is signed with HMAC-SHA256, and tried again when nobody answers.
23. **Hooks for other plugins** cover prices, the cart, checkout, a new state of an order, payment, refunds, emails, shipping and taxes, with the familiar words in their names.
24. **AI tools** can do what the API can, with the rights of whoever connected them. Paying back money and paying out to sellers always take a person.

## The marketplace on componentor.com

25. **It's the shop with Several sellers, Subscriptions, and Licenses and releases turned on.** A plugin, a theme or a pack of elements is a downloadable product with releases.
26. **A release is offered only when its review is done,** and it carries the signature that every site checks. The store can take one back, and sites are told.
27. **A license** belongs to a buyer and counts the sites where it's in use. When it ends, the plugin goes on working, and gets no more updates. *Why:* a site must never stop because a payment did.
28. **Sellers are paid through Stripe Connect,** which also checks who they are. What the seller, the buyer and we must have on paper about VAT is written down before the first sale.

## What the plugin system needs first

The shop is the first plugin that needs these. Each is made for every plugin, and not for ours only.

29. | What | Now | Needed |
    | --- | --- | --- |
    | Types of content | A plugin can read what is published | It can bring a type, and write its entries |
    | The page where an entry is written | Nothing | A panel of the plugin's own, saved together with the entry |
    | API | Pages, forms and calls of its own | Resources in the site's API, with its sign-in |
    | Questions to tables | Filters, sorting, count and sum | A sum for each day, state or product, for reports |
    | Hooks | Only the site's own | A plugin can offer hooks to others. Payment providers and shipping need it |
    | Time | Only when asked | At a set time, for renewals and for carts that were left |
    | Emails | To an address that the owner typed | To the customer of an order, with a permission of its own |
    | After a form | Only to a page of the site | On to a payment provider, and the visitor is told where |
    | Webhooks | Only to hosts that are named | To an address that an administrator types, never inside the network |
    | Size | 30 tables and 100 MB | 60 tables. The space is raised by the owner, with a warning long before it's full |

    **As built,** all of it is there, for every plugin, with an SDK, a place in the stand-in for tests, a page in [the docs](../plugins/README.md), and plain words on the page where a plugin is approved:

    - **Types:** `types` in `plugin.json`, and the permission `write-entries:<type>`. An entry of a plugin's type is as all others: drafts, history, undo, languages, search and AI tools. Before something becomes live, the function in `saves` is asked. It can say no with a reason, or answer with rows for its own tables. The site writes both in one transaction, so there's never one without the other. When the plugin is off, what is live stays as it is, and people go on with drafts. When it's deleted for good, the type is the site's own, with everything in it.
    - **The page around an entry:** `page` in a type, which the site draws until it has a template of its own, or the plugin is removed.
    - **The panel** has parts, buttons and forms as the plugin's pages have, and knows which entry it's beside. Its buttons wait for the editor's own saving, and aren't sent when that fails. So no plugin reads an entry from before the press.
    - **API:** `api`, at `/api/v1/plugins/<slug>/<resource>`. Each says which right it needs, and the site asks for that before the plugin hears of it.
    - **Sums:** `groups` by a column, or by the hour, day or any other period of a time, by the clock where people are.
    - **Hooks for others:** `offers`. Another plugin answers `shop:payment` as it answers a hook of the site. One that is asked this way can't ask others in turn, so nothing goes in a ring.
    - **Time:** `times`, every so many minutes, from 5, or at a time of the day. What was missed while the site was off is done once.
    - **Email to a person:** `email-people:<table>`. The plugin gives a row and a column, and the site finds the address in it. So a plugin can never write to anybody who isn't in its data.
    - **After a form:** on to another address, only at hosts that are approved. The visitor sees where it leads and follows the link.
    - **Webhooks:** `webhook:<setting>`. The addresses are what an administrator has typed in that setting, the site signs what is sent, and addresses inside the network are refused each time, as everywhere else.
    - **Added in step 3:** `remember-visitors`, so that a plugin knows the same visitor again by a cookie that only the site can read; pages of a plugin's own in `addresses`; open resources in `api`; `hears` and `tells`, for news from one plugin to another; `begins_with` on a secret, so that a key for real money can't even be typed; and `checks`, so that a plugin can ask whether something is signed with a secret that it never sees.
    - **Size:** 60 tables. The first page of the dashboard and the page of the plugin say it when four fifths of the space are used.

## Order

1. **What the plugin system needs** (Decision 29), with a small test plugin for each.
2. **Products:** data, pages, elements and API.
3. **Cart, checkout and orders,** with "pay on invoice" and Stripe in test mode, stock, taxes, shipping, coupons, refunds and emails.
   **As built,** what was decided on the way:
   - **Nothing can be bought until an administrator turns on a way to pay.** Home shows what is left to do. Pay on invoice is in the shop, and all others are plugins.
   - **Taxes are off until the owner says that the shop charges them.** The rate is that of the country it's sent to, in thousandths of a percent. One button fills in the usual rates of the countries that the shop sends to. Sending has the rate of what most of the cart's value has. *Not solved:* taxes for each state or postcode, and selling to businesses in other countries without tax.
   - **A coupon of a fixed amount is shared among the lines,** and the øre that are left go to the lines that lost the most by rounding. So the lines always add up to the total.
   - **Shipping has zones,** each with a fixed price, free from an amount, or picked up. A country that is in no zone can't be sent to.
   - **Emails** are to whoever bought (received, paid, sent, cancelled, paid back, and notes) and to the shop. Each is written in a table in the step that makes it true, and sent afterwards. One that didn't go is tried again for two days.
   - **What somebody has typed is in no email to the customer before money has come for the order.** That is names, addresses, the company, the phone number and the note. Until then the email says "Hello!", and has the lines, the sums, how to pay, and the link to the order's page, where everything is. Emails to the shop have it all. *Why:* an order on invoice, or one that costs nothing, needs no proof of who orders. Anybody could otherwise send their own words and links to strangers from the shop's address. An order that costs nothing never has money. One place in `letters.rs` decides it for all emails to the customer. For the same reason, an order that a program makes only gets a language that the shop has something in, because the language is in the link.
   - **How many there are counts at once, for all languages of a product,** so it takes the right to publish each of those that visitors see. What nobody sees yet can be counted by whoever may write it. `Counter` in `stock.rs` is the only way to write it for the panel, the API and AI tools. For an AI, that also takes the two switches that let it publish. Plugins ask with `Written::may`, and the answer is the `allowed` that the API has.
   - **Every five minutes** the shop asks about payments that nobody has told it about, tries again what didn't get an answer, and deletes carts that nobody has touched for 30 days.
   - **Stripe is a plugin of its own,** `plugins/stripe`, with Stripe's own page to pay on. It only takes keys for testing, and refuses anything that says it's real money. It can't be turned on before it has the secret of its webhook too.
   - **Terms and returns are pages that the owner writes and chooses** in the settings. The checkout leads to both beside the button, and so do the emails about an order. When there are terms, people agree to them before they order. Home says that the pages are missing until both are chosen, and people can order meanwhile. The shop has no legal text of its own: what must be there depends on the country and on what is sold.
   - **What the plugin system got for that:** `page` as a kind of setting, where people choose one of the site's published pages and the plugin asks where it is in a language; and `picture` in what a plugin gives an element, by the id of one of the site's pictures. The site finds its files each time, so a picture that is replaced or deleted is right in every cart at once.
   - **Roles know the content types of plugins whenever they came,** also when a plugin was installed before the site was set up.
   - **Not yet:** orders that a program or the owner makes, and money that is paid back at Stripe and not in the shop.
4. **Reports, webhooks, the customer's own pages, and bringing in another shop** through the importer.
5. **Subscriptions.**
6. **Licenses and releases, and Plugins → Add new** in the CMS.
7. **Several sellers, reviews and payouts.** Then the marketplace opens on componentor.com, first with free plugins.

Steps 1 to 4 make a shop that can be used, so they come out before the rest.

**Before real money goes through it:** a security review of its own, a trial of every payment that is interrupted halfway, and the founder's yes to turning payment on.

## Testing

- All four databases, and all three browsers. A purchase from the first page to the email, also without scripts, with a finger and with the keyboard alone.
- **Two people buy the last one at the same moment:** one gets it.
- **A provider tells us the same thing twice, late, or in the wrong order:** the order is right, and nobody is charged twice.
- **Sums:** for many made-up orders, the lines, taxes, discounts, refunds, commission and payouts always add up to the øre.
- A seller never sees another seller's orders or customers.
- The shop is updated and turned off while people buy.

## Not in the first version

Reviews from customers, a cash register, several currencies in one shop, bookings, and stock in several places.
