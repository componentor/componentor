//! Connected AI tools (record 0006, Decisions 11 to 14 and 21): the programs that asked to be connected, what
//! people gave them, and the tokens they use.
use componentor_migrations::Step;

pub fn change(step: &mut Step) {
    step.add_table("connected_clients", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        // The SHA-256 hash of `client_id` as 64 hex digits, because MySQL can't make an address of 500
        // characters unique.
        table.string("client_hash").length(64).unique();
        table.text("client_id");
        // `document` for one that describes itself at its address, and `registered` for one that called
        // `/oauth/register`.
        table.string("kind").length(20);
        // What it calls itself. Nobody has checked it.
        table.string("name").length(64);
        // A JSON list.
        table.text("redirect_uris");
        // Until when a document needn't be fetched again.
        table.timestamp("fresh_until").nullable();
        table.timestamp("created_at");
        // When someone last connected with it, or used a connection.
        table.timestamp("last_used_at").nullable();

        table.index(["kind", "last_used_at"]);
    });
    step.add_table("connections", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.uuid("person_id");
        table.uuid("client_id");
        // What the history calls it.
        table.string("tool").length(64);
        table.boolean("may_read");
        table.boolean("may_write");
        table.boolean("may_trash");
        table.boolean("may_create_types");
        table.boolean("may_publish");
        // Where the code was sent, and the SHA-256 hash that proves who gets the tokens for it (PKCE).
        table.text("redirect_uri");
        table.string("code_challenge").length(43);
        table.timestamp("agreed_at");
        table.timestamp("renew_by");
        // When the tool got its first tokens. Until then nobody is connected.
        table.timestamp("connected_at").nullable();
        table.timestamp("last_used_at");

        table.index(["person_id", "agreed_at"]);
        table.index("client_id");
        table.index("renew_by");
        table.index("last_used_at");
    });
    step.add_table("connection_tokens", |table| {
        table.charset("utf8mb4");
        table.collation("utf8mb4_bin");
        table.uuid("id").primary();
        table.uuid("connection_id");
        // `code`, `access` or `refresh`.
        table.string("kind").length(10);
        // The SHA-256 hash of the token as 64 hex digits, never the token itself.
        table.string("token_hash").length(64).unique();
        table.timestamp("created_at");
        table.timestamp("expires_at");
        // A code or refresh token works once. If it comes again, someone has a copy.
        table.timestamp("used_at").nullable();

        table.index("connection_id");
        table.index("expires_at");
    });
    // A link to a preview shows one entry, as much as this connection may see of it.
    step.add_column("links", "connection_id", |table| {
        table.uuid("connection_id").nullable();
    });
    step.add_column("links", "entry_id", |table| {
        table.uuid("entry_id").nullable();
    });
}
