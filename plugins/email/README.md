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

## Settings

| Supplier | Setting | |
|---|---|---|
| `sendgrid` | `host` | `api.sendgrid.com`, or `api.eu.sendgrid.com` for data that stays in the EU |
| | `key` | a key that may only send email (`mail.send`) |
| | `webhook_key` | the public key that SendGrid shows when signed event calls are turned on. Without it, no report is believed |
| | `suppression_key` | a second key that may only remove addresses from its lists. Leave it empty if others send from the same account, because they share those lists |
| `smtp` | `host`, `port` | the server. The port is 465, 587, 2525 or 25 |
| | `security` | `starttls`, `tls`, or `none`, which works only in development and to this computer |
| | `username`, `password` | both or neither |
| `log` | | none. It delivers nothing. The whole text is in the log only in development |

## Adding a supplier

1. Write one file in `src/suppliers/` that implements `Supplier`.
2. Add it to the list in `src/suppliers.rs`.
3. Name the hosts it reaches in `plugin.json`, because an administrator approves them. A test fails until they're there.

Another package adds its own with `Suppliers::ours().with(...)`.

## What it can't do

It has no database, no files, and no settings but its own. It reaches only the hosts of the chosen supplier, follows no redirects, uses no proxy, and limits both the time and the length of every answer.

In the plugin sandbox, the host makes the connections and the plugin keeps the rest. For HTTPS that is one request at a time. For SMTP, the host must offer a connection that:

- goes only to the host and port in the settings;
- starts in plain text and can be turned into TLS midway (STARTTLS) or is TLS from the start;
- has its certificate checked by the host, with no way for the plugin to turn that off;
- has a time limit and a limit on what is read.
