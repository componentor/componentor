use std::path::Path;

use crate::operation::{Operation, Step};
use crate::release::Release;

/// An app's migrations, in the order they run. Write one with [`sequence!`](crate::sequence!).
#[derive(Debug)]
pub struct Sequence {
    /// Tells apart the sequences in one database. It must never change.
    pub(crate) name: &'static str,
    /// The release of the program that this is compiled into, or the one that it will be: while the next release is written,
    /// its migrations are there before the program has its number.
    pub(crate) program: Release,
    releases: &'static [Releases],
}

/// The migrations that one release brings.
#[derive(Debug)]
pub struct Releases {
    release: Release,
    usable_from: Release,
    migrations: &'static [Migration],
}

/// One file with a `change` function.
#[derive(Debug)]
pub struct Migration {
    file: &'static str,
    change: fn(&mut Step),
}

/// A migration with what its place in the sequence says about it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Listed {
    pub name: &'static str,
    pub release: Release,
    pub usable_from: Release,
    change: fn(&mut Step),
}

impl Listed {
    pub fn operations(&self, sequence: &Sequence) -> Vec<Operation> {
        let mut step = Step::new(sequence.name, self.name);
        (self.change)(&mut step);
        step.operations
    }
}

impl Migration {
    #[doc(hidden)]
    #[must_use]
    pub const fn new(file: &'static str, change: fn(&mut Step)) -> Self {
        Self { file, change }
    }
}

impl Releases {
    #[doc(hidden)]
    #[must_use]
    pub const fn new(
        release: &'static str,
        usable_from: &'static [&'static str],
        migrations: &'static [Migration],
    ) -> Self {
        let release = Release::written(release);
        let usable_from = match usable_from {
            [] => release.usable_from(),
            [written, ..] => Release::written(written),
        };
        assert!(
            !release.is_before(usable_from),
            "a release can't need a newer one than itself"
        );
        Self {
            release,
            usable_from,
            migrations,
        }
    }
}

impl Sequence {
    /// Checks the order, so that a sequence in the wrong order doesn't compile.
    #[doc(hidden)]
    #[must_use]
    pub const fn new(name: &'static str, program: &'static str, releases: &'static [Releases]) -> Self {
        assert!(
            !name.is_empty() && name.len() <= 64,
            "a sequence's name has 1 to 64 bytes"
        );
        let (mut release, mut last) = (0, "");
        while release < releases.len() {
            assert!(
                release == 0 || releases[release - 1].release.is_before(releases[release].release),
                "releases are listed once each, oldest first"
            );
            let migrations = releases[release].migrations;
            let mut migration = 0;
            while migration < migrations.len() {
                let file = migrations[migration].file;
                assert!(file.len() <= 191, "a migration's name has at most 191 bytes");
                assert!(
                    comes_after(file, last),
                    "migrations are listed in the order of their names"
                );
                last = file;
                migration += 1;
            }
            release += 1;
        }
        let mut program = Release::written(program);
        if release > 0 && program.is_before(releases[release - 1].release) {
            program = releases[release - 1].release;
        }
        Self {
            name,
            program,
            releases,
        }
    }

    /// The release that knows everything in this sequence, which is the one of the program.
    #[must_use]
    pub const fn program(&self) -> Release {
        self.program
    }

    /// The same migrations in a program of another release, to test how versions meet.
    #[must_use]
    pub const fn in_program(&self, release: &str) -> Self {
        Self {
            name: self.name,
            program: Release::written(release),
            releases: self.releases,
        }
    }

