# Email

Sends one email through the supplier that is chosen in its settings: SendGrid, any server that speaks SMTP, or one that only writes to the log. The rest of Componentor says what to send and to whom, and never knows who sends it.

```rust
let sender = Sender::open(&Suppliers::ours(), "sendgrid", &values, Surroundings::default())?;
match sender.send(&message).await {
    Outcome::Accepted { id } => {}                          // the supplier has it
    Outcome::TryAgain { after, maybe_sent, reason } => {}   // later, with the same message
    Outcome::Refused { reason } => {}                       // never
}
```

## As a plugin

`sandbox/` is the plugin that Componentor runs, and `plugin.json` says what it may do and which settings it has. The site draws the form for them on the page **Plugins**. It also makes the connections, checks the certificates and puts in the password and the key, so the plugin never sees either (record 0018, Decisions 22 and 23).

```sh
cargo build --release -p componentor-email-plugin --target wasm32-unknown-unknown
```

| Who sends it | Setting | |
|---|---|---|
| | `from`, `from_name` | who it's from |
| SMTP | `smtp_host`, `smtp_port` | the server. The port is 465, 587, 2525 or 25, or one that whoever runs the site's server has allowed |
| | `smtp_security` | `starttls` or `tls`. `none` is only for a mail server in the owner's own network, and then without a password |
| | `smtp_username`, `smtp_password` | both or neither |
| SendGrid | `sendgrid_host` | `api.sendgrid.com`, or `api.eu.sendgrid.com` for data that stays in the EU |
| | `sendgrid_key` | a key that may only send email (`mail.send`) |
| | `sendgrid_webhook_key` | the key that their event webhook signs with. Without it, nobody tells which emails never arrived |
| | `sendgrid_suppression_key` | a key that may only delete suppressions. Without it, the page can't take an address off their lists |

The emails that never arrived are on a page of their own in the dashboard. SendGrid sends them to `/p/email/reports`, and the site checks that they're signed.

An email that isn't taken is tried again for three days. The site does that, not the plugin.

## Adding a supplier

1. Write one file in `src/suppliers/` that implements `Supplier`.
2. Add it to the list in `src/suppliers.rs`.
3. Name the hosts that it reaches and its settings in `plugin.json`, because an administrator approves the hosts. Each setting begins with the name of the supplier there, such as `smtp_port`. A test fails until they're there.

Another package adds its own with `Suppliers::ours().with(...)`.

## What it can't do

It has no database, no files, and no settings but its own. It reaches only the hosts of the chosen supplier, follows no redirects, uses no proxy, and limits both the time and the length of every answer.
