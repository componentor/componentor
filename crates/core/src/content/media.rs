//! Pictures and their files (record 0009, decision 24).

use std::collections::BTreeSet;

use serde_json::{Map, Value as Json, json};

use super::{Reader, all_with_ids, optional_id, relation, text, translation};
use crate::files::FileKey;
use crate::page::Pictures;
use crate::ports::{Clock, Rng, Storage};
use crate::record::{FIELDS, Kind, Record, Scalar};
use crate::{ChangeSetBuilder, Error, Id, Result, Timestamp};

/// The name that the original is stored under. The copies have names such as `960.webp`.
pub const ORIGINAL: &str = "original";
/// The most characters of a picture's name.
const LONGEST_NAME: usize = 255;

/// The kinds of files that a picture can come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PictureFormat {
    /// `image/jpeg`.
    Jpeg,
    /// `image/png`.
    Png,
    /// `image/webp`.
    Webp,
    /// `image/gif`.
    Gif,
    /// `image/svg+xml`.
    Svg,
}

impl PictureFormat {
    /// Every format.
    pub const ALL: [Self; 5] = [Self::Jpeg, Self::Png, Self::Webp, Self::Gif, Self::Svg];

    /// The name in the API, and the usual ending of such a file, except that a JPEG file ends in `jpg`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Jpeg => "jpeg",
            Self::Png => "png",
            Self::Webp => "webp",
            Self::Gif => "gif",
            Self::Svg => "svg",
        }
    }

    /// The type of its content.
    #[must_use]
    pub const fn mime(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Webp => "image/webp",
            Self::Gif => "image/gif",
            Self::Svg => "image/svg+xml",
        }
    }

    /// The endings that a file of this kind can have. The first is the one we give.
    const fn endings(self) -> &'static [&'static str] {
        match self {
            Self::Jpeg => &["jpg", "jpeg", "jpe", "jfif"],
            Self::Png => &["png", "apng"],
            Self::Webp => &["webp"],
            Self::Gif => &["gif"],
            Self::Svg => &["svg"],
        }
    }

    /// `name` with an ending that fits, so that a file never says that it's something else.
    #[must_use]
    pub fn file_name(self, name: &str) -> String {
        let fits = |ending: &str| self.endings().contains(&ending.to_lowercase().as_str());
        if name.rsplit_once('.').is_some_and(|(_, ending)| fits(ending)) {
            return name.to_owned();
        }
        format!("{name}.{}", self.endings()[0])
    }
}

/// What a copy is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CopyKind {
    /// It stands still, and so does the picture.
    Still,
    /// The first of a moving picture, for those who want less motion.
    FirstFrame,
    /// It moves.
    Moving,
    /// It fits every size.
    Drawing,
    /// It's a video, which somebody gave the picture to be behind something. The picture is what is seen until it plays.
    Film,
}

impl CopyKind {
    const ALL: [Self; 5] = [Self::Still, Self::FirstFrame, Self::Moving, Self::Drawing, Self::Film];

    /// The name in the database and the API.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Still => "still",
            Self::FirstFrame => "first_frame",
            Self::Moving => "moving",
            Self::Drawing => "drawing",
            Self::Film => "film",
        }
    }

    /// The type of its content.
    #[must_use]
    pub const fn mime(self) -> &'static str {
        match self {
            Self::Drawing => PictureFormat::Svg.mime(),
            Self::Film => "video/mp4",
            _ => PictureFormat::Webp.mime(),
        }
    }
}

/// Something that an original says and nobody sees. Visitors never get it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hidden {
    /// Where it was taken.
    Place,
    /// With which camera or phone.
    Camera,
}

impl Hidden {
    const ALL: [Self; 2] = [Self::Place, Self::Camera];

    /// The name in the database and the API.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Place => "place",
            Self::Camera => "camera",
        }
    }

    fn read(json: &Json) -> Option<Self> {
        let name = json.as_str()?;
        Self::ALL.into_iter().find(|known| known.as_str() == name)
    }
}

/// A copy that visitors can get.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureCopy {
    /// The name of its file, such as `960.webp`.
    pub name: String,
    /// What it's for.
    pub kind: CopyKind,
    /// In pixels.
    pub width: u32,
    /// In pixels.
    pub height: u32,
    /// The size of its file.
    pub bytes: u64,
}