    /// The same migrations, with `first` and everything after it in a later release of their own, in a
    /// program of that release. For tests of the way there and back from what came before `first`, also
    /// when both are in one release.
    ///
    /// # Panics
    ///
    /// Panics when there is no migration `first`.
    #[must_use]
    pub fn with_a_release_from(&self, first: &str) -> &'static Self {
        const LATER: &str = "4294.0.0";
        let copy = |migration: &Migration| Migration::new(migration.file, migration.change);
        let is_older = |migration: &&Migration| migration.file.trim_end_matches(".rs") < first;
        assert!(self.find(first).is_some(), "there is no migration `{first}`");
        let mut releases = Vec::new();
        let mut later = Vec::new();
        for group in self.releases {
            let older: Vec<_> = group.migrations.iter().filter(is_older).map(copy).collect();
            later.extend(
                group
                    .migrations
                    .iter()
                    .filter(|migration| !is_older(migration))
                    .map(copy),
            );
            if !older.is_empty() {
                releases.push(Releases {
                    release: group.release,
                    usable_from: group.usable_from,
                    migrations: older.leak(),
                });
            }
        }
        releases.push(Releases::new(LATER, &[], later.leak()));
        Box::leak(Box::new(Self::new(self.name, LATER, releases.leak())))
    }

    /// The last release that changed the database.
    #[must_use]
    pub fn last_change(&self) -> Release {
        let last = self.releases.iter().rfind(|group| !group.migrations.is_empty());
        last.map_or(Release::written("0.0.0"), |group| group.release)
    }

    /// The oldest release that can use the database as this sequence leaves it.
    #[must_use]
    pub fn usable_from(&self) -> Release {
        let changing = self.releases.iter().filter(|group| !group.migrations.is_empty());
        changing
            .map(|group| group.usable_from)
            .max()
            .unwrap_or(Release::written("0.0.0"))
    }

    /// The oldest release that can go on running while this sequence is run to its end. Usually that is
    /// [`usable_from`](Self::usable_from), and a release whose migrations need the one before to stop can only
    /// run beside its own.
    #[must_use]
    pub fn beside(&self) -> Release {
        let needs_a_stop = |migration: &Listed| migration.operations(self).iter().any(Operation::needs_a_stop);
        let stops = self
            .migrations()
            .filter(needs_a_stop)
            .map(|migration| migration.release);
        stops
            .chain([self.usable_from()])
            .max()
            .unwrap_or(Release::written("0.0.0"))
    }

    /// The releases that change the database although they are patches. There may be none: a patch installs itself, also
    /// where nobody has made a copy (record 0012, Decision 9).
    pub fn patches_that_change_the_database(&self) -> impl Iterator<Item = Release> {
        self.releases
            .iter()
            .filter(|group| !group.migrations.is_empty() && !group.release.may_change_the_database())
            .map(|group| group.release)
    }

    pub(crate) fn migrations(&self) -> impl DoubleEndedIterator<Item = Listed> {
        self.releases.iter().flat_map(|group| {
            group.migrations.iter().map(|migration| Listed {
                name: migration.file.strip_suffix(".rs").unwrap_or(migration.file),
                release: group.release,
                usable_from: group.usable_from,
                change: migration.change,
            })
        })
    }

    pub(crate) fn find(&self, name: &str) -> Option<Listed> {
        self.migrations().find(|migration| migration.name == name)
    }

    /// The migration files in `folder` that the sequence doesn't list, for a test: they'd never run.
    ///
    /// # Errors
    ///
    /// Fails when the folder can't be read.
    pub fn unlisted(&self, folder: impl AsRef<Path>) -> std::io::Result<Vec<String>> {
        let mut unlisted = Vec::new();
        for entry in std::fs::read_dir(folder)? {
            let file = entry?.file_name().to_string_lossy().into_owned();
            let name = file.strip_suffix(".rs").filter(|name| *name != "mod");
            if name.is_some_and(|name| self.find(name).is_none()) {
                unlisted.push(file);
            }
        }
        unlisted.sort();
        Ok(unlisted)
    }
}

const fn comes_after(text: &str, other: &str) -> bool {
    let (text, other) = (text.as_bytes(), other.as_bytes());
    let mut index = 0;
    while index < text.len() && index < other.len() {
        if text[index] != other[index] {
            return text[index] > other[index];
        }
        index += 1;
    }
    text.len() > other.len()
}

