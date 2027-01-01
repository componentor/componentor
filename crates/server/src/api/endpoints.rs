//! The one list of what the API can do.

/// What a request does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// Read.
    Get,
    /// Do something.
    Post,
    /// Delete for good.
    Delete,
}

impl Method {
    /// The name in the documentation.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Get => "get",
            Self::Post => "post",
            Self::Delete => "delete",
        }
    }
}

/// Which of the core's operations an endpoint calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)] // They are the operations' own names.
pub enum Operation {
    List,
    Create,
    Get,
    Outline,
    Edit,
    Preview,
    Discard,
    Publish,
    Unpublish,
    Trash,
    Restore,
    Delete,
    History,
    Compare,
    Undo,
    UndoSession,
    Marks,
    KeepMarks,
    UndoMarks,
    /// Something with the library of pictures.
    Pictures(OnPictures),
    /// Something with the menus.
    Menus(OnMenus),
    /// Something with the icon sets.
    Icons(OnIcons),
    /// Something with the site's own fonts.
    Fonts(OnFonts),
    /// Something with the content types.
    Types(OnTypes),
    Pointable,
    Design,
    ChangeDesign,
    FrontPage,
    ChangeFrontPage,
    SearchEngines,
    ChangeSearchEngines,
    Elements,
}

/// What can be done with menus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)] // They are the operations' own names.
pub enum OnMenus {
    List,
    Places,
    Place,
    Create,
    Get,
    Change,
    Publish,
    Discard,
    Trash,
    Restore,
    Delete,
    History,
    Undo,
}

/// What can be done with icon sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)] // They are the operations' own names.
pub enum OnIcons {
    List,
    Add,
    Get,
    Rename,
    Uses,
    Delete,
}

/// What can be done with the site's own fonts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)] // They are the operations' own names.
pub enum OnFonts {
    List,
    Add,
    Uses,
    Delete,
}

/// What can be done with content types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)] // They are the operations' own names.
pub enum OnTypes {
    List,
    Create,
    Get,
    Change,
    Effects,
    Publish,
    Discard,
    Delete,
    History,
    Undo,
}

/// What can be done with the library of pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)] // They are the operations' own names.
pub enum OnPictures {
    List,
    Space,
    Uses,
    Upload,
    Get,
    Change,
    Replace,
    GiveFilm,
    TakeFilm,
    BringBack,
    Trash,
    Restore,
    Delete,
    EmptyTrash,
    Original,
    Copy,
}

/// A parameter in the address, after the `?`.
#[derive(Debug, Clone, Copy)]
pub struct Parameter {
    /// Its name.
    pub name: &'static str,
    /// Whether it must be there.
    pub required: bool,
    /// The values it can have, when there is a list of them.
    pub one_of: &'static [&'static str],
    /// What it's for.
    pub about: &'static str,
}

const fn optional(name: &'static str, about: &'static str) -> Parameter {
    Parameter {
        name,
        required: false,
        one_of: &[],
        about,
    }
}

const fn required(name: &'static str, about: &'static str) -> Parameter {
    Parameter {
        required: true,
        ..optional(name, about)
    }
}

/// One thing the API can do.
#[derive(Debug, Clone, Copy)]
pub struct Endpoint {
    /// How it's called.
    pub method: Method,
    /// Where, after `/api/v1`.
    pub path: &'static str,
    /// What it does.
    pub operation: Operation,
    /// Its name in clients that are made from the documentation.
    pub name: &'static str,
    /// What it does, in one sentence.
    pub about: &'static str,
    /// What can be after the `?`.
    pub query: &'static [Parameter],
    /// The schema of what is sent, if anything is.
    pub takes: Option<&'static str>,
    /// The schema of the answer. `None` when there is nothing to say.
    pub gives: Option<&'static str>,
    /// Whether it can find that someone changed the same since.
    pub can_clash: bool,
    /// Whether a file is sent, as it is, and not JSON.
    pub takes_file: bool,
    /// Whether the answer is a file.
    pub gives_file: bool,
}