/// An original with its copies, all under one key. None of them ever changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureFile {
    /// Where they are.
    pub key: FileKey,
    /// What the original is.
    pub format: PictureFormat,
    /// The size of the original.
    pub bytes: u64,
    /// In pixels, turned the right way.
    pub width: u32,
    /// In pixels, turned the right way.
    pub height: u32,
    /// The SHA-256 of the original, as 64 small hexadecimal digits.
    pub hash: String,
    /// From small to large.
    pub copies: Vec<PictureCopy>,
    /// The video that somebody gave the picture, to be behind something. The picture is what is seen until it plays.
    pub film: Option<PictureCopy>,
    /// What the original says besides its picture.
    pub hidden: Vec<Hidden>,
}

fn int(number: u64) -> Scalar {
    Scalar::Int(i64::try_from(number).unwrap_or(i64::MAX))
}

impl PictureFile {
    /// What the original and all copies take together.
    #[must_use]
    pub fn stored_bytes(&self) -> u64 {
        self.bytes + self.copies.iter().chain(&self.film).map(|copy| copy.bytes).sum::<u64>()
    }

    /// The address of a copy on the site. It has the random part, so nobody can guess it.
    #[must_use]
    pub fn address(&self, copy: &PictureCopy) -> String {
        format!("/media/{}/{}", self.key.as_str(), copy.name)
    }

    /// The copy with this name.
    #[must_use]
    pub fn copy(&self, name: &str) -> Option<&PictureCopy> {
        self.copies.iter().chain(&self.film).find(|copy| copy.name == name)
    }

    fn write_into(&self, record: Record) -> Record {
        record
            .with("file_key", Scalar::Text(self.key.as_str().into()))
            .with("mime_type", Scalar::Text(self.format.mime().into()))
            .with("bytes", int(self.bytes))
            .with("stored_bytes", int(self.stored_bytes()))
            .with("width", int(self.width.into()))
            .with("height", int(self.height.into()))
            .with("hash", Scalar::Text(self.hash.clone()))
            .with("copies", Scalar::Json(self.copies.iter().map(copy_to_json).collect()))
            .with(
                "hidden",
                Scalar::Json(self.hidden.iter().map(|hidden| hidden.as_str()).collect()),
            )
    }

    fn read(read: &Reader<'_>) -> Result<Self> {
        let number = |name: &str| u64::try_from(read.int(name)?).map_err(|_| read.wrong(name));
        let side = |name: &str| u32::try_from(read.int(name)?).map_err(|_| read.wrong(name));
        let mime = read.text("mime_type")?;
        let mut formats = PictureFormat::ALL.into_iter();
        let copies = read.json("copies")?;
        let copies = copies.as_array().ok_or_else(|| read.wrong("copies"))?;
        let hidden = read.json("hidden")?;
        let hidden = hidden.as_array().ok_or_else(|| read.wrong("hidden"))?;
        Ok(Self {
            key: FileKey::parse(&read.text("file_key")?).ok_or_else(|| read.wrong("file_key"))?,
            format: formats
                .find(|format| format.mime() == mime)
                .ok_or_else(|| read.wrong("mime_type"))?,
            bytes: number("bytes")?,
            width: side("width")?,
            height: side("height")?,
            hash: read.text("hash")?,
            copies: copies
                .iter()
                .map(|copy| read_copy(copy).ok_or_else(|| read.wrong("copies")))
                .collect::<Result<_>>()?,
            film: None,
            hidden: hidden
                .iter()
                .map(|hidden| Hidden::read(hidden).ok_or_else(|| read.wrong("hidden")))
                .collect::<Result<_>>()?,
        })
    }
}

/// Where a picture has its video, among the values that any version keeps: `{"key": …, "name": …, "bytes": …}`. The key is that
/// of the file that the video lies beside. When a version that knows nothing of it gives the picture another file, the video
/// isn't there any more.
const FILM: &str = "film";

fn copy_to_json(copy: &PictureCopy) -> Json {
    json!({
        "name": copy.name,
        "kind": copy.kind.as_str(),
        "width": copy.width,
        "height": copy.height,
        "bytes": copy.bytes,
    })
}

