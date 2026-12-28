//! What people write can have parts inside each other as deep as the editor allows. MariaDB refused JSON with 32 levels,
//! and one list inside another takes six.
use componentor_migrations::Step;

/// Everything that holds fields, and the history with whole copies of them.
const WRITTEN: [(&str, &str); 7] = [
    ("posts", "fields"),
    ("drafts", "fields"),
    ("terms", "fields"),
    ("users", "fields"),
    ("media", "fields"),
    ("revisions", "snapshot"),
    ("revisions_for_later", "snapshot"),
];

pub fn change(step: &mut Step) {
    for (table, column) in WRITTEN {
        step.allow_deep_json(table, column);
    }
}
