//! Tools for the AI that people have connected to the site.
//!
//! ```json
//! "tools": {
//!   "find_answers": {
//!     "function": "find_answers", "needs": "manage_options",
//!     "description": "Find what people have answered in a form. `form` is its name.",
//!     "input": { "form": { "type": "string", "required": true }, "most": { "type": "integer" } }
//!   }
//! }
//! ```
//!
//! The function gets the arguments as an object, checked against `input`, and answers with any JSON. The kinds are `string`,
//! `integer`, `number` and `boolean`, and `choices` lists the texts that can be chosen.
//!
//! - **Each tool is off** until an administrator turns it on for the site. The AI sees which plugin it's from, and gets its
//!   answers marked as text from outside.
//! - A tool that changes something says `"changes": true`. Then only a connection that may change things has it.
//! - Only people with the right in `needs` have it: `manage_options` when it isn't there.
