//! What happens to an organization when every owner is blocked: its members are asked in two groups, and if nobody wants
//! to own it, it's deleted (record 0003, step 9).
//!
//! Before, staff asked one member at a time, in `ownership_offers`. That table stays for one release, because the version
//! before this one needs it. The next release removes it, and `organizations::ownership::old_offers` with it.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("owner_searches", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("account_id").primary();
        // The member of staff.
        table.uuid("asked_by");
        // Only those who belonged to it before this can be its owner.
        table.timestamp("asked_at");
        // The first group. After that, everyone else.
        table.boolean("asks_admins");
        // When the time of that group is over.
        table.timestamp("until");
        // When the organization is deleted, if staff have started that.
        table.timestamp("ends_at").nullable();
    });
    step.add_table("owner_refusals", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("account_id");
        // Someone who was asked and said no.
        table.uuid("person_id");

        table.primary(["account_id", "person_id"]);
        table.index("person_id");
    });
}
