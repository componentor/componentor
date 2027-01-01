//! Every action, by every role, on every sort of entry, as a person and as an AI tool.

use std::collections::BTreeSet;

use super::{Access, Action, Caller, Connection, Permissions, Subject, Through, roles};
use crate::content::{PostStatus, template};
use crate::{Error, Id};

pub(super) const ME: Id = Id::from_bytes([1; 16]);
pub(super) const SOMEONE: Id = Id::from_bytes([2; 16]);
const ENTRY: Id = Id::from_bytes([3; 16]);

pub(super) fn access(role: &str, through: Through, ai_may_publish: bool) -> Access {
    let mut capabilities: BTreeSet<String> = roles::general(role).iter().map(|name| (*name).to_owned()).collect();
    for ty in ["post", "page"] {
        capabilities.extend(roles::for_type(role, ty));
    }
    Access {
        caller: Caller { user: ME, through },
        active: true,
        capabilities,
        ai_may_publish,
    }
}

pub(super) fn ai(may: Permissions) -> Through {
    Through::Ai(Connection {
        id: "connection-1".into(),
        tool: "Claude".into(),
        may,
    })
}

const EVERYTHING: Permissions = Permissions {
    read: true,
    write: true,
    trash: true,
    types: true,
    upload: true,
    templates: true,
    css: true,
    plugins: true,
    publish: true,
};

fn entry(post_type: &str, status: PostStatus, author: Id) -> Subject {
    Subject {
        id: Some(ENTRY),
        post_type: post_type.into(),
        status,
        author: Some(author),
    }
}

/// One letter for each action, in the order of [`Action::ALL`], or a dot when it isn't allowed: find, read,
/// history, preview, create, edit, discard, publish, unpublish, trash, restore, delete.
fn letters(access: &Access, subject: &Subject) -> String {
    let allowed = access.allowed(subject);
    let letters = "frhvcedputsx".chars().zip(Action::ALL);
    letters
        .map(|(letter, action)| if allowed.contains(&action) { letter } else { '.' })
        .collect()
}

/// What each role may do is written out here, and not worked out, so that a change to it is seen.
#[test]
fn every_role_may_do_what_the_table_says() {
    use PostStatus::{Draft, Private, Publish, Trash};
    let all = "frhvcedputsx";
    let read = "fr..........";
    let find = "f...........";
    // Role, type, status, mine, a person, an AI tool that was given everything, one with what is on at first.
    let table = [
        (
            "administrator",
            "post",
            Draft,
            false,
            all,
            "frhvce.puts.",
            "frhvce......",
        ),
        (
            "administrator",
            "page",
            Publish,
            false,
            all,
            "frhvce.puts.",
            "frhvce......",
        ),
        (
            "administrator",
            "post",
            Private,
            false,
            all,
            "frhvce.puts.",
            "frhvce......",
        ),
        (
            "administrator",
            "page",
            Trash,
            true,
            all,
            "frhvce.puts.",
            "frhvce......",
        ),
        ("editor", "post", Draft, false, all, "frhvce.puts.", "frhvce......"),
        ("editor", "page", Publish, false, all, "frhvce.puts.", "frhvce......"),
        ("editor", "post", Private, false, all, "frhvce.puts.", "frhvce......"),
        ("editor", "page", Trash, true, all, "frhvce.puts.", "frhvce......"),
        ("author", "post", Draft, true, all, "frhvce.puts.", "frhvce......"),
        ("author", "post", Publish, true, all, "frhvce.puts.", "frhvce......"),
        ("author", "post", Trash, true, all, "frhvce.puts.", "frhvce......"),
        ("author", "post", Draft, false, find, find, find),
        ("author", "post", Publish, false, read, read, read),
        ("author", "post", Private, false, find, find, find),
        ("author", "page", Draft, true, find, find, find),
        ("author", "page", Publish, false, read, read, read),
        (
            "contributor",
            "post",
            Draft,
            true,
            "frhvced..tsx",
            "frhvce...ts.",
            "frhvce......",
        ),
        ("contributor", "post", Publish, true, read, read, read),
        ("contributor", "post", Draft, false, find, find, find),
        ("contributor", "post", Publish, false, read, read, read),
        ("contributor", "page", Draft, true, find, find, find),
        ("subscriber", "post", Draft, true, find, find, find),
        ("subscriber", "post", Publish, false, read, read, read),
        ("subscriber", "page", Publish, false, read, read, read),
        (
            "nobody",
            "post",
            Publish,
            false,
            "............",
            "............",
            "............",
        ),
    ];
    for (role, ty, status, mine, person, full, fresh) in table {
        let subject = entry(ty, status, if mine { ME } else { SOMEONE });
        let row = format!("{role} {ty} {status} mine={mine}");
        for through in [Through::Dashboard, Through::Program("importer".into())] {
            assert_eq!(letters(&access(role, through, false), &subject), person, "{row} person");
        }
        assert_eq!(letters(&access(role, ai(EVERYTHING), true), &subject), full, "{row} AI");
        let fresh_ai = access(role, ai(Permissions::default()), true);
        assert_eq!(letters(&fresh_ai, &subject), fresh, "{row} new AI");
    }
}

