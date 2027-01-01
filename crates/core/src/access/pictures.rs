//! Who may do what with pictures (record 0009, decision 9).
//!
//! - Those who write can see the pictures and use them.
//! - Those who may upload can also change, replace and delete their own.
//! - Editors and administrators do that with everyone's.
//! - An AI tool may do what its person may, and what its connection was given: uploading has a permission of its own.
//!   What visitors see at once takes the permission to publish as well, which [`Access::check_seen_picture`] asks for.
//!   Giving a picture another file, fetching originals and deleting for good are for people.

use super::{Access, Action, FOR_PEOPLE, Refusal, Through, not_given};
use crate::{Error, Id, Result};

/// The right to put files on the site.
pub const UPLOAD: &str = "upload_files";
/// Any of these is enough to use pictures.
pub(super) const WRITES: [&str; 3] = ["edit_posts", "edit_pages", UPLOAD];
/// The right to change what others made.
const EDIT_OTHERS: &str = "edit_others_posts";
/// The right to delete what others made.
const DELETE_OTHERS: &str = "delete_others_posts";

/// The picture someone wants to do something with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PictureSubject {
    /// The picture. None for the whole library, or a new one.
    pub id: Option<Id>,
    /// Who uploaded it.
    pub uploader: Option<Id>,
}

impl Access {
    /// Whether the caller may do `action`, one of [`Action::PICTURES`], with `picture`. The one place that decides it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when they may not.
    pub fn check_picture(&self, action: Action, picture: PictureSubject) -> Result<()> {
        match self.why_not_picture(action, picture) {
            None => Ok(()),
            Some(reason) => Err(self.refuse_picture(action, picture, reason)),
        }
    }

    /// Whether the caller may do `action`, which moves a picture that visitors see to the trash or back. For an AI tool
    /// that takes the permission to publish too, as with entries (record 0009, decision 22).
    ///
    /// # Errors
    ///
    /// Returns [`Error::Refused`] when they may not.
    pub fn check_seen_picture(&self, action: Action, picture: PictureSubject) -> Result<()> {
        self.check_picture(action, picture)?;
        self.check_live_picture(action, picture)
    }

    /// The part of [`check_seen_picture`](Self::check_seen_picture) that is about visitors.
    pub(crate) fn check_live_picture(&self, action: Action, picture: PictureSubject) -> Result<()> {
        let Through::Ai(connection) = &self.caller.through else {
            return Ok(());
        };
        match self.why_not_live(connection, "what visitors see uses it") {
            None => Ok(()),
            Some(reason) => {
                // What it may do with most pictures, it may not do with this one.
                let mut allowed = self.allowed_with(picture);
                allowed.retain(|other| *other != action);
                Err(self.refusal(action, picture, reason, allowed))
            }
        }
    }

    /// Whether the caller may take back an upload of its own, which moves the picture to the trash. An AI tool that may
    /// upload may do that without the permission to throw away, because that one is about what others made (record
    /// 0009, decision 22). Whether it's its own, and nobody else's by now, is up to the operation.
    pub(crate) fn check_undo_upload(&self, picture: PictureSubject) -> Result<()> {
        let action = Action::TrashPicture;
        let reason = self
            .why_not_person(action, picture)
            .or_else(|| self.why_not_connection(Action::UploadPicture));
        match reason {
            None => Ok(()),
            Some(reason) => Err(self.refuse_picture(action, picture, reason)),
        }
    }

    /// A refusal for a reason of an operation's own.
    pub(crate) fn refuse_picture(&self, action: Action, picture: PictureSubject, reason: String) -> Error {
        self.refusal(action, picture, reason, self.allowed_with(picture))
    }

    fn refusal(&self, action: Action, picture: PictureSubject, reason: String, allowed: Vec<Action>) -> Error {
        Error::Refused(Box::new(Refusal {
            action,
            entry: picture.id,
            actor: self.actor(),
            reason,
            allowed,
        }))
    }

    /// Everything the caller may do with `picture`.
    #[must_use]
    pub fn allowed_with(&self, picture: PictureSubject) -> Vec<Action> {
        let may = |action: &Action| self.why_not_picture(*action, picture).is_none();
        Action::PICTURES.into_iter().filter(may).collect()
    }

    fn why_not_picture(&self, action: Action, picture: PictureSubject) -> Option<String> {
        // The person first: an AI tool never has more rights than the one it acts for.
        self.why_not_person(action, picture)
            .or_else(|| self.why_not_connection(action))
    }

    /// Why the person may not, whichever way they ask.
    fn why_not_person(&self, action: Action, picture: PictureSubject) -> Option<String> {
        if !self.active {
            return Some("this user isn't active on this site".into());
        }
        let needs = |capability: &str| {
            let missing = !self.capabilities.contains(capability);
            missing.then(|| format!("it needs the capability `{capability}`, which none of your roles has"))
        };
        let missing = match action {
            Action::UsePicture if WRITES.iter().any(|one| self.capabilities.contains(*one)) => None,
            Action::UsePicture => needs(WRITES[0]),
            _ => needs(UPLOAD),
        };
        if missing.is_some() {
            return missing;
        }
        if picture.id.is_some() && picture.uploader != Some(self.user()) {
            let of_others = match action {
                Action::ChangePicture | Action::ReplacePicture => needs(EDIT_OTHERS),
                Action::TrashPicture | Action::RestorePicture | Action::DeletePicture => needs(DELETE_OTHERS),
                _ => None,
            };
            if let Some(missing) = of_others {
                return Some(format!("someone else uploaded it, and {missing}"));
            }
        }
        None
    }

