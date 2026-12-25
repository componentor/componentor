//! Each language version of a post is a post of its own, and a group links them (record 0004, decisions 6
//! and 11). Posts that exist get the site's main language and a group of their own.
//!
//! The columns may be NULL only because an older version, which doesn't know them, may still be adding
//! posts. The core always fills them.
use componentor_migrations::Step;
use laravel::db::{self, Connection, Values, col};

pub fn change(step: &mut Step) {
    step.add_column("posts", "language", |table| {
        table.string("language").length(35).nullable();
    })
    .filled_by(main_language);
    step.add_column("posts", "translation_group", |table| {
        table.uuid("translation_group").nullable();
    })
    .filled_by(own_group);
    // At most one post per language in a group.
    step.add_unique("posts", ["translation_group", "language"]);
}

async fn main_language(db: &Connection) -> laravel::Result<()> {
    let main = db.table("options").filter(col("name").eq("main_language"));
    let main: Option<serde_json::Value> = main.value("value").await?;
    let main = main.as_ref().and_then(serde_json::Value::as_str).unwrap_or("en");
    db.table("posts").update(Values::new().set("language", main)).await?;
    Ok(())
}

/// The post's own id, so every copy of a site works out the same group.
async fn own_group(db: &Connection) -> laravel::Result<()> {
    db::query!(db, "UPDATE posts SET translation_group = id")
        .update()
        .await?;
    Ok(())
}
