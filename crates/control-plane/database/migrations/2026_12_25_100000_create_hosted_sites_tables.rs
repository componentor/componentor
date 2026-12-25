//! Sites that we run for people, and signing in to them (record 0011).
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    // One row for each site, from when it's made until the last backup of it is erased.
    step.add_table("hosted_sites", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        // One site for each name. The name itself is here too, because the reservation can go first.
        table.uuid("site_name_id").unique();
        table.string("name").length(40);
        // Empty when the account was deleted. Then the site goes too.
        table.uuid("account_id").nullable();
        // The one who made it, and signs in to it as its administrator. Empty when that person's account was deleted.
        table.uuid("made_by").nullable();
        // What the site is set up with the first time.
        table.string("title").length(200);
        table.string("language").length(16);
        // How it should be: `runs`, `stopped` or `gone`. The round goes up with every change of that.
        table.string("wish").length(16);
        table.big_integer("round");
        // How it was when we last heard, for the wish of that round. Empty until we have.
        table.string("state").length(16).nullable();
        table.big_integer("state_round");
        table.integer("port").nullable();
        table.timestamp("made_at");
        table.timestamp("changed_at");
        // Since when it should be gone.
        table.timestamp("deleted_at").nullable();

        table.index("account_id");
        table.index("made_by");
    });
    // A code that a browser brings to a site. It works once, and for a minute.
    step.add_table("site_sign_ins", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.string("code_hash").length(64).unique();
        table.uuid("site_id");
        table.uuid("person_id");
        // The hash of a secret that only the site knows that asked.
        table.string("challenge").length(64);
        // When the person proved who they are, in seconds, if that was a short time before.
        table.big_integer("proved_at").nullable();
        table.timestamp("expires_at");

        table.index("site_id");
        table.index("person_id");
        table.index("expires_at");
    });
    // Whether there has been a site with the name. Then nobody else can have it for a year after it's released.
    step.add_column("site_names", "had_site", |table| {
        table.boolean("had_site").default(false);
    });
}