#[test]
fn creating_needs_no_entry() {
    for (role, post, page) in [
        ("administrator", true, true),
        ("editor", true, true),
        ("author", true, false),
        ("contributor", true, false),
        ("subscriber", false, false),
    ] {
        for (ty, may) in [("post", post), ("page", page)] {
            for through in [Through::Dashboard, ai(Permissions::default())] {
                let result = access(role, through, false).check(Action::Create, &Subject::of_type(ty));
                assert_eq!(result.is_ok(), may, "{role} {ty}");
            }
        }
    }
}

/// Every action × role × status × author × set of AI permissions: an AI tool never gets more than the person
/// it acts for, than it was given, or than any AI tool may.
#[test]
fn an_ai_tool_never_has_more_than_its_person_or_its_permissions() {
    for (role, _) in roles::BUILT_IN {
        for ty in ["post", "page", "recipe", template::TYPE] {
            for status in PostStatus::ALL {
                for author in [ME, SOMEONE] {
                    let subject = entry(ty, status, author);
                    let person = access(role, Through::Dashboard, true).allowed(&subject);
                    for bits in 0..=u8::MAX {
                        let may = Permissions {
                            read: bits & 1 != 0,
                            write: bits & 2 != 0,
                            trash: bits & 4 != 0,
                            publish: bits & 8 != 0,
                            types: bits & 32 != 0,
                            upload: bits & 64 != 0,
                            templates: bits & 128 != 0,
                            // It gives nothing by itself.
                            css: bits & 1 == 0,
                            plugins: false,
                        };
                        let site = bits & 16 != 0;
                        // What it made itself it takes back with the permission to write.
                        let undone = access(role, ai(may), site).check_undo_making(&subject).is_ok();
                        let is_let = ty != template::TYPE || may.templates;
                        let may_undo = is_let && may.read && may.write && person.contains(&Action::Trash);
                        assert_eq!(undone, may_undo, "{role} {status} {may:?}");
                        for action in access(role, ai(may), site).allowed(&subject) {
                            assert!(person.contains(&action), "{role} {action}");
                            let given = match action {
                                Action::Find | Action::Read | Action::History | Action::Preview => may.read,
                                Action::Create => may.write,
                                Action::Edit => may.read && may.write,
                                Action::Trash if status.is_live() => may.read && may.trash && may.publish && site,
                                Action::Trash | Action::Restore => may.read && may.trash,
                                Action::Publish | Action::Unpublish => may.read && may.publish && site,
                                _ => false,
                            };
                            assert!(is_let && given, "{role} {ty} {action} {may:?}");
                        }
                    }
                }
            }
        }
    }
}

