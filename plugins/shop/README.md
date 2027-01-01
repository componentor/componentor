# Shop

A shop for a site: products with stock and variations, a cart, a checkout, orders, taxes, shipping and coupons. It comes with the program, is free, and is off until an administrator turns it on.

- **Products** are written like everything else on the site, with drafts, history and languages. A product can be simple, have variations such as sizes, be several products together, or be sold at another address.
- **Beside a product** you write how many there are, and make all of its variations at once.
- **Categories, tags, brands and attributes** have places of their own in the menu.
- **Elements:** a list of products, the price, the stock, facts, the choice of a variation with a button to buy, the cart, a small cart for the top of the pages, the checkout, and the order with its receipt.
- **Cart, checkout and order have pages at once,** and work without scripts. Put the elements on pages of your own if you want them to look another way, and choose those pages in the settings.
- **Orders** have a list with a tab for each state, notes, emails to whoever bought, and Pay back.
- **Coupons, shipping and taxes** have a page each. The usual taxes of a country can be filled in with one button.
- **The page Home** shows what is left before somebody can buy, how much there is for sale, and what is about to run out.
- **For programs,** everything is at `/api/v1/plugins/shop/`. AI tools can find and write products and find orders, when an administrator allows it.

**Nobody can buy before an administrator turns on a way to pay,** under Shop, Payments. **Pay on invoice** is in the shop: the order waits until you write that it's paid. Other ways are plugins of their own, such as [Stripe](../stripe), which is only for testing so far.

How many there are of something is taken in the same step as the order is written, so two people never get the last one. It's given back when the order is cancelled, isn't paid in time, or is paid back in full.

Amounts are whole numbers in the smallest unit of the currency in the shop's tables, and texts such as `249.00` in the API. Only the cart and the checkout have whole numbers there too, because those who make a shop window calculate with them.

## Products over the API

The answers have the names that programs for online shops know. `id` is a text, and amounts are texts.

| | |
|---|---|
| `GET /products` | Those that visitors see. `page`, `per_page` (at most 100), `search`, `status`, `type`, `sku`, `category`, `tag`, `brand`, `language`, `orderby` (`date`, `title` or `price`) and `order` (`asc` or `desc`) choose which. How many there are is in the header `x-total`. |
| `POST /products` | A new one. It's live at once, unless `status` is `draft`. |
| `GET`, `PUT`, `DELETE /products/<id>` | One of them. What isn't mentioned stays as it is, and one that is deleted goes to the trash. |
| `/products/<id>/variations`, and `/<variation>` after it | What it's sold as |
| `POST /products/batch` | Up to 50 in `create`, `update` and `delete` |
| `/products/categories`, `/products/tags`, `/products/brands`, and `/<id>` after them | What products are put under. A product has their ids. |
| `/products/attributes`, and `/<id>` or `/<id>/terms` after it | What products differ in, for the whole shop |

A product that somebody is working on isn't published by a program: when its draft has changes that visitors can't see, a new change waits there too, until `"status": "publish"` is sent. `has_changes` says so.

## Orders and rules over the API

Only administrators, and programs that they have connected, reach these.

| | |
|---|---|
| `GET /orders`, and `/<id>` | `page`, `per_page`, `search` and `status` choose which |
| `PUT /orders/<id>` | Another `status` |
| `/orders/<id>/notes`, and `/orders/<id>/refunds` | Read them, or add one |
| `GET /customers`, and `/<id>` | Those who have ordered |
| `/coupons`, `/taxes`, `/shipping/zones`, and `/shipping/zones/<id>/methods` | Read, make, change and delete |
| `/payment_gateways`, and `/<id>` | Read, or change |

**Only a person can pay money back and choose how people pay.** A program is told no.

## A shop window of your own

Anybody can call these. The answer to the first call has the header `visitor-token`: send it along afterwards, and keep it secret, because it's the key to that cart.

| | |
|---|---|
| `GET /cart` | What is in it, what it costs, and the ways to send it and to pay |
| `POST /cart/add-item` | `id`, `quantity`, and `variation_id` or `variation` |
| `POST /cart/update-item`, `/cart/remove-item` | `key`, and `quantity` |
| `POST /cart/apply-coupon`, `/cart/remove-coupon` | `code` |
| `POST /cart/update-customer` | `billing_address` and `shipping_address` |
| `POST /cart/select-shipping-rate` | `rate_id` |
| `POST /checkout` | The addresses, `payment_method`, `customer_note`, `agrees_to_terms`, and the `total` that was shown |

When the total has changed meanwhile, `/checkout` answers with the new one and orders nothing.

## A way to pay

A plugin answers the hook `shop:payment`. What it's asked, and what it answers, is written at the top of `src/paying.rs`. When it hears something from the provider, it tells the shop with `shop:payment` too.

Build it from the folder of the repository:

```sh
cargo build --release -p componentor-shop-plugin --target wasm32-unknown-unknown
```
