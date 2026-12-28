//! The Event log has one line for a sitting, as the history has one version. So a change says whether a later save took its
//! place, and which one the sitting began with (record 0006, decision 19).
use componentor_migrations::Step;
use laravel::db::Connection;

pub fn change(step: &mut Step) {
    step.add_column("changes", "superseded", |table| {
        table.boolean("superseded").default(false);
    });
    // The action that the sitting began with. Empty for the first one, and for what was written before this.
    step.add_column("changes", "sitting", |table| {
        table.uuid("sitting").nullable();
    });
    // Not with `filled_by`: an older version may have saved more since the marks were set aside.
    step.write(mark, nothing);
    // After it, because it's faster to make than to change.
    step.add_index("changes", ["superseded", "seq"]);
}

/// A save that a later one took the place of has no version left in the history, and nothing else deletes versions.
async fn mark(db: &Connection) -> laravel::Result<()> {
    let mark = "UPDATE changes SET superseded = TRUE \
                WHERE entity_kind = 'draft' AND superseded = FALSE AND NOT EXISTS (\
                    SELECT 1 FROM revisions WHERE revisions.entity_kind = 'draft' \
                    AND revisions.entity_id = changes.entity_id AND revisions.number = changes.revision)";
    db.query(mark).statement().await?;
    Ok(())
}

async fn nothing(_: &Connection) -> laravel::Result<()> {
    Ok(())
}