    /// Why an AI tool may not, whoever it acts for.
    fn why_not_connection(&self, action: Action) -> Option<String> {
        let Through::Ai(connection) = &self.caller.through else {
            return None;
        };
        if action.is_for_people() {
            return Some(FOR_PEOPLE.into());
        }
        let missing = connection.may.missing(action)?;
        Some(not_given(&connection.tool, missing))
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{ME, SOMEONE, access, ai};
    use super::super::{Action, Permissions, Through, roles};
    use super::PictureSubject;
    use crate::{Error, Id, Result};

    fn of(uploader: Option<Id>) -> PictureSubject {
        PictureSubject {
            id: Some(SOMEONE),
            uploader,
        }
    }

    /// Decision 9, word for word.
    #[test]
    fn each_role_does_what_the_record_says() {
        let (all, none): (&[Action], &[Action]) = (&Action::PICTURES, &[]);
        let author_with_others = &[Action::UsePicture, Action::UploadPicture][..];
        let uses = &[Action::UsePicture][..];
        for (role, own, others) in [
            ("administrator", all, all),
            ("editor", all, all),
            ("author", all, author_with_others),
            ("contributor", uses, uses),
            ("subscriber", none, none),
        ] {
            let access = access(role, Through::Dashboard, true);
            assert_eq!(access.allowed_with(of(Some(ME))), own, "{role}");
            assert_eq!(access.allowed_with(of(Some(SOMEONE))), others, "{role}");
            assert_eq!(access.allowed_with(of(None)), others, "{role}, whose uploader is gone");
            for action in Action::PICTURES {
                let checked = access.check_picture(action, of(Some(SOMEONE))).is_ok();
                assert_eq!(checked, others.contains(&action), "{role} {action}");
            }
        }
    }

    /// Decision 22, for every role and every set of permissions.
    #[test]
    fn an_ai_tool_does_with_pictures_what_its_person_and_its_connection_may() {
        for (role, _) in roles::BUILT_IN {
            for uploader in [ME, SOMEONE] {
                let person = access(role, Through::Dashboard, true).allowed_with(of(Some(uploader)));
                for bits in 0_u8..128 {
                    let may = Permissions {
                        read: bits & 1 != 0,
                        write: bits & 2 != 0,
                        trash: bits & 4 != 0,
                        types: bits & 8 != 0,
                        upload: bits & 16 != 0,
                        templates: false,
                        css: false,
                        plugins: false,
                        publish: bits & 32 != 0,
                    };
                    let site = bits & 64 != 0;
                    let access = access(role, ai(may), site);
                    for action in Action::PICTURES {
                        let given = may.read
                            && match action {
                                Action::UsePicture => true,
                                Action::UploadPicture => may.upload,
                                Action::ChangePicture => may.write,
                                Action::TrashPicture | Action::RestorePicture => may.trash,
                                _ => false,
                            };
                        let expected = given && person.contains(&action);
                        let row = format!("{role} {action} {may:?}");
                        let picture = of(Some(uploader));
                        assert_eq!(access.check_picture(action, picture).is_ok(), expected, "{row}");
                        let seen = access.check_seen_picture(action, picture).is_ok();
                        assert_eq!(seen, expected && may.publish && site, "{row} {site}");
                    }
                    // Its own upload it takes back with the permission to upload.
                    let may_undo = may.read && may.upload && person.contains(&Action::TrashPicture);
                    let undone = access.check_undo_upload(of(Some(uploader))).is_ok();
                    assert_eq!(undone, may_undo, "{role} {may:?}");
                }
            }
        }
    }

    #[test]
    fn a_refused_tool_is_told_who_can() {
        let all = Permissions {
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
        let say = |result: Result<()>| match result {
            Err(Error::Refused(refusal)) => {
                assert_eq!(refusal.entry, Some(SOMEONE));
                refusal.to_string()
            }
            other => panic!("{other:?}"),
        };
        let mine = of(Some(ME));
        let tool = access("administrator", ai(all), false);
        assert_eq!(
            say(tool.check_picture(Action::DeletePicture, mine)),
            "you can't delete this picture: AI tools can't do it, whoever connected them. A person can, in the \
             dashboard. Allowed here: use_picture, upload_picture, change_picture, trash_picture, restore_picture"
        );
        let says = say(tool.check_seen_picture(Action::TrashPicture, mine));
        assert!(
            says.contains("what visitors see uses it, and this site doesn't let"),
            "{says}"
        );
        // It isn't said to be allowed in the same breath.
        assert!(!says.contains("trash_picture"), "{says}");
        assert!(says.contains("restore_picture"), "{says}");
        let quiet = access("administrator", ai(Permissions { publish: false, ..all }), true);
        let says = say(quiet.check_seen_picture(Action::TrashPicture, mine));
        assert!(
            says.contains("Claude wasn't given permission to publish") && !says.contains("trash_picture"),
            "{says}"
        );
        let usual = access("administrator", ai(Permissions::default()), true);
        let says = say(usual.check_picture(Action::UploadPicture, mine));
        assert!(
            says.contains("Claude wasn't given permission to upload pictures"),
            "{says}"
        );
        let says = say(usual.check_picture(Action::TrashPicture, mine));
        assert!(
            says.contains("permission to move things to the trash and back"),
            "{says}"
        );
        for person in [Through::Dashboard, Through::Program("importer".into())] {
            let access = access("author", person, false);
            assert!(access.check_seen_picture(Action::TrashPicture, mine).is_ok());
        }
    }

    /// The rules for entries know nothing of pictures, so asking them by mistake never says yes.
    #[test]
    fn a_picture_is_never_checked_as_an_entry() {
        let access = access("administrator", Through::Dashboard, true);
        for action in Action::PICTURES {
            assert!(access.check(action, &super::super::Subject::of_type("post")).is_err());
        }
    }
}