const READ: Endpoint = Endpoint {
    method: Method::Get,
    path: "",
    operation: Operation::Get,
    name: "",
    about: "",
    query: &[],
    takes: None,
    gives: Some("Entry"),
    can_clash: false,
    takes_file: false,
    gives_file: false,
};

const WRITE: Endpoint = Endpoint {
    method: Method::Post,
    ..READ
};

/// Every endpoint for content, content types, pictures, menus, icons, the design and its fonts.
pub static ENDPOINTS: &[Endpoint] = &[
    Endpoint {
        path: "/content/{type}",
        operation: Operation::List,
        name: "listEntries",
        about: "List or search the entries of a type, such as `post` or `page`. Only what the caller may read.",
        query: &[
            Parameter {
                one_of: &["draft", "pending", "publish", "future", "private", "trash"],
                ..optional(
                    "status",
                    "Only entries with this status. Otherwise all that aren't in the trash.",
                )
            },
            optional("language", "Only entries in this language, such as `nb`."),
            optional("author", "Only entries by this author."),
            Parameter {
                one_of: &["true"],
                ..optional("changed", "Only entries with changes that aren't published.")
            },
            optional("search", "Only entries with this in their title or slug."),
            Parameter {
                one_of: &["changed", "created"],
                ..optional(
                    "sort",
                    "By when they last changed, or by when they were made. Newest first.",
                )
            },
            optional("limit", "How many, 1 to 100. Otherwise 20."),
            optional("after", "The `next` of the page before."),
            optional("before", "The `previous` of the page after. Not together with `after`."),
        ],
        gives: Some("EntryList"),
        ..READ
    },
    Endpoint {
        path: "/content/{type}",
        operation: Operation::Create,
        name: "createEntry",
        about: "Make an entry. It's a draft until someone publishes it.",
        takes: Some("NewEntry"),
        ..WRITE
    },
    Endpoint {
        path: "/entries/{id}",
        name: "getEntry",
        about: "One entry with its whole page: the working copy, or what is live if the caller may not see that.",
        ..READ
    },
    Endpoint {
        path: "/entries/{id}",
        method: Method::Delete,
        operation: Operation::Delete,
        name: "deleteEntry",
        about: "Delete an entry for good. It must be in the trash, and AI tools can't.",
        gives: None,
        ..WRITE
    },
    Endpoint {
        path: "/entries/{id}/outline",
        operation: Operation::Outline,
        name: "outlineEntry",
        about: "One entry with an outline of its page, which is much smaller: each element with the start of its text.",
        gives: Some("EntryOutline"),
        ..READ
    },
    Endpoint {
        path: "/entries/{id}/edits",
        operation: Operation::Edit,
        name: "editEntry",
        about: "Change the working copy. All the edits are done, or none. What others changed elsewhere stays.",
        takes: Some("Edits"),
        gives: Some("EditedEntry"),
        can_clash: true,
        ..WRITE
    },
    Endpoint {
        path: "/entries/{id}/preview",
        operation: Operation::Preview,
        name: "previewEntry",
        about: "The working copy as safe HTML and as text.",
        gives: Some("Preview"),
        ..READ
    },
    Endpoint {
        path: "/entries/{id}/publish",
        operation: Operation::Publish,
        name: "publishEntry",
        about: "Put the working copy live, as the caller saw it.",
        takes: Some("Seen"),
        can_clash: true,
        ..WRITE
    },
    Endpoint {
        path: "/entries/{id}/discard",
        operation: Operation::Discard,
        name: "discardDraft",
        about: "Throw the working copy away, for everyone. What is live stays. AI tools can't.",
        takes: Some("Seen"),
        can_clash: true,
        ..WRITE
    },
    Endpoint {
        path: "/entries/{id}/unpublish",
        operation: Operation::Unpublish,
        name: "unpublishEntry",
        about: "Take an entry off the site. It becomes a draft.",
        ..WRITE
    },
    Endpoint {
        path: "/entries/{id}/trash",
        operation: Operation::Trash,
        name: "trashEntry",
        about: "Move an entry to the trash.",
        ..WRITE
    },
    Endpoint {
        path: "/entries/{id}/restore",
        operation: Operation::Restore,
        name: "restoreEntry",
        about: "Take an entry out of the trash, as a draft. If its slug is taken by now it gets another.",
        ..WRITE
    },
    Endpoint {
        path: "/entries/{id}/history",
        operation: Operation::History,
        name: "entryHistory",
        about: "Every change of an entry that is kept, newest first, with who made it and through which tool.",
        gives: Some("History"),
        ..READ
    },
    Endpoint {
        path: "/entries/{id}/compare",
        operation: Operation::Compare,
        name: "compareVersions",
        about: "What differs between two versions of an entry, for each part and each word.",
        query: &[
            required("from", "The older version."),
            required("to", "The newer version."),
        ],
        gives: Some("Comparison"),
        ..READ
    },
    Endpoint {
        path: "/entries/{id}/undo",
        operation: Operation::Undo,
        name: "undoChange",
        about: "Take back one change. If someone changed the same since, nothing is done and both come back.",
        takes: Some("Change"),
        can_clash: true,
        ..WRITE
    },
    Endpoint {
        path: "/entries/{id}/marks",
        operation: Operation::Marks,
        name: "entryMarks",
        about: "What AI tools changed in the entry since a person last kept it, place by place.",
        gives: Some("Marks"),
        ..READ
    },
    Endpoint {
        path: "/entries/{id}/marks/keep",
        operation: Operation::KeepMarks,
        name: "keepMarks",
        about: "Keep what AI tools did in some places, or everywhere, as the caller saw it. The page stays as it is, \
                and the marks go. Only people can.",
        takes: Some("MarkedPlaces"),
        gives: Some("Marks"),
        ..WRITE
    },
    Endpoint {
        path: "/entries/{id}/marks/undo",
        operation: Operation::UndoMarks,
        name: "undoMarks",
        about: "Take back what AI tools did in some places, or everywhere, as the caller saw it. If someone changed \
                the same since, nothing is done and both come back.",
        takes: Some("MarkedPlaces"),
        gives: Some("UndoneMarks"),
        can_clash: true,
        ..WRITE
    },
    Endpoint {
        path: "/sessions/undo",
        operation: Operation::UndoSession,
        name: "undoSession",
        about: "Take back everything the same person or tool did around a change, with less than 30 minutes in \
                between, on all entries. All of it, or nothing.",
        takes: Some("Change"),
        gives: Some("UndoneSession"),
        can_clash: true,
        ..WRITE
    },
    Endpoint {
        path: "/content-types",
        operation: Operation::Types(OnTypes::List),
        name: "listContentTypes",
        about: "Every content type that people work with, those that are only drafts included.",
        gives: Some("ContentTypeList"),
        ..READ
    },
    Endpoint {
        path: "/content-types",
        operation: Operation::Types(OnTypes::Create),
        name: "createContentType",
        about: "Begin a content type, with fields if there are any. It's a draft: nobody can write entries of it until \
                someone publishes it. Its name is made from the label, and stays.",
        takes: Some("NewContentType"),
        gives: Some("ContentType"),
        ..WRITE
    },
    Endpoint {
        path: "/content-types/{type}",
        operation: Operation::Types(OnTypes::Get),
        name: "getContentType",
        about: "One content type with the fields of its draft and those that are live.",
        gives: Some("ContentType"),
        ..READ
    },
    Endpoint {
        path: "/content-types/{type}",
        method: Method::Delete,
        operation: Operation::Types(OnTypes::Delete),
        name: "deleteContentType",
        about: "Delete a content type for good. It must have no entries, not in the trash either. AI tools can't.",
        gives: None,
        ..WRITE
    },
    Endpoint {
        path: "/content-types/{type}/change",
        operation: Operation::Types(OnTypes::Change),
        name: "changeContentType",
        about: "Change the draft of a content type. The edits are done to the draft as it is now, all of them or none, and are \
                one step in its history.",
        takes: Some("ContentTypeEdits"),
        gives: Some("ContentType"),
        can_clash: true,
        ..WRITE
    },
    Endpoint {
        path: "/content-types/{type}/effects",
        operation: Operation::Types(OnTypes::Effects),
        name: "contentTypeEffects",
        about: "What publishing the draft would take away from entries that are written already. Look here first.",
        gives: Some("ContentTypeEffects"),
        ..READ
    },
    Endpoint {
        path: "/content-types/{type}/publish",
        operation: Operation::Types(OnTypes::Publish),
        name: "publishContentType",
        about: "Put the draft live, if nobody has changed it since that version. What is written in a field that was taken \
                away is kept, and comes back with the field. AI tools can't.",
        takes: Some("SeenContentType"),
        gives: Some("ContentType"),
        can_clash: true,
        ..WRITE
    },
    Endpoint {
        path: "/content-types/{type}/discard",
        operation: Operation::Types(OnTypes::Discard),
        name: "discardContentTypeDraft",
        about: "Throw the draft away, if nobody has changed it since that version. What is live stays. AI tools can't.",
        takes: Some("SeenContentType"),
        gives: Some("ContentType"),
        can_clash: true,
        ..WRITE
    },
    Endpoint {
        path: "/content-types/{type}/history",
        operation: Operation::Types(OnTypes::History),
        name: "contentTypeHistory",
        about: "What was done to a content type, the last first. The last 100 changes.",
        gives: Some("ContentTypeHistory"),
        ..READ
    },
    Endpoint {
        path: "/content-types/{type}/undo",
        operation: Operation::Types(OnTypes::Undo),
        name: "undoContentTypeChange",
        about: "Take back one change of the draft, or the last publishing. What others did to other fields since stays.",
        takes: Some("Change"),
        gives: Some("ContentType"),
        can_clash: true,
        ..WRITE
    },
    Endpoint {
        path: "/pointable",
        operation: Operation::Pointable,
        name: "findPointable",
        about: "What a field of the type `relation` can point at, by what it's called. Only what the caller may know of: \
                entries that they may read, terms, and the people who write here.",
        query: &[
            Parameter {
                one_of: &["posts", "terms", "users"],
                ..required("to", "The `to` of the field.")
            },
            optional(
                "only",
                "The `only` of the field: names of content types or taxonomies, with commas between them.",
            ),
            optional("search", "Only what has this in its name or title."),
            optional(
                "language",
                "Only what is in this language, such as `nb`. People have none.",
            ),
            optional(
                "limit",
                "How many, 1 to 100. Of entries, how many of each type. Otherwise 20.",
            ),
            optional(
                "ids",
                "Instead of searching: what the ones with these ids are called, with commas between them, 100 at most. Those \
                 that are gone aren't in the answer.",
            ),
        ],
        gives: Some("Pointable"),
        ..READ
    },
    Endpoint {
        path: "/media",
        operation: Operation::Pictures(OnPictures::List),
        name: "listPictures",
        about: "List or search the pictures in the library. The last one uploaded first.",
        query: &[
            optional("search", "Only pictures with this in their name or description."),
            Parameter {
                one_of: &["true"],
                ..optional(
                    "without_description",
                    "Only pictures that lack a description and aren't only decoration.",
                )
            },
            optional("uploaded_by", "Only pictures that this person uploaded."),
            Parameter {
                one_of: &["true"],
                ..optional(
                    "trash",
                    "Those in the trash, the last one put there first. Otherwise all others.",
                )
            },
            optional("limit", "How many, 1 to 100. Otherwise 20."),
            optional("after", "The `next` of the page before."),
            optional("before", "The `previous` of the page after. Not together with `after`."),
        ],
        gives: Some("PictureList"),
        ..READ
    },
    Endpoint {
        path: "/media",
        operation: Operation::Pictures(OnPictures::Upload),
        name: "uploadPicture",
        about: "Upload a picture. The file is sent as it is. JPEG, PNG, WebP, GIF and SVG work, and what a file is \
                is seen from its content. If the site has the same file already, that picture is the answer. With \
                `accept: text/event-stream` the answer says how it goes: `in_line` with how many are `ahead`, \
                `making`, and at last `done` with an `UploadedPicture` or `failed` with an `Error`.",
        query: &[optional("name", "What the file is called.")],
        gives: Some("UploadedPicture"),
        takes_file: true,
        ..WRITE
    },
    Endpoint {
        path: "/media/space",
        operation: Operation::Pictures(OnPictures::Space),
        name: "pictureSpace",
        about: "How many pictures there are, how much space they take, and how large a file can be.",
        gives: Some("PictureSpace"),
        ..READ
    },
    Endpoint {
        path: "/media/uses",
        operation: Operation::Pictures(OnPictures::Uses),
        name: "pictureUses",
        about: "What uses any of some pictures. To ask before all of them go to the trash.",
        query: &[required(
            "ids",
            "The ids of the pictures with commas between them, 100 at most.",
        )],
        gives: Some("PictureUses"),
        ..READ
    },
    Endpoint {
        path: "/media/trash/empty",
        operation: Operation::Pictures(OnPictures::EmptyTrash),
        name: "emptyPictureTrash",
        about: "Delete the pictures in the trash for good that the caller may delete, 100 at a time.",
        gives: Some("EmptiedTrash"),
        ..WRITE
    },
    Endpoint {
        path: "/media/{id}",
        operation: Operation::Pictures(OnPictures::Get),
        name: "getPicture",
        about: "One picture, with what uses it and the files that it had before.",
        gives: Some("PictureDetails"),
        ..READ
    },
    Endpoint {
        path: "/media/{id}",
        method: Method::Delete,
        operation: Operation::Pictures(OnPictures::Delete),
        name: "deletePicture",
        about: "Delete a picture for good. It must be in the trash.",
        gives: None,
        ..WRITE
    },
    Endpoint {
        path: "/media/{id}/change",
        operation: Operation::Pictures(OnPictures::Change),
        name: "changePicture",
        about: "Change the name of a picture and what describes it. What others changed elsewhere stays.",
        takes: Some("PictureEdit"),
        gives: Some("Picture"),
        can_clash: true,
        ..WRITE
    },
    Endpoint {
        path: "/media/{id}/replace",
        operation: Operation::Pictures(OnPictures::Replace),
        name: "replacePicture",
        about: "Give a picture another file, as in `uploadPicture`. Everything that uses it shows the new one. The \
                old one can be brought back for 30 days.",
        gives: Some("UploadedPicture"),
        takes_file: true,
        ..WRITE
    },
    Endpoint {
        path: "/media/{id}/film",
        operation: Operation::Pictures(OnPictures::GiveFilm),
        name: "giveVideo",
        about: "Give a picture a video, to be behind a section with `backVideo` and the id of the picture. The picture is what \
                is seen until it plays, so upload that first. The file is sent as it is: an MP4 with H.264, AV1 or VP9. What it \
                says besides its picture and sound is taken away. A picture has one video, and loses it with another file.",
        gives: Some("UploadedPicture"),
        takes_file: true,
        ..WRITE
    },
    Endpoint {
        path: "/media/{id}/film",
        method: Method::Delete,
        operation: Operation::Pictures(OnPictures::TakeFilm),
        name: "takeVideo",
        about: "Take the video of a picture away. The picture stays.",
        gives: Some("Picture"),
        ..WRITE
    },
    Endpoint {
        path: "/media/{id}/bring-back",
        operation: Operation::Pictures(OnPictures::BringBack),
        name: "bringBackPicture",
        about: "Give a picture a file again that it had before.",
        takes: Some("EarlierPicture"),
        gives: Some("Picture"),
        ..WRITE
    },
    Endpoint {
        path: "/media/{id}/trash",
        operation: Operation::Pictures(OnPictures::Trash),
        name: "trashPicture",
        about: "Move a picture to the trash. It's deleted after 30 days, and what uses it has an empty place.",
        gives: Some("Picture"),
        ..WRITE
    },
    Endpoint {
        path: "/media/{id}/restore",
        operation: Operation::Pictures(OnPictures::Restore),
        name: "restorePicture",
        about: "Take a picture out of the trash.",
        gives: Some("Picture"),
        ..WRITE
    },
    Endpoint {
        path: "/media/{id}/original",
        operation: Operation::Pictures(OnPictures::Original),
        name: "pictureOriginal",
        about: "The file as it was uploaded, for those who may change the picture. It can say where a photo was taken.",
        query: &[optional(
            "earlier",
            "The id of an earlier file. Otherwise the one it has now.",
        )],
        gives: None,
        gives_file: true,
        ..READ
    },
    Endpoint {
        path: "/media/{id}/copies/{name}",
        operation: Operation::Pictures(OnPictures::Copy),
        name: "pictureCopy",
        about: "A copy of a picture, also when visitors can't get it: from the trash, or of an earlier file.",
        query: &[optional(
            "earlier",
            "The id of an earlier file. Otherwise the one it has now.",
        )],
        gives: None,
        gives_file: true,
        ..READ
    },
    Endpoint {
        path: "/menus",
        operation: Operation::Menus(OnMenus::List),
        name: "listMenus",
        about: "Every menu, by name.",
        query: &[Parameter {
            one_of: &["true"],
            ..optional("trash", "Those in the trash. Otherwise all others.")
        }],
        gives: Some("MenuList"),
        ..READ
    },
    Endpoint {
        path: "/menus",
        operation: Operation::Menus(OnMenus::Create),
        name: "createMenu",
        about: "Make a menu. It's a draft until someone publishes it, and shows where someone places it.",
        takes: Some("NewMenu"),
        gives: Some("Menu"),
        ..WRITE
    },
    Endpoint {
        path: "/menus/places",
        operation: Operation::Menus(OnMenus::Places),
        name: "listMenuPlaces",
        about: "The places for menus on the site, and what each shows.",
        gives: Some("MenuPlaces"),
        ..READ
    },
    Endpoint {
        path: "/menus/places",
        operation: Operation::Menus(OnMenus::Place),
        name: "placeMenu",
        about: "Choose what a place shows. Visitors see it at once.",
        takes: Some("MenuPlacing"),
        gives: Some("MenuPlaces"),
        ..WRITE
    },
    Endpoint {
        path: "/menus/{id}",
        operation: Operation::Menus(OnMenus::Get),
        name: "getMenu",
        about: "One menu with all items of its draft, and where each leads.",
        gives: Some("Menu"),
        ..READ
    },
    Endpoint {
        path: "/menus/{id}",
        operation: Operation::Menus(OnMenus::Delete),
        name: "deleteMenu",
        about: "Delete a menu for good. It must be in the trash.",
        method: Method::Delete,
        gives: None,
        ..WRITE
    },
    Endpoint {
        path: "/menus/{id}/change",
        operation: Operation::Menus(OnMenus::Change),
        name: "changeMenu",
        about: "Change the draft of a menu. What others did to other items since that version stays.",
        takes: Some("MenuEdit"),
        gives: Some("Menu"),
        can_clash: true,
        ..WRITE
    },
    Endpoint {
        path: "/menus/{id}/publish",
        operation: Operation::Menus(OnMenus::Publish),
        name: "publishMenu",
        about: "Put the draft live, if nobody has changed it since that version.",
        takes: Some("SeenMenu"),
        gives: Some("Menu"),
        can_clash: true,
        ..WRITE
    },
    Endpoint {
        path: "/menus/{id}/discard",
        operation: Operation::Menus(OnMenus::Discard),
        name: "discardMenuDraft",
        about: "Throw the draft away, if nobody has changed it since that version. What is live stays.",
        takes: Some("SeenMenu"),
        gives: Some("Menu"),
        can_clash: true,
        ..WRITE
    },
    Endpoint {
        path: "/menus/{id}/trash",
        operation: Operation::Menus(OnMenus::Trash),
        name: "trashMenu",
        about: "Move a menu to the trash. A place that shows it shows its usual again.",
        gives: Some("Menu"),
        ..WRITE
    },
    Endpoint {
        path: "/menus/{id}/restore",
        operation: Operation::Menus(OnMenus::Restore),
        name: "restoreMenu",
        about: "Take a menu out of the trash. It shows again where it did.",
        gives: Some("Menu"),
        ..WRITE
    },
    Endpoint {
        path: "/menus/{id}/history",
        operation: Operation::Menus(OnMenus::History),
        name: "menuHistory",
        about: "What was done to a menu, the last first. The last 100 changes.",
        gives: Some("MenuHistory"),
        ..READ
    },
    Endpoint {
        path: "/menus/{id}/undo",
        operation: Operation::Menus(OnMenus::Undo),
        name: "undoMenuChange",
        about: "Take back one change of a menu. What others did to other items since stays.",
        takes: Some("Change"),
        gives: Some("Menu"),
        can_clash: true,
        ..WRITE
    },
    Endpoint {
        path: "/icon-sets",
        operation: Operation::Icons(OnIcons::List),
        name: "listIconSets",
        about: "The site's own icon sets, by name.",
        gives: Some("IconSetList"),
        ..READ
    },
    Endpoint {
        path: "/icon-sets",
        operation: Operation::Icons(OnIcons::Add),
        name: "addIcons",
        about: "Bring icons, in a new set or in one that is there. Those that can't be icons are left out, and it says why.",
        takes: Some("NewIcons"),
        gives: Some("AddedIcons"),
        ..WRITE
    },
    Endpoint {
        path: "/icon-sets/{id}",
        operation: Operation::Icons(OnIcons::Get),
        name: "getIconSet",
        about: "A set with its icons, by name. At most 200 at once.",
        query: &[optional(
            "find",
            "The beginnings of words in the names. Otherwise all icons.",
        )],
        gives: Some("IconSetWithIcons"),
        ..READ
    },
    Endpoint {
        path: "/icon-sets/{id}/rename",
        operation: Operation::Icons(OnIcons::Rename),
        name: "renameIconSet",
        about: "Give a set another name.",
        takes: Some("IconSetName"),
        gives: Some("IconSet"),
        ..WRITE
    },
    Endpoint {
        path: "/icon-sets/{id}/uses",
        operation: Operation::Icons(OnIcons::Uses),
        name: "iconUses",
        about: "The entries and menus that show an icon, or any of a set. An entry counts when visitors see it there, and when only its working copy has it.",
        gives: Some("IconUses"),
        ..READ
    },
    Endpoint {
        path: "/icon-sets/{id}",
        operation: Operation::Icons(OnIcons::Delete),
        name: "deleteIcons",
        about: "Delete a set with its icons, or one icon, for good. AI tools can't.",
        query: &[Parameter {
            one_of: &["true"],
            ..optional(
                "also_used",
                "Needed for one that is shown somewhere. Those places then show only the words beside it.",
            )
        }],
        method: Method::Delete,
        gives: None,
        ..WRITE
    },
    Endpoint {
        path: "/design",
        operation: Operation::Design,
        name: "getDesign",
        about: "The colors, fonts, sizes, room, corners and shadows that the whole site is made with, and its CSS.",
        gives: Some("Design"),
        ..READ
    },
    Endpoint {
        path: "/design",
        operation: Operation::ChangeDesign,
        name: "changeDesign",
        about: "Change the design of the site. Visitors see it at once, on every page. AI tools can only change `css`, and only with \
                the permissions to write CSS and to publish.",
        takes: Some("DesignEdit"),
        gives: Some("Design"),
        can_clash: true,
        ..WRITE
    },
    Endpoint {
        path: "/fonts",
        operation: Operation::Fonts(OnFonts::List),
        name: "listFonts",
        about: "The site's own fonts, by name, with their files. They are in the design too.",
        gives: Some("FontList"),
        ..READ
    },
    Endpoint {
        path: "/fonts",
        operation: Operation::Fonts(OnFonts::Add),
        name: "addFont",
        about: "Bring one file of a font: WOFF2, WOFF, TTF or OTF, of at most 10 MB. It goes into the font with its name, and takes the \
                place of a file there with the same weight and slant. Visitors get it from the site itself, so the owner of the \
                site must have the right to use it on a website.",
        query: &[
            optional("file", "What the file is called."),
            optional("name", "What to call the font. Otherwise the name in the file."),
            Parameter {
                one_of: &["sans", "serif", "mono"],
                ..optional(
                    "like",
                    "What it's like, for as long as it isn't there. Otherwise the file says it.",
                )
            },
        ],
        takes_file: true,
        gives: Some("AddedFont"),
        ..WRITE
    },
    Endpoint {
        path: "/fonts/{id}/uses",
        operation: Operation::Fonts(OnFonts::Uses),
        name: "fontUses",
        about: "Where a font is used: in the design, and in the entries with CSS that names it.",
        gives: Some("FontUses"),
        ..READ
    },
    Endpoint {
        path: "/fonts/{id}",
        operation: Operation::Fonts(OnFonts::Delete),
        name: "deleteFont",
        about: "Delete a font, or one file of it, for good. AI tools can't.",
        query: &[
            optional("file", "The id of one file of it. Otherwise all of the font."),
            Parameter {
                one_of: &["true"],
                ..optional(
                    "also_used",
                    "Needed for one that is used somewhere. Those places then get the usual font.",
                )
            },
        ],
        method: Method::Delete,
        gives: Some("Design"),
        ..WRITE
    },
    Endpoint {
        path: "/front-page",
        operation: Operation::FrontPage,
        name: "getFrontPage",
        about: "What the front page shows in each language: the newest posts, or a page. Look here before you take a page off \
                the site or move it to the trash: when it's the front page, visitors get the newest posts instead.",
        gives: Some("FrontPage"),
        ..READ
    },
    Endpoint {
        path: "/front-page",
        operation: Operation::ChangeFrontPage,
        name: "changeFrontPage",
        about: "Choose a page as the front page, or the newest posts. Visitors see it at once. A page that isn't published can be \
                chosen too: visitors then get the newest posts until it is, also when another page was the front page. It takes \
                the right to change the site's settings, and of an AI tool also the permission to publish.",
        takes: Some("FrontPageEdit"),
        gives: Some("FrontPage"),
        can_clash: true,
        ..WRITE
    },
    Endpoint {
        path: "/search-engines",
        operation: Operation::SearchEngines,
        name: "getSearchEngines",
        about: "What the site says to search engines: whether they may show it, and what it's about. What one entry says is \
                in its fields `search_title`, `search_description`, `search_picture` and `search_hidden`.",
        gives: Some("SearchEngines"),
        ..READ
    },
    Endpoint {
        path: "/search-engines",
        operation: Operation::ChangeSearchEngines,
        name: "changeSearchEngines",
        about: "Change what the site says to search engines. It counts at once, on every page. An AI tool also needs the \
                permission to publish.",
        takes: Some("SearchEnginesEdit"),
        gives: Some("SearchEngines"),
        can_clash: true,
        ..WRITE
    },
    Endpoint {
        path: "/elements",
        operation: Operation::Elements,
        name: "listElements",
        about: "Everything that a page can be made of, with names and explanations: elements, styles and icons.",
        query: &[optional(
            "language",
            "The language of the names, and of the texts that a new element begins with, such as `nb`. Otherwise `en`.",
        )],
        gives: Some("Elements"),
        ..READ
    },
];
