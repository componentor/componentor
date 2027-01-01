# Stripe

A way to pay in [the shop](../shop). It comes with the program, is free, and is off until an administrator turns it on.

**Only test mode.** Keys for real money aren't accepted, and anything from Stripe that says it's about real money is refused.

- The visitor pays on a page of Stripe, so the site never sees a card.
- The shop only believes what the plugin has read from Stripe with your key. What comes to the webhook just says that there is something to read, and its signature is checked first.
- Money goes back from the order in the dashboard, and never twice, however often it's asked for.

To set it up: make a key and a webhook in a sandbox at Stripe, type both in the settings of the plugin, and turn the way to pay on under Shop, Payments. The address of the webhook is on the page of the plugin.

Build it from the folder of the repository:

```sh
cargo build --release -p componentor-stripe-plugin --target wasm32-unknown-unknown
```