/// The video that is beside the file `key`, as `fields` has it.
#[must_use]
pub fn film_of(fields: &Json, key: &str) -> Option<PictureCopy> {
    let film = &fields[FILM];
    read_copy(film).filter(|copy| copy.kind == CopyKind::Film && film["key"] == key)
}

fn read_copy(copy: &Json) -> Option<PictureCopy> {
    let side = |name: &str| copy[name].as_u64().and_then(|side| u32::try_from(side).ok());
    let kind = copy["kind"].as_str()?;
    Some(PictureCopy {
        name: copy["name"].as_str()?.to_owned(),
        kind: CopyKind::ALL.into_iter().find(|known| known.as_str() == kind)?,
        width: side("width")?,
        height: side("height")?,
        bytes: copy["bytes"].as_u64()?,
    })
}

/// A picture in the library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// Its id, which stays the same when its file is replaced.
    pub id: Id,
    /// What people call it. At first, what the file was called.
    pub name: String,
    /// What it shows, for those who can't see it. Empty when nobody has said.
    pub description: String,
    /// Whether it's only decoration, so that it needs no description.
    pub decorative: bool,
    /// What is written under it, unless a page says something else.
    pub caption: String,
    /// Who uploaded it. `None` when an import did.
    pub uploader: Option<Id>,
    /// When it was moved to the trash. `None` when it isn't there.
    pub trashed_at: Option<Timestamp>,
    /// The file it has now.
    pub file: PictureFile,
}

impl Picture {
    /// The picture `id` from what everyone may know about it: its state, its size and where its copies are. `None` when it
    /// isn't there. It's for showing it, and never for saving it.
    pub(crate) fn from_public(id: Id, json: &Json) -> Option<Self> {
        let is_there = match json["state"].as_str()? {
            "there" => true,
            "trash" => false,
            _ => return None,
        };
        let side = |name: &str| u32::try_from(json[name].as_u64()?).ok();
        let mut key = None;
        let mut read = |copy: &Json| {
            let (folder, name) = copy["address"].as_str()?.strip_prefix("/media/")?.split_once('/')?;
            key = FileKey::parse(folder);
            let mut copy = copy.clone();
            copy["name"] = name.into();
            read_copy(&copy)
        };
        let mut copies = Vec::new();
        for copy in json["copies"].as_array().into_iter().flatten() {
            copies.push(read(copy)?);
        }
        let film = read(&json["film"]);
        Some(Self {
            id,
            name: json["name"].as_str().unwrap_or_default().to_owned(),
            description: String::new(),
            decorative: false,
            caption: String::new(),
            uploader: None,
            trashed_at: (!is_there).then(|| Timestamp::from_unix_millis(0)),
            file: PictureFile {
                // One in the trash has no address.
                key: key.unwrap_or_else(FileKey::of_nothing),
                format: PictureFormat::Webp,
                bytes: 0,
                width: side("width")?,
                height: side("height")?,
                hash: String::new(),
                copies,
                film: film.filter(|film| film.kind == CopyKind::Film),
                hidden: Vec::new(),
            },
        })
    }

    /// The picture as a new record.
    #[must_use]
    pub fn to_record(&self) -> Record {
        self.write_into(Record::new(Kind::Media, self.id).with(FIELDS, Scalar::Json(json!({}))))
    }

    /// `record`, the picture as it was read, with these values.
    #[must_use]
    pub fn write_into(&self, record: Record) -> Record {
        let mut fields = match record.get(FIELDS) {
            Some(Scalar::Json(Json::Object(fields))) => fields.clone(),
            _ => Map::new(),
        };
        fields.remove(FILM);
        if let Some(film) = &self.file.film {
            let mut film = copy_to_json(film);
            film["key"] = self.file.key.as_str().into();
            fields.insert(FILM.into(), film);
        }
        self.file
            .write_into(record)
            .with(FIELDS, Scalar::Json(fields.into()))
            .with("name", Scalar::Text(self.name.clone()))
            .with("description", Scalar::Text(self.description.clone()))
            .with("decorative", Scalar::Bool(self.decorative))
            .with("caption", Scalar::Text(self.caption.clone()))
            .with("uploader_id", optional_id(self.uploader))
            .with("trashed_at", self.trashed_at.map_or(Scalar::Null, Scalar::Timestamp))
    }

