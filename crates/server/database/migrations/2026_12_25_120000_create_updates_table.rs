//! What this place has heard about new versions, and what was chosen about them (record 0012). It has at most one row.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("updates", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.integer("id").primary();
        // Whether it asks at all, and whether patches install themselves.
        table.boolean("asks");
        table.boolean("patches");
        table.timestamp("next_at");
        table.timestamp("heard_at").nullable();
        // The highest number of a list from each of our keys. An older list is refused.
        table.string("numbers").length(250);
        // The list as it came, with its signatures, which are checked each time it's read.
        table.long_text("list").nullable();
        // The newest version in it, so that a page needn't read all of it.
        table.string("newest").length(32).nullable();
        // Those in it that nobody should use any more, with a space between them.
        table.text("withdrawn").nullable();
        // Since when there is a patch for the version that is in the second one.
        table.timestamp("patch_since").nullable();
        table.string("patch_for").length(32).nullable();
        // A version that componentor.com knows, and that a list heard later doesn't have.
        table.string("behind").length(32).nullable();
        // What a person has asked for. Each server does it once.
        table.uuid("asked").nullable();
        table.string("wanted").length(32).nullable();
        table.boolean("copy_exists");
    });
}
