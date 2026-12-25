//! The files in the storage that no picture has: those of an upload under way, and those that wait to be deleted
//! (record 0009, decisions 19 and 26). Every key is here or in the row of a picture, so nothing is ever lost.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("unused_files", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.string("file_key").length(43).primary();
        // From when they can be deleted.
        table.timestamp("unused_at").index();
        // Whether someone has begun to delete them. No picture can get them after that.
        table.boolean("deleting");
    });
}
