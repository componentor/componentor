//! The site's languages (record 0004, decision 4). The main one is the option `main_language`.
//!
//! A site that has posts already gets its first language here, because every post needs one
//! (decision 11). Nobody has said which it is, so it's English. Every copy of a site runs this by itself,
//! so the rows have the same ids and times on all of them.
use componentor_migrations::Step;
use laravel::db::{Connection, Values, col};
use laravel::str::Uuid;
use laravel::time::Timestamp;
use serde_json::json;

const LANGUAGE: Uuid = Uuid::from_u128(0x01a2_9b0c_3c00_7000_8000_0000_0000_0001);
const OPTION: Uuid = Uuid::from_u128(0x01a2_9b0c_3c00_7000_8000_0000_0000_0002);

pub fn change(step: &mut Step) {
    step.add_table("languages", |table| {
        // The columns every record table has: a UUIDv7 id made by the core, a version for optimistic
        // concurrency, per-field sync clocks, and two times (record 0002, decisions 1, 4, 10, 15).
        // No foreign keys: a replica may hold only part of a site and receive rows in any order.
        // The binary collation makes MySQL and MariaDB compare text exactly, like the others.
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.big_integer("version");
        table.jsonb("clocks");
        table.string("tag").length(35).unique();
        table.string("name").length(64);
        // Its part in addresses, such as `no` for `nb`.
        table.string("path").length(35).unique();
        // How an AI should sound when it translates.
        table.text("tone");
        table.string("fallback").length(35).nullable();
        table.big_integer("position");
        table.boolean("visible");
        table.timestamp("created_at");
        table.timestamp("updated_at");
    })
    .filled_by(first_language);
}

async fn first_language(db: &Connection) -> laravel::Result<()> {
    if !db.table("posts").exists().await? {
        return Ok(());
    }
    // 2026-12-22 00:00 UTC.
    let at = Timestamp::from_second(1_797_897_600)?;
    let new = |id: Uuid| {
        Values::new()
            .set("id", id)
            .set("version", 1_i64)
            .set("clocks", json!({}))
            .set("created_at", at)
            .set("updated_at", at)
    };
    let language = new(LANGUAGE)
        .set("tag", "en")
        .set("name", "English")
        .set("path", "en")
        .set("tone", "")
        .set("fallback", None::<String>)
        .set("position", 0_i64)
        .set("visible", true);
    db.table("languages").insert(language).await?;
    if !db
        .table("options")
        .filter(col("name").eq("main_language"))
        .exists()
        .await?
    {
        let main = new(OPTION)
            .set("name", "main_language")
            .set("value", json!("en"))
            .set("autoload", true)
            .set("secret", false)
            .set("source", "core");
        db.table("options").insert(main).await?;
    }
    Ok(())
}