/// A new content type also changes what roles may do, so it takes someone who may change the site's settings.
#[test]
fn only_administrators_and_tools_they_let_make_content_types() {
    let no_types = Permissions {
        types: false,
        ..EVERYTHING
    };
    for (role, _) in roles::BUILT_IN {
        for (through, may) in [
            (Through::Dashboard, &Action::TYPES[..]),
            // A tool changes the draft, and people do the rest.
            (ai(EVERYTHING), &[Action::CreateType, Action::ChangeType]),
            (ai(no_types), &[]),
            (ai(Permissions::default()), &[]),
        ] {
            let access = access(role, through, true);
            for action in Action::TYPES {
                let result = access.check(action, &Subject::of_type("recipe"));
                let expected = may.contains(&action) && role == "administrator";
                assert_eq!(result.is_ok(), expected, "{role}, {}", action.as_str());
            }
        }
    }
    let refused = access("administrator", ai(no_types), true).check(Action::CreateType, &Subject::of_type("recipe"));
    let says = refused.unwrap_err().to_string();
    assert!(
        says.starts_with("you can't make a content type: Claude wasn't given permission to make content types"),
        "{says}"
    );
}

/// The trash would otherwise be a way around the site's setting for publishing.
#[test]
fn an_ai_tool_trashes_what_is_live_only_if_it_may_publish() {
    let only_trash = Permissions {
        publish: false,
        ..EVERYTHING
    };
    for (status, live) in [
        (PostStatus::Draft, false),
        (PostStatus::Publish, true),
        (PostStatus::Private, true),
        (PostStatus::Future, true),
    ] {
        let subject = entry("post", status, ME);
        for (may, site, with_live) in [
            (EVERYTHING, true, true),
            (EVERYTHING, false, false),
            (only_trash, true, false),
        ] {
            let result = access("editor", ai(may), site).check(Action::Trash, &subject);
            assert_eq!(result.is_ok(), with_live || !live, "{status} {may:?} {site}");
        }
        assert!(
            access("editor", Through::Dashboard, false)
                .check(Action::Trash, &subject)
                .is_ok()
        );
    }
}

#[test]
fn someone_who_is_not_active_may_do_nothing() {
    let mut access = access("administrator", Through::Dashboard, true);
    access.active = false;
    assert_eq!(
        letters(&access, &entry("post", PostStatus::Publish, ME)),
        "............"
    );
    assert!(!access.has("read"));
}

#[test]
fn a_refusal_says_why_and_what_is_allowed() {
    let subject = entry("post", PostStatus::Draft, ME);
    let say = |access: Access, action| match access.check(action, &subject) {
        Err(Error::Refused(refusal)) => refusal,
        other => panic!("{other:?}"),
    };

    let refusal = say(access("contributor", Through::Dashboard, false), Action::Publish);
    assert_eq!(
        refusal.to_string(),
        "you can't publish this: it needs the capability `publish_posts`, which none of your roles has. Allowed \
         here: find, read, history, preview, create, edit, discard, trash, restore, delete"
    );

    let refusal = say(access("editor", ai(EVERYTHING), true), Action::Delete);
    assert!(refusal.reason.contains("AI tools can't do it"), "{refusal}");
    assert_eq!((refusal.entry, refusal.actor.acts_for), (Some(ENTRY), Some(ME)));
    assert_eq!(refusal.to_json()["allowed"][0], "find");

    let refusal = say(access("editor", ai(EVERYTHING), false), Action::Publish);
    assert!(
        refusal.reason.contains("this site doesn't let AI tools publish"),
        "{refusal}"
    );

    let refusal = say(access("editor", ai(Permissions::default()), true), Action::Trash);
    assert!(
        refusal
            .reason
            .contains("Claude wasn't given permission to move things to the trash and back"),
        "{refusal}"
    );
    let nothing = Permissions {
        read: false,
        ..EVERYTHING
    };
    for (action, missing) in [(Action::Edit, "read content"), (Action::Find, "read content")] {
        let refusal = say(access("editor", ai(nothing), true), action);
        assert!(refusal.reason.contains(missing), "{refusal}");
    }
}

#[test]
fn history_tells_people_and_tools_apart() {
    let person = access("editor", Through::Dashboard, false).actor();
    let program = access("editor", Through::Program("importer".into()), false).actor();
    let tool = access("editor", ai(EVERYTHING), false).actor();
    assert_eq!(person.tool.as_deref(), Some("dashboard"));
    assert_eq!(program.tool.as_deref(), Some("importer"));
    assert_eq!(
        (tool.id.as_deref(), tool.tool.as_deref()),
        (Some("connection-1"), Some("Claude"))
    );
    assert_eq!((tool.acts_for, person.acts_for), (Some(ME), None));
}
