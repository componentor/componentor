//! The position of the last entry in the change log, in a single row.
//!
//! An auto-increment `seq` would be handed out before the transaction commits, so a later position
//! could become visible before an earlier one, and a reader that had moved past it would miss a
//! change. Writers instead advance this row, which locks it until they commit. Positions therefore
//! become visible strictly in order, without gaps.
use componentor_migrations::Step;
use laravel::db::{self, Connection};

pub fn change(step: &mut Step) {
    step.add_table("change_log_head", |table| {
        table.integer("id").primary();
        table.big_integer("seq");
    })
    .filled_by(first_position);
}

async fn first_position(db: &Connection) -> laravel::Result<()> {
    db::query!(db, "INSERT INTO change_log_head (id, seq) VALUES (1, 0)")
        .insert()
        .await?;
    Ok(())
}