    /// Read a picture from its record.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the record isn't a valid picture.
    pub fn from_record(record: &Record) -> Result<Self> {
        let read = Reader::new(record, Kind::Media)?;
        let mut file = PictureFile::read(&read)?;
        file.film = read
            .json(FIELDS)
            .ok()
            .and_then(|fields| film_of(&fields, file.key.as_str()));
        Ok(Self {
            id: record.id,
            name: read.text("name")?,
            description: read.text("description")?,
            decorative: read.bool("decorative")?,
            caption: read.text("caption")?,
            uploader: read.optional_id("uploader_id"),
            trashed_at: read.optional_time("trashed_at"),
            file,
        })
    }
}

/// A file that a picture had before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EarlierFile {
    /// Its id.
    pub id: Id,
    /// The picture that had it.
    pub picture: Id,
    /// The file.
    pub file: PictureFile,
}

impl EarlierFile {
    /// The file as a new record.
    #[must_use]
    pub fn to_record(&self) -> Record {
        self.file
            .write_into(Record::new(Kind::MediaFile, self.id).with("media_id", Scalar::Id(self.picture)))
    }

    /// Read a file from its record.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Invalid`] when the record isn't valid.
    pub fn from_record(record: &Record) -> Result<Self> {
        let read = Reader::new(record, Kind::MediaFile)?;
        Ok(Self {
            id: record.id,
            picture: read.id("media_id")?,
            file: PictureFile::read(&read)?,
        })
    }
}

/// What became of the pictures with these ids.
///
/// # Errors
///
/// Returns an error when storage fails or a stored row isn't a valid picture.
pub async fn with_ids<S: Storage>(storage: &S, ids: impl IntoIterator<Item = Id>) -> Result<Pictures> {
    let ids: BTreeSet<Id> = ids.into_iter().collect();
    let records = all_with_ids(storage, Kind::Media, ids.iter().copied()).await?;
    let there: Result<Vec<_>> = records.iter().map(Picture::from_record).collect();
    Ok(Pictures::new(ids, there?))
}

/// Delete a picture with its texts in other languages. What points at it stays as it is, and finds nothing there.
///
/// # Errors
///
/// Returns an error when storage fails.
pub async fn delete<S: Storage, C: Clock, R: Rng>(
    storage: &S,
    builder: &mut ChangeSetBuilder<'_, C, R>,
    before: &Record,
) -> Result<()> {
    for (_, row) in text::of(storage, Kind::Media, before.id).await? {
        translation::forget(storage, builder, &row).await?;
        builder.delete(&row)?;
    }
    relation::forget(storage, builder, Kind::Media, before.id).await?;
    builder.delete(before)?;
    Ok(())
}

/// What a picture is called, from what its file was called. Only the last part of a path, without anything that
/// can't be seen. A file without a name gets one.
#[must_use]
pub fn name_from(file: &str, format: PictureFormat) -> String {
    let last = file.rsplit(['/', '\\']).next().unwrap_or_default();
    let name: String = tidy(last).chars().take(LONGEST_NAME).collect();
    let name = name.trim();
    if name.trim_matches('.').is_empty() {
        format.file_name("picture")
    } else {
        name.to_owned()
    }
}

/// `name`, as a person wrote it, when it can be a picture's.
pub(crate) fn check_name(name: &str) -> Result<String> {
    let name = tidy(name).trim().to_owned();
    if name.is_empty() || name.chars().count() > LONGEST_NAME {
        return Err(Error::Invalid(format!(
            "the name of a picture has 1 to {LONGEST_NAME} characters"
        )));
    }
    Ok(name)
}

