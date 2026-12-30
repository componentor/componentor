# Forms

Forms for the website builder. Somebody puts the element **Form** on a page, writes what they want to know, and finds the answers in the dashboard.

- **Elements:** a form, a question with one line or more, one of several choices, several of them, and a dropdown.
- **Answers** are on the page **Answers** in the menu. An email can tell you about each new one: choose the address in the settings of the plugin.
- **Spam:** the site takes answers only from its own pages, and not many at once from one place. A field that people don't see tells programs apart.
- **Personal data:** an answer belongs to the person whose email address is in it. The site finds and deletes it on its page for personal data.

It uses nothing from other websites. What it may do is in `plugin.json`, and an administrator approves it.

Build it from the folder of the repository:

```sh
cargo build --release -p componentor-forms-plugin --target wasm32-unknown-unknown
```
