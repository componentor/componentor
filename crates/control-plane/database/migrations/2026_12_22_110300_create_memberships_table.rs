//! Who belongs to which account, and as what (record 0003, Decisions 12 and 13).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("memberships", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("account_id");
        table.uuid("person_id");
        // `owner`, or later `admin`, `member` or `billing`.
        table.string("role").length(20);
        table.timestamp("created_at");

        table.primary(["account_id", "person_id"]);
        table.index("person_id");
    });
}
