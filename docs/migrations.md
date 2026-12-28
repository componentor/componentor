# Migrations

A migration changes the database for a new release. Every migration also has a way back, and going back never deletes silently: what the older version has no place for is kept for 30 days, and what an upgrade removes for 90 days ([record 0001](decisions/0001-foundation.md), Decision 82). The code is in `crates/migrations`.

## Write one

1. **Add a file** to `database/migrations` in the app, named after the time and what it does:

   ```rust
   //! Posts get a subtitle.
   use componentor_migrations::Step;

   pub fn change(step: &mut Step) {
       step.add_column("posts", "subtitle", |table| {
           table.string("subtitle").length(200).nullable();
       });
   }
   ```

2. **List it** in `database/migrations/mod.rs`, last under the release that will bring it:

   ```rust
   "0.2.0" => ["2027_01_10_090000_add_subtitle_to_posts.rs"],
   ```

3. **Run the tests** on all four databases. They go forward, back and forward again, and compare every row. They also fail if a file isn't in the list.

A migration that changes existing rows also needs a test with rows from before it. `Sequence::with_a_release_from` makes a release that starts at your migration, so the test can go there and back.

If the server's tables changed, also regenerate the client schema. The command is at the top of `crates/server/tests/all/client_schema.rs`.

## The changes

| Change | Going back |
| --- | --- |
| `add_table` | Sets the table aside |
| `remove_table` | Puts it in place again |
| `add_column` | Sets the values aside, then removes the column |
| `remove_column` | Adds the column again, with its values |
| `add_index`, `add_unique` | Removes the index |
| `remove_index`, `remove_unique` | Adds it again |
| `allow_deep_json` | Nothing: the older version can use the column too |
| `write(forward, back)` | Runs your second function |

- **Set aside** means kept in a table whose name starts with `aside_`. A run in the other direction puts it back, until it's deleted. See [What is set aside](#what-is-set-aside).
- **First rows and values:** end `add_table` or `add_column` with `.filled_by(function)`. What was set aside wins over what the function writes.
- **Say what you remove:** `remove_table` and `remove_column` take a definition, so that going back also works once the data is deleted. For a table, that is the whole table as it is just before you remove it, with every index and every column that was added later. The tests fail if it differs.
- **JSON that can be deep:** MariaDB refuses 32 levels in a JSON column. Every column that holds what people write needs `allow_deep_json` after its table is made. MySQL takes 100 levels and no more, with those that the history has around it.
- **Existing rows:** use `write`. It needs a function for each direction, or it doesn't compile. If the old value can't be worked out from the new one, add a new column instead of overwriting the old.
- **Functions only read and write rows.** They must not change tables.

## Rules

- **Never change a migration that a release has run.** Add a new one. That includes the order of its changes. A test compares each one with `crates/server/tests/all/released`, where the migrations of every release that is out are written down. When you raise the version, write down those of the version before.
- **Add to a release only until it's out.** `migrate` also runs a migration that was added to a release the database already has. But `migrate:back` goes back to a release, so it can't undo only that migration, and an older program of the same release isn't refused.
- **Add first, remove later.** The previous minor release must be able to use the database, because it may still be running. Stop using a column in one release, and remove it in the next.
- **If the previous minor release can't use the database,** say which release is the oldest that can: `"2.0.0" usable from "1.9.0" => [...]`. Older programs then refuse to start.
- **A new column must be nullable or have a default.** The older version doesn't know the column when it adds rows. The same goes for a column you remove, for the way back. If it's neither, going back fails on PostgreSQL and SQLite when the table has rows, and MySQL and MariaDB fill in an empty value of their own. The tests on PostgreSQL and SQLite find it.
- **A table whose columns are added or removed needs a primary key.** Values find their rows by it.
- **`remove_unique` can fail on the way back,** if two rows share a value by then. Nothing is lost: the message says what to fix, and the same command goes on.
- **Don't reuse the name of a table you removed.** The table is only set aside, and on PostgreSQL and SQLite its indexes keep their names.
- **Not supported yet:** setting a generated column aside.

## While the site runs

The new version changes the database while the version before goes on answering people ([record 0012](decisions/0012-updates.md), Decision 30). So the version before must be able to use the database at every moment, and to write to it.