/// Lists an app's migrations, in order, under the release that brings them.
///
/// Write it in `database/migrations/mod.rs`. Each file is next to it, and has a function `change`:
///
/// ```ignore
/// componentor_migrations::sequence! {
///     /// The site's tables.
///     pub static SITE = "site" {
///         "0.1.0" => ["2026_12_21_100000_create_options_table.rs"],
///         "0.2.0" => ["2027_01_10_090000_add_subtitle_to_posts.rs"],
///     }
/// }
/// ```
///
/// After a release's migrations, the minor release before it can still use the database. If that
/// isn't so, say which release is the oldest that can: `"2.0.0" usable from "1.9.0" => [...]`.
///
/// The wrong order doesn't compile, and neither does a file without `change`.
///
/// ```compile_fail
/// static ONCE: componentor_migrations::Sequence = componentor_migrations::Sequence::new("site", "0.2.0", &[
///     componentor_migrations::Releases::new("0.2.0", &[], &[]),
///     componentor_migrations::Releases::new("0.1.0", &[], &[]),
/// ]);
/// ```
#[macro_export]
macro_rules! sequence {
    ($(#[$attribute:meta])* $visibility:vis static $name:ident = $sequence:literal {
        $($release:literal $(usable from $usable_from:literal)? => [$($file:literal),* $(,)?]),* $(,)?
    }) => {
        $(#[$attribute])*
        $visibility static $name: $crate::Sequence =
            $crate::Sequence::new($sequence, ::core::env!("CARGO_PKG_VERSION"), &[$(
                $crate::Releases::new($release, &[$($usable_from)?], &[$(
                    $crate::Migration::new($file, {
                        #[path = $file]
                        mod migration;
                        migration::change
                    })
                ),*])
            ),*]);
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nothing(_: &mut Step) {}

    static TWO: Sequence = Sequence::new(
        "test",
        "0.2.0",
        &[
            Releases::new(
                "0.1.0",
                &[],
                &[Migration::new("1_a.rs", nothing), Migration::new("1_b.rs", nothing)],
            ),
            Releases::new("0.2.0", &["0.2.0"], &[Migration::new("2_a.rs", nothing)]),
        ],
    );

    #[test]
    fn a_migration_knows_its_name_and_release() {
        let listed: Vec<_> = TWO
            .migrations()
            .map(|migration| {
                (
                    migration.name,
                    migration.release.to_string(),
                    migration.usable_from.to_string(),
                )
            })
            .collect();
        let expected = [
            ("1_a", "0.1.0", "0.0.0"),
            ("1_b", "0.1.0", "0.0.0"),
            ("2_a", "0.2.0", "0.2.0"),
        ];
        assert_eq!(
            listed,
            expected.map(|(name, release, usable)| (name, release.into(), usable.into()))
        );
    }

    #[test]
    fn a_change_that_the_version_before_could_undo_needs_it_to_stop() {
        async fn write(_: &laravel::db::Connection) -> laravel::Result<()> {
            Ok(())
        }
        fn column(step: &mut Step) {
            step.add_column("posts", "subtitle", |table| {
                table.string("subtitle").nullable();
            });
            step.add_index("posts", "subtitle");
        }
        fn filled(step: &mut Step) {
            step.add_column("posts", "subtitle", |_| ()).filled_by(write);
        }
        fn filled_beside(step: &mut Step) {
            step.add_column("posts", "subtitle", |_| ()).filled_beside(write);
        }
        fn table(step: &mut Step) {
            step.add_table("menus", |_| ()).filled_by(write);
        }
        fn written(step: &mut Step) {
            step.write(write, write);
        }
        fn written_beside(step: &mut Step) {
            step.write_beside(write, write);
        }
        for (change, beside) in [
            (column as fn(&mut Step), "0.1.0"),
            (filled, "0.2.0"),
            (filled_beside, "0.1.0"),
            (table, "0.1.0"),
            (written, "0.2.0"),
            (written_beside, "0.1.0"),
        ] {
            let migrations = Box::leak(Box::new([Migration::new("2_a.rs", change)]));
            let releases = Box::leak(Box::new([Releases::new("0.2.0", &[], migrations)]));
            let sequence = Sequence::new("test", "0.2.0", releases);
            assert_eq!(sequence.usable_from().to_string(), "0.1.0");
            assert_eq!(sequence.beside().to_string(), beside);
        }
    }

    #[test]
    fn a_part_of_a_release_can_be_tested_as_a_release_of_its_own() {
        let releases = |sequence: &Sequence| -> Vec<_> {
            let listed = sequence.migrations();
            listed
                .map(|migration| (migration.name, migration.release.to_string()))
                .collect()
        };
        let later = |name| (name, "4294.0.0".to_owned());
        let split = TWO.with_a_release_from("1_b");
        assert_eq!(releases(split), [("1_a", "0.1.0".into()), later("1_b"), later("2_a")]);
        assert_eq!(split.program.to_string(), "4294.0.0");
        assert_eq!(
            releases(TWO.with_a_release_from("1_a")),
            [later("1_a"), later("1_b"), later("2_a")]
        );
    }

    #[test]
    fn names_are_compared_byte_by_byte() {
        for (text, other, after) in [
            ("b", "a", true),
            ("a", "b", false),
            ("a", "a", false),
            ("ab", "a", true),
            ("a", "ab", false),
        ] {
            assert_eq!(comes_after(text, other), after, "{text} {other}");
        }
    }

    #[test]
    #[should_panic(expected = "in the order of their names")]
    fn migrations_in_the_wrong_order_are_refused() {
        static WRONG: [Releases; 1] = [Releases::new(
            "0.1.0",
            &[],
            &[Migration::new("2.rs", nothing), Migration::new("1.rs", nothing)],
        )];
        let _ = Sequence::new("test", "0.1.0", &WRONG);
    }

    #[test]
    #[should_panic(expected = "oldest first")]
    fn a_release_listed_twice_is_refused() {
        static WRONG: [Releases; 2] = [Releases::new("0.1.0", &[], &[]), Releases::new("0.1.0", &[], &[])];
        let _ = Sequence::new("test", "0.1.0", &WRONG);
    }

    #[test]
    #[should_panic(expected = "a newer one than itself")]
    fn a_release_that_needs_a_newer_one_is_refused() {
        let _ = Releases::new("0.1.0", &["0.2.0"], &[]);
    }

    #[test]
    fn a_file_that_is_not_listed_is_found() {
        let folder = std::env::temp_dir().join(format!("componentor-unlisted-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("laravel")).unwrap();
        for file in ["mod.rs", "1_a.rs", "3_forgotten.rs", "notes.txt"] {
            std::fs::write(folder.join(file), "").unwrap();
        }
        let unlisted = TWO.unlisted(&folder);
        std::fs::remove_dir_all(&folder).unwrap();
        assert_eq!(unlisted.unwrap(), ["3_forgotten.rs"]);
    }
}
