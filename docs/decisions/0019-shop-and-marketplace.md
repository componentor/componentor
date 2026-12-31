# 0019: The shop, which is also the marketplace

- **Status:** The founder decided the points under "Decided". The rest is ours and **not yet seen by the founder.** Nothing is built.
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
5. **What is sold is in the shop's own tables:** prices, stock and variations. *Why:* a sale must be able to say "only if there is one left", and undoing a change of the text must never bring back an old stock.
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

7. **Money is a whole number in the smallest unit of its currency,** such as 24900 for 249 kroner. A line keeps what it cost when it was sold, so a new price never changes an old order. Taxes are rounded once for each line. *Why:* decimals lose øre, and the four databases round differently.
8. **An order's states are the usual ones:** `checkout-draft`, `pending`, `processing`, `on-hold`, `completed`, `cancelled`, `refunded` and `failed`. Stock is reserved while somebody pays, taken when it's `processing`, `on-hold` or `completed`, and given back when it's cancelled or fails.
9. **An order with things from several sellers** has one order for each seller below it, with `parent`. The customer sees and pays one.
10. **What a seller has earned is a list of entries that are never changed.** A refund is a new entry. The balance is their sum. *Why:* it can always be shown where an amount came from.

## The pages

11. **Two menus, in the order that people know:**
    - **Shop:** Home, Orders, Customers, Coupons, Reports, Settings, Status. With their parts on: Subscriptions, Sellers, Payouts, Licenses and Reviews of what is sent in.
    - **Products:** All products, Add new, Brands, Categories, Tags, Attributes.
12. **The page of a product** has the text first, then **Product data** with the type at the top and the tabs General, Inventory, Shipping, Linked products, Attributes, Variations and Advanced. Categories, tags, the picture and the gallery are at the side.
13. **The list of orders** has a tab with a number for each state, a search, a filter for date and customer, and one action for many at once. An order shows the customer, both addresses, the lines, the totals, Refund, and the notes at the side.
14. **Settings** have the tabs General, Products, Tax, Shipping, Payments, Accounts and privacy, Emails, and Advanced.
15. **What we do better:** a new shop has four questions (country, currency, what is sold, how people pay) and then something to sell. Every page works with a finger and with the keyboard. What was changed can be undone, except money that has moved.
16. **In the builder:** products in a list, price, button to buy, choice of variation, cart, small cart, checkout, and My account. They're elements like the others, so a shop looks as its owner wants. The cart and checkout work without scripts.
17. **A seller has pages of their own** on the site: products, orders, earnings and payouts. They see only what is theirs, and never get into the admin.

## The API

18. **It has the resources and fields that developers know,** under the site's own API: `products` with `variations`, `attributes`, `categories`, `tags` and `brands`; `orders` with `refunds` and `notes`; `customers`; `coupons`; `taxes`; `shipping/zones`; `payment_gateways`; `reports`; `settings` and `webhooks`. An order has `billing`, `shipping`, `line_items`, `shipping_lines`, `fee_lines`, `coupon_lines`, `tax_lines` and `meta_data`.
19. **The habits are the same too:** amounts are texts such as `"249.00"`, lists take `page`, `per_page`, `search`, `after`, `before`, `order` and `orderby`, and each resource has `batch`.
20. **One for the shop window,** for those who make their own front end: `cart`, with `add-item`, `update-item`, `remove-item`, `apply-coupon`, `remove-coupon`, `update-customer` and `select-shipping-rate`, and `checkout`. It gives a cart token, and amounts in the smallest unit with the currency beside them.
21. **What is different, and why:**
    - **An `id` is a text and not a number,** as everywhere in Componentor (0002). `number` is the running number of an order.
    - **No key and secret that live for ever.** A program connects with OAuth, as with the rest of the API.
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

## Order

1. **What the plugin system needs** (Decision 29), with a small test plugin for each.
2. **Products:** data, pages, elements and API.
3. **Cart, checkout and orders,** with "pay on invoice" and Stripe in test mode, stock, taxes, shipping, coupons, refunds and emails.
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
