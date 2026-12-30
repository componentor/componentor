//! The plugins that a site has, and which of them it runs (record 0002 and record 0018, Decisions 32 to 37). It's all in the
//! database, also the plugins themselves, so that every copy of a site has the same.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    // What an administrator has installed.
    step.add_table("installed_packages", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        // `plugin`. Packages of elements come later.
        table.string("kind").length(16);
        table.string("slug").length(64);
        // `on`, `off` or `removed`.
        table.string("status").length(16);
        // The version that is used, and the one before it to go back to.
        table.uuid("version_id");
        table.uuid("before_id").nullable();
        // Who the name belongs to: `us`, the fingerprint of a key, or `nobody`.
        table.string("signer").length(64);
        // Since when it's paused because it failed too often, and how often.
        table.timestamp("paused_at").nullable();
        table.string("paused_why").length(32).nullable();
        // Everything of it is deleted 30 days after this.
        table.timestamp("removed_at").nullable();
        table.timestamp("installed_at");
        // Only for ours: the one that the program had inside it when this version was chosen. Another program brings another.
        table.string("inside").length(32).nullable();
        // How many bytes its own tables may take. Empty for as much as every plugin gets.
        table.big_integer("space_limit").nullable();
        // Its tools that an AI may use, each with whether it changed something when an administrator turned it on.
        table.text("ai_tools").nullable();

        table.unique(["kind", "slug"]);
    });
    // Each version that has come here, also one that nobody has approved yet.
    step.add_table("package_versions", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.string("kind").length(16);
        table.string("slug").length(64);
        table.string("version").length(32);
        // The SHA-256 of the list of its files, which is what is signed.
        table.string("digest").length(64);
        table.long_text("manifest");
        table.string("signer").length(64);
        // The public key itself, if it isn't ours.
        table.text("signer_key").nullable();
        // What an administrator has allowed it. Nothing until somebody approves it.
        table.text("granted").nullable();
        table.timestamp("added_at");

        table.index(["kind", "slug"]);
    });
    // Its archive, in pieces that every database takes.
    step.add_table("package_parts", |table| {
        table.uuid("version_id");
        table.integer("number");
        table.binary("content");

        table.primary(["version_id", "number"]);
    });
    // The keys of others that an administrator has approved.
    step.add_table("package_keys", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.string("fingerprint").length(64).primary();
        table.string("name").length(100);
        table.timestamp("approved_at");
    });
    // The sets of plugins, by number. One is the current one, and at most one is being prepared.
    step.add_table("package_sets", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.big_integer("number").unique();
        // `preparing`, `current`, `earlier` or `failed`.
        table.string("state").length(16);
        table.long_text("content");
        // What this set changed, for the Event log.
        table.string("slug").length(64);
        table.string("version").length(32);
        table.text("granted").nullable();
        table.string("key_name").length(100).nullable();
        // The plugins that were turned off with their key.
        table.text("turned_off").nullable();
        // Why it failed, and what exactly.
        table.string("why").length(32).nullable();
        table.text("detail").nullable();
        table.timestamp("made_at");

        table.index("state");
    });
    // Which copies of the site prepare the next set, and how that went.
    step.add_table("package_copies", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.big_integer("number");
        table.boolean("is_ready");
        table.text("trouble").nullable();
    });
    // How far each plugin that listens has heard the change stream, and which copy of the site is telling it now.
    step.add_table("package_places", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.string("slug").length(64).primary();
        table.big_integer("place");
        table.uuid("held_by").nullable();
        table.timestamp("held_until").nullable();
    });
    // What a plugin failed at, to try again.
    step.add_table("package_late", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.string("slug").length(64);
        table.string("hook").length(64);
        table.big_integer("number");
        table.uuid("entry_id");
        table.timestamp("happened_at");
        table.integer("tries");
        table.timestamp("first_at");
        table.timestamp("next_at");
        table.text("why");

        table.unique(["slug", "hook", "number"]);
    });
    // What an owner has chosen for a plugin.
    step.add_table("package_settings", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.string("slug").length(64);
        table.string("key").length(64);
        // Encrypted if it's a secret.
        table.long_text("value");
        // Only for a secret: the places that it was typed for.
        table.text("given_for").nullable();

        table.primary(["slug", "key"]);
    });
    // The tables that plugins have of their own. The site makes those when a plugin needs them.
    step.add_table("package_tables", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.string("slug").length(64);
        table.string("name").length(64);
        // What it's called in the database.
        table.string("real_name").length(64).unique();
        table.long_text("description");

        table.primary(["slug", "name"]);
    });
    // What plugins gave their elements, so that they aren't asked for every visitor.
    step.add_table("package_given", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        // The SHA-256 of what the function got.
        table.string("id").length(64).primary();
        table.string("slug").length(64);
        // What the answer was made from, and until when it's good.
        table.text("sources");
        table.long_text("content");
        table.timestamp("made_at");

        table.index(["slug", "made_at"]);
    });
    // How often something has changed that such answers were made from: a table of a plugin, or its settings.
    step.add_table("package_stamps", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.string("slug").length(64);
        table.string("what").length(64);
        table.big_integer("number");

        table.primary(["slug", "what"]);
    });
    // Emails that wait for a plugin to send them.
    step.add_table("outgoing_emails", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        // Such as `invitation`.
        table.string("kind").length(32);
        // The email itself, encrypted: there can be a link in it that lets somebody in. Gone when it's given up.
        table.long_text("content").nullable();
        // `waiting`, `refused` or `late`.
        table.string("state").length(16);
        table.integer("tries");
        table.timestamp("first_at");
        table.timestamp("next_at");
        // One copy of the site is sending it now.
        table.timestamp("held_until").nullable();
        // Why it didn't go yet.
        table.text("why").nullable();
        table.boolean("needs_a_person");

        table.index(["state", "next_at"]);
    });
}