/// Letters that change how the text around them is shown can make `gpj.exe` look like `exe.jpg`.
pub(super) fn tidy(text: &str) -> String {
    let turns =
        |letter: char| matches!(letter, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}');
    text.chars()
        .filter(|letter| !turns(*letter))
        .map(|letter| if letter.is_control() { ' ' } else { letter })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{CopyKind, EarlierFile, Hidden, Picture, PictureCopy, PictureFile, PictureFormat, name_from};
    use crate::files::FileKey;
    use crate::record::Scalar;
    use crate::{Id, Timestamp};

    const ID: Id = Id::from_bytes([1; 16]);

    fn file() -> PictureFile {
        PictureFile {
            key: FileKey::parse(&"k".repeat(43)).unwrap(),
            format: PictureFormat::Gif,
            bytes: 1000,
            width: 640,
            height: 480,
            hash: "ab".repeat(32),
            copies: vec![
                PictureCopy {
                    name: "still.webp".into(),
                    kind: CopyKind::FirstFrame,
                    width: 640,
                    height: 480,
                    bytes: 20,
                },
                PictureCopy {
                    name: "640.webp".into(),
                    kind: CopyKind::Moving,
                    width: 640,
                    height: 480,
                    bytes: 300,
                },
            ],
            film: None,
            hidden: vec![Hidden::Camera],
        }
    }

    #[test]
    fn a_picture_and_an_earlier_file_round_trip_through_their_records() {
        let mut picture = Picture {
            id: ID,
            name: "Bread.gif".into(),
            description: "A loaf that turns".into(),
            decorative: false,
            caption: "Our bread".into(),
            uploader: Some(ID),
            trashed_at: Some(Timestamp::from_unix_millis(5)),
            file: file(),
        };
        let record = picture.to_record();
        assert_eq!(Picture::from_record(&record).unwrap(), picture);
        assert_eq!(record.get("stored_bytes"), Some(&Scalar::Int(1320)));
        (picture.uploader, picture.trashed_at) = (None, None);
        assert_eq!(Picture::from_record(&picture.to_record()).unwrap(), picture);

        let earlier = EarlierFile {
            id: ID,
            picture: ID,
            file: file(),
        };
        assert_eq!(EarlierFile::from_record(&earlier.to_record()).unwrap(), earlier);
        // A video is beside the picture, where a version that doesn't know it keeps it and never looks.
        let film = PictureCopy {
            name: "film-ab.mp4".into(),
            kind: CopyKind::Film,
            width: 1280,
            height: 720,
            bytes: 5000,
        };
        picture.file.film = Some(film);
        let record = picture.to_record();
        assert_eq!(Picture::from_record(&record).unwrap(), picture);
        assert_eq!(record.get("stored_bytes"), Some(&Scalar::Int(6320)));
        assert!(!format!("{:?}", record.get("copies")).contains("film"));
        // Such a version gives it another file.
        let other = record.with("file_key", Scalar::Text("m".repeat(43)));
        assert_eq!(Picture::from_record(&other).unwrap().file.film, None);

        for (column, wrong) in [("file_key", "../../etc/passwd"), ("mime_type", "text/html")] {
            let wrong = earlier.to_record().with(column, Scalar::Text(wrong.into()));
            assert!(EarlierFile::from_record(&wrong).is_err(), "{column}");
        }
    }

    #[test]
    fn a_name_comes_from_the_file_and_shows_what_it_is() {
        use PictureFormat::{Jpeg, Png};
        for (file, name) in [
            ("Brød på bordet.JPG", "Brød på bordet.JPG"),
            ("C:\\fakepath\\bread.jpg", "bread.jpg"),
            ("../../etc/passwd", "passwd"),
            ("  a\nb\0c.jpg ", "a b c.jpg"),
            ("photo\u{202E}gpj.exe", "photogpj.exe"),
            ("", "picture.jpg"),
            ("..", "picture.jpg"),
            ("folder/", "picture.jpg"),
        ] {
            assert_eq!(name_from(file, Jpeg), name, "{file:?}");
        }
        assert_eq!(name_from(&"å".repeat(400), Jpeg).chars().count(), 255);
        for (format, name, saved_as) in [
            (Jpeg, "Bread.JPEG", "Bread.JPEG"),
            (Jpeg, "Bread", "Bread.jpg"),
            (Png, "Bread.exe", "Bread.exe.png"),
            (Png, "v1.2", "v1.2.png"),
        ] {
            assert_eq!(format.file_name(name), saved_as);
        }
    }
}
