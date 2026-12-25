//! Sequences that use every kind of change.

use componentor_migrations::{Migration, Plan, Release, Releases, Sequence, Step};
use laravel::db::schema::Blueprint;
use laravel::db::{self, Connection, Driver};

pub static BLOG: Sequence = Sequence::new(
    "blog",
    "0.4.0",
    &[
        Releases::new(
            "0.1.0",
            &[],
            &[Migration::new("1_posts.rs", posts), Migration::new("1_tags.rs", tags)],
        ),
        Releases::new("0.2.0", &[], &[Migration::new("2_subtitle.rs", subtitle)]),
        Releases::new("0.3.0", &[], &[Migration::new("3_cleanup.rs", cleanup)]),
        Releases::new("0.4.0", &[], &[Migration::new("4_links.rs", links)]),
    ],
);

/// The program as it was when only the first release existed.
pub static BLOG_0_1: Sequence = Sequence::new(
    "blog",
    "0.1.0",
    &[Releases::new(
        "0.1.0",
        &[],
        &[Migration::new("1_posts.rs", posts), Migration::new("1_tags.rs", tags)],
    )],
);

/// Another sequence, with a migration that has the same name.
pub static SHOP: Sequence = Sequence::new(
    "shop",
    "0.1.0",
    &[Releases::new("0.1.0", &[], &[Migration::new("1_posts.rs", orders)])],
);

pub fn posts(step: &mut Step) {
    step.add_table("posts", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.big_integer("id").primary();
        table.string("title").length(100);
        table.jsonb("fields").nullable();
        table.boolean("open").default(true);
        table.big_integer("position").default(0);
        table.timestamp("published_at").nullable();
        table.uuid("author_id").nullable();
        table.index("title");
        table.unique(["author_id", "title"]);
    });
}

fn tags(step: &mut Step) {
    step.add_table("tags", tags_table).filled_by(first_tag);
}

fn tags_table(table: &mut Blueprint) {
    table.id();
    table.string("name").length(50).unique();
    table.string("color").length(20).default("red");
}

async fn first_tag(db: &Connection) -> laravel::Result<()> {
    db::query!(db, "INSERT INTO tags (name) VALUES ('news')")
        .insert()
        .await?;
    Ok(())
}

pub fn subtitle(step: &mut Step) {
    step.add_column("posts", "subtitle", |table| {
        table.string("subtitle").length(200).nullable();
    })
    .filled_by(subtitle_from_title);
    step.add_index("posts", "subtitle");
    step.remove_index("posts", "title");
}

async fn subtitle_from_title(db: &Connection) -> laravel::Result<()> {
    match db.driver() {
        Driver::MySql | Driver::MariaDb => db.query("UPDATE posts SET subtitle = CONCAT('About ', title)"),
        Driver::Postgres | Driver::Sqlite => db.query("UPDATE posts SET subtitle = 'About ' || title"),
    }
    .update()
    .await?;
    Ok(())
}

fn cleanup(step: &mut Step) {
    step.remove_unique("posts", ["author_id", "title"]);
    step.remove_column("posts", "open", |table| {
        table.boolean("open").default(true);
    });
    step.remove_table("tags", tags_table);
}

fn links(step: &mut Step) {
    // A key of two columns, and rows changed in place.
    step.add_table("links", |table| {
        table.big_integer("post_id");
        table.string("kind").length(20);
        table.string("target").length(100).nullable();
        table.primary(["post_id", "kind"]);
    });
    step.add_column("links", "weight", |table| {
        table.integer("weight").default(3);
    });
    step.add_unique("links", "target");
    step.write(one_down, one_up);
}

async fn one_down(db: &Connection) -> laravel::Result<()> {
    db.query("UPDATE posts SET position = position + 1").update().await?;
    Ok(())
}

async fn one_up(db: &Connection) -> laravel::Result<()> {
    db.query("UPDATE posts SET position = position - 1").update().await?;
    Ok(())
}

fn orders(step: &mut Step) {
    step.add_table("shop_orders", |table| {
        table.id();
        table.string("number").length(20);
    });
}

pub fn release(text: &str) -> Release {
    text.parse().unwrap()
}

pub fn names(plan: &Plan) -> Vec<&str> {
    plan.migrations
        .iter()
        .map(|migration| migration.name.as_str())
        .collect()
}

/// For runs whose messages don't matter.
pub fn quiet() -> &'static mut (dyn FnMut(&str) + Send) {
    Box::leak(Box::new(|_: &str| {}))
}