- **You mostly do nothing.** New tables, new columns that are nullable or have a default, and indexes are fine. So is removing what the version before doesn't use any more.
- **`write`, and `filled_by` on a column, stop the site first,** because the version before could add rows in the old way after your function has gone through them. Visitors then wait for some seconds, also with a program that could do it otherwise.
- **Promise that it doesn't matter** with `write_beside` and `filled_beside` instead. Use them only if both are true: the version before can use the rows as you leave them, and the new version can use rows that the version before writes after that. Mostly the second one means that the new version takes an empty value for "not filled yet".
- **`usable from` counts too.** A version that can't use the database can't run beside the change either.
- **Keep it short.** SQLite lets one write at a time, so everybody who saves waits until all of it is done. They wait up to two minutes. The other databases hold up writing to a table while it gets an index.
- **On PostgreSQL a change gives up after 0.8 seconds** when somebody uses its table, lets them all go first and begins again, for ten minutes. On MySQL and MariaDB everybody waits behind the change, so don't make a backup at the same time.

## What is set aside

| Set aside by | Such as | Needed for | Deleted after |
| --- | --- | --- | --- |
| Going back | what `add_table` and `add_column` made | the next upgrade | 30 days |
| An upgrade | what `remove_table` and `remove_column` removed | going back | 90 days |

- **It's deleted because it can hold personal data.** `migrate:status` lists both kinds apart, with the day each thing goes. `migrate` and `migrate:back` list what they set aside themselves.
- **The time is written down** in the table `migration_asides`, before the data is set aside. Everything that one run sets aside gets the same time, from the database's clock. How long it's kept is written down with it.
- **The running app does it,** when it starts and then every hour, also when it's an older version that doesn't know the migration. No cron job is needed. If the app doesn't run, nothing is deleted.
- **Several copies can do it at once.** It uses the same lock as `migrate`, and a copy that finds it taken leaves it for the next hour.
- **It only deletes what this crate made and wrote down.** The table needs a row in `migration_asides` and a name that this crate makes.
- **It waits while a migration is halfway,** because that one may need the data to go on.
- **Data from before times were written down** counts from the first time the app sees it. Only the version that has the migration can recognize it.
- **As long as the data is there, it comes back,** also when its days are over but nothing has deleted it yet.

### When you upgrade and the data is gone

The migration runs as it did the first time. A table is empty or has its first rows, and a column has what `filled_by` writes, or its default. `migrate` says which ones start over, and so does `migrate --plan`.

### When you go back and the data is gone

Going back can make the table or the column anew, but not what was in it. A table comes back empty, also without the first rows it once got, and a column has its default in every row.

- **It's refused unless you ask for it.** `migrate:back` stops before it changes anything, and says what can't be restored. `migrate:back 1.4.0 --without-data` goes on.
- **`--force` isn't enough.** It only skips the question in production, so an unattended deployment stops with an error. One that should go on needs both flags.
- **The flag covers what the plan showed.** If more is deleted between the plan and the run, the run stops, and you can look at the new plan.
- **`migrate:back --plan` and `migrate:status` say it in advance.** What counts is whether the data is there, so data that somebody deleted by hand is noticed too.
- **Only a backup** from before the data was deleted still has it.

**A `write` whose way back reads what was removed** would take the defaults for the real values, and could write them over good ones. The plan says which migrations have a function that may miss data. The function itself can ask:

```rust
async fn back(db: &Connection) -> laravel::Result<()> {
    if componentor_migrations::was_deleted(db, "column posts.headline").await? {
        return Ok(());
    }
    // ...
}
```

`assert_goes_both_ways` also tests both ways without the data. It compares the tables, not what your functions write, so a function like this needs a test of its own.

## Run them

| Command | What it does |
| --- | --- |
| `migrate` | Runs everything that hasn't run |
| `migrate --to 1.4.0` | Stops after that release |
| `migrate:back 1.4.0` | Undoes everything newer than that release |
| `migrate:back 1.4.0 --without-data` | The same, also when [data that it needs was deleted](#when-you-go-back-and-the-data-is-gone) |
| `migrate:status` | Lists every migration and its state, and what is set aside |

- **`--plan`** shows what `migrate` or `migrate:back` would do, and changes nothing.
- **`--force`** skips the question in production, for scripts. It doesn't allow going back without data, and it doesn't say that there is a copy.
- **A copy of the database comes first,** when a site has content ([record 0010](decisions/0010-backup-and-upgrade.md)). For SQLite the program makes it. For the others it asks in production whether there is one, and **`--copy-exists`** or the setting `DATABASE_COPY_EXISTS=true` says so. An app chooses how with `Migrations::of(&SEQUENCE).keeping(&…)`, and hears when an upgrade is finished. The control plane has none.
- **Several copies can start at once.** One migrates, and the others wait.
- **To go back a version,** run `migrate:back` with the newer version, then start the older one. The older version doesn't know the newer migrations. If the newer version starts again and runs `migrate`, it goes forward again.
- **If a migration fails,** the message says what state the database is in. Fix the cause and run the same command again, or go the other way.
- **`migrate:fresh` is Laravel's own.** It deletes every table, so it's only for development.
