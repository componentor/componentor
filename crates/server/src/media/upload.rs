//! One uploaded file, from the first byte to a picture in the library.
//!
//! 1. [`Upload::begin`] asks whether the person may, finds a place, and sets a key aside.
//! 2. [`Upload::receive`] writes the original as it arrives, and counts and hashes it meanwhile.
//! 3. [`Received::finish`] waits for its turn, makes the copies, writes them, and saves the picture.
//!
//! It can stop anywhere: the person closes the page, the connection breaks, or the server stops. Then nothing is in
//! the library, and what was written is deleted. A task of its own does that, unless the picture was saved. If the
//! server itself is gone, the clean-up does it a day later.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use componentor_accounts::session::hex;
use componentor_core::access::{Caller, Through};
use componentor_core::content::PictureFile;
use componentor_core::content::media::{self, ORIGINAL, PictureFormat};
use componentor_core::files::FileKey;
use componentor_core::operations::Library;
use componentor_core::operations::library::{Incoming, Saved};
use componentor_core::ports::{Clock as _, Files as _, Storage as _};
use componentor_core::{Error, Id, Timestamp};
use componentor_pictures::{CopyKind, Format, Hidden, LeftOut, Made, Refused};
use futures_util::{Stream, StreamExt as _};
use laravel::axum::body::Bytes;
use laravel::config::config;
use laravel::str::Uuid;
use sha2::{Digest as _, Sha256};
use tokio::sync::{oneshot, watch};

use super::disk::{Full, Promise};
use super::line::{Place, Whose};
use super::pace::{TooSlow, fast_enough};
use super::{Rejected, Uploads, Wrong, worker};
use crate::api::ServerHost;
use crate::config::pictures::Pictures;
use crate::connections;
use crate::files::FilesOn;
use crate::limits::{self, Counted};

/// How long a file may take to arrive, if it's never too slow for `pace`. The largest one needs less at that speed.
const LONGEST: Duration = Duration::from_hours(4);
/// The same for a file that an AI tool sends or has fetched.
const LONGEST_FOR_TOOLS: Duration = Duration::from_mins(10);
/// For how long a key is set aside. With all the waiting in line, an upload is always much faster.
const SET_ASIDE: i64 = 24 * 60 * 60 * 1000;
/// Enough of a file to know what it is by its first bytes.
const START: usize = 64;

/// Where an upload is, after the file has arrived.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Step {
    /// It's looked at.
    #[default]
    Received,
    /// It waits for its turn, behind this many others.
    InLine(usize),
    /// Its copies are made and written.
    Making,
}

/// What became of an upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    pub saved: Saved,
    /// What a drawing lost that can change how it looks.
    pub left_out: Vec<LeftOut>,
}

/// An upload that may begin.
#[derive(Debug)]
pub struct Upload {
    storage: Counted,
    host: Arc<ServerHost>,
    files: FilesOn,
    settings: Pictures,
    room: Option<u64>,
    caller: Caller,
    incoming: Incoming,
    key: FileKey,
    place: Place,
    /// Room on the disk, for what comes next.
    promise: Arc<Mutex<Promise>>,
    /// Says that a picture has the files. When it's dropped without a word, they are deleted.
    keep: oneshot::Sender<()>,
}

/// An upload whose file is here.
#[derive(Debug)]
pub struct Received {
    upload: Upload,
    bytes: u64,
    /// The SHA-256 of the file.
    hash: String,
    start: Vec<u8>,
}

/// What is known of a file while it arrives.
#[derive(Default)]
struct Arriving {
    hash: Sha256,
    bytes: u64,
    start: Vec<u8>,
    promise: Option<Arc<Mutex<Promise>>>,
    /// Why it ended before the file did, if that is up to whoever sends it.
    wrong: Option<Wrong>,
}

impl Arriving {
    fn take(&mut self, sent: Result<Bytes, laravel::Error>, most: u64) -> laravel::Result<Bytes> {
        let piece = match sent {
            Ok(piece) => piece,
            Err(error) => {
                self.wrong = Some(Wrong::Broken);
                return Err(error);
            }
        };
        self.bytes += piece.len() as u64;
        if self.bytes > most {
            let bytes = self.bytes;
            self.wrong = Some(Rejected::from(Refused::TooLarge { bytes, most }).into());
            return Err(laravel::Error::msg("the file is too large"));
        }
        if let Some(promise) = &self.promise {
            let has_room = promise
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .arrived(piece.len() as u64);
            if has_room == Err(Full) {
                self.wrong = Some(Wrong::DiskFull);
                return Err(laravel::Error::msg("the disk is full"));
            }
        }
        self.hash.update(&piece);
        let missing = START.saturating_sub(self.start.len()).min(piece.len());
        self.start.extend(&piece[..missing]);
        Ok(piece)
    }
}

impl Upload {
    /// Ask whether `caller` may upload this now, and get everything ready for a file of so many `bytes`, if that is known.
    ///
    /// # Errors
    ///
    /// When they may not, when they have too many files on their way already, or when the library or the disk is full.
    pub async fn begin(
        uploads: &Arc<Uploads>,
        host: Arc<ServerHost>,
        caller: Caller,
        incoming: Incoming,
        bytes: Option<u64>,
    ) -> Result<Self, Wrong> {
        let whose = Whose::of(&caller);
        Self::begin_with(|| uploads.place(whose, 1), host, caller, incoming, bytes).await
    }

    /// The same for a file that has its place already.
    ///
    /// # Errors
    ///
    /// When they may not, or when the library or the disk is full.
    pub async fn begin_in(
        place: Place,
        host: Arc<ServerHost>,
        caller: Caller,
        incoming: Incoming,
        bytes: Option<u64>,
    ) -> Result<Self, Wrong> {
        Self::begin_with(|| Some(place), host, caller, incoming, bytes).await
    }

    async fn begin_with(
        place: impl FnOnce() -> Option<Place>,
        host: Arc<ServerHost>,
        caller: Caller,
        incoming: Incoming,
        bytes: Option<u64>,
    ) -> Result<Self, Wrong> {
        let config = config();
        let settings = config.section::<Pictures>();
        let (storage, files) = (Counted::new(), FilesOn::chosen()?);
        let library = Library::new(&storage, &*host);
        library.may_upload(&caller, &incoming).await?;
        if let Err(too_many) = limits::may_send(&caller).await? {
            let wait = too_many.wait.as_secs();
            return Err(Error::TooMuch { wait }.into());
        }
        let room = settings.room();
        if let Some(most) = room {
            let used = library.space_used(&caller).await?;
            if used >= most {
                return Err(Error::NoRoom { needed: used, most }.into());
            }
        }
        let place = place().ok_or(Wrong::NoPlace)?;
        not_paused(&place)?;
        let most = largest(settings, &incoming);
        let promise = place.promise(files.folder()?, bytes.unwrap_or(0).min(most));
        let promise = promise.map_err(|Full| Wrong::DiskFull)?;
        let key = FileKey::generate(&*host)?;
        let until = host.now().unix_millis().saturating_add(SET_ASIDE);
        storage.set_aside(&key, Timestamp::from_unix_millis(until)).await?;
        Ok(Self {
            keep: clean_up_unless_kept(&storage, &host, &files, &key)?,
            storage,
            settings: settings.clone(),
            host,
            files,
            room,
            caller,
            incoming,
            key,
            place,
            promise: Arc::new(Mutex::new(promise)),
        })
    }

    /// The same upload, for a file whose name is only known now.
    #[must_use]
    pub fn named(mut self, name: String) -> Self {
        if matches!(self.incoming, Incoming::New(_)) {
            self.incoming = Incoming::New(name);
        }
        self
    }

    /// Write the file as it arrives.
    ///
    /// # Errors
    ///
    /// When the connection breaks, the file is too large, or it can't be written.
    pub async fn receive<S, E>(self, sent: S) -> Result<Received, Wrong>
    where
        S: Stream<Item = Result<Bytes, E>> + Send + 'static,
        E: Into<laravel::Error> + Send + 'static,
    {
        let most = largest(&self.settings, &self.incoming);
        let arriving = Arc::new(Mutex::new(Arriving {
            promise: Some(Arc::clone(&self.promise)),
            ..Arriving::default()
        }));
        let (over, counted) = count_when_over(&self.caller, &arriving)?;
        let known = Arc::clone(&arriving);
        let stream = fast_enough(sent).map(move |piece| {
            let mut known = known.lock().unwrap_or_else(PoisonError::into_inner);
            let slow = |TooSlow| laravel::Error::msg("the file arrives too slowly");
            known.take(piece.map_err(slow).and_then(|piece| piece.map_err(Into::into)), most)
        });
        let path = self.key.file(ORIGINAL)?;
        let longest = match self.caller.through {
            Through::Ai(_) => LONGEST_FOR_TOOLS,
            Through::Dashboard | Through::Program(_) | Through::Plugin { .. } => LONGEST,
        };
        let written = tokio::time::timeout(longest, self.files.receive(&path, stream)).await;
        drop(over);
        counted
            .await
            .map_err(|_| laravel::Error::msg("what was sent couldn't be counted"))?;
        let known = std::mem::take(&mut *arriving.lock().unwrap_or_else(PoisonError::into_inner));
        match (known.wrong, written) {
            (Some(wrong), _) => return Err(wrong),
            (None, Err(_)) => return Err(Wrong::Broken),
            (None, Ok(Err(error))) => return Err(error.into()),
            (None, Ok(Ok(()))) => {}
        }
        Ok(Received {
            upload: self,
            bytes: known.bytes,
            hash: hex(&known.hash.finalize()),
            start: known.start,
        })
    }

    fn promise(&self) -> MutexGuard<'_, Promise> {
        self.promise.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn library(&self) -> Library<'_, Counted, ServerHost> {
        Library::new(&self.storage, &*self.host)
    }
}

/// How large a file for this can be.
fn largest(settings: &Pictures, incoming: &Incoming) -> u64 {
    match incoming {
        Incoming::Film(_) => settings.largest_video(),
        Incoming::New(_) | Incoming::For(_) => settings.largest(),
    }
}

fn not_paused(place: &Place) -> Result<(), Wrong> {
    place
        .pause()
        .map_or(Ok(()), |wait| Err(Wrong::Paused(wait.as_secs().max(1))))
}

/// Count what has arrived as soon as nothing more does, whatever the reason. That can also be that whoever receives it is
/// gone, so a task of its own does it. The second end hears when it's done.
fn count_when_over(
    caller: &Caller,
    arriving: &Arc<Mutex<Arriving>>,
) -> laravel::Result<(oneshot::Sender<()>, oneshot::Receiver<()>)> {
    let (over, is_over) = oneshot::channel::<()>();
    let (tell, counted) = oneshot::channel();
    let (caller, arriving) = (caller.clone(), Arc::clone(arriving));
    laravel::task::background(async move {
        // Nobody ever says anything here: the other end is dropped.
        let _ = is_over.await;
        let bytes = arriving.lock().unwrap_or_else(PoisonError::into_inner).bytes;
        limits::received(&caller, bytes).await?;
        let _ = tell.send(());
        Ok(())
    })?;
    Ok((over, counted))
}

/// Delete the files under `key` as soon as nobody can say any more that they are kept.
fn clean_up_unless_kept(
    storage: &Counted,
    host: &Arc<ServerHost>,
    files: &FilesOn,
    key: &FileKey,
) -> laravel::Result<oneshot::Sender<()>> {
    let (keep, kept) = oneshot::channel::<()>();
    let (storage, host, files, key) = (storage.clone(), Arc::clone(host), files.clone(), key.clone());
    laravel::task::background(async move {
        if kept.await.is_err() {
            Library::new(&storage, &*host).give_up(&files, &key).await?;
        }
        Ok(())
    })?;
    Ok(keep)
}

/// The caller with what they may do at this moment. A file takes its time, and what someone took away from their AI tool
/// since it began is gone here too. What a person may do is read by the core, each time.
async fn who_asks_now(caller: &Caller) -> Result<Caller, Wrong> {
    let Through::Ai(connection) = &caller.through else {
        return Ok(caller.clone());
    };
    let ended = || Error::NotAllowed("this connection has ended".into());
    let id = connection.id.parse::<Uuid>().map_err(|_| ended())?;
    let connection = connections::working(id).await?.ok_or_else(ended)?;
    Ok(connection.caller())
}

impl Received {
    /// Make it a picture in the library. `steps` hears how far it is.
    ///
    /// # Errors
    ///
    /// When the file isn't a picture that we take, when the person or their tool lost the right to upload meanwhile, or
    /// when the server fails.
    pub async fn finish(self, steps: &watch::Sender<Step>) -> Result<Done, Wrong> {
        let upload = &self.upload;
        if let Incoming::Film(id) = upload.incoming {
            return self.finish_film(id, steps).await;
        }
        let known = upload.library();
        let caller = who_asks_now(&upload.caller).await?;
        let known = known.save_known(&caller, &upload.incoming, &self.hash).await?;
        if let Some(saved) = known {
            return Ok(Done {
                saved,
                left_out: Vec::new(),
            });
        }
        // The first bytes are enough to know most other kinds of files, so those don't have to wait.
        if let Err(refused @ Refused::NotSupported(_)) = Format::of(&self.start) {
            return Err(Rejected::from(refused).into());
        }

        let mut ticket = upload.place.wait();
        ticket
            .turn(|ahead| {
                steps.send_replace(Step::InLine(ahead));
            })
            .await?;
        // Another file of theirs can have changed that meanwhile.
        not_paused(&upload.place)?;
        steps.send_replace(Step::Making);
        upload.promise().copies().map_err(|Full| Wrong::DiskFull)?;
        // What is free now, and not when the file began to arrive.
        let (limits, original) = (upload.settings.limits(), upload.key.file(ORIGINAL)?);
        let file = upload.files.read(&original, limits.bytes).await?;
        let place = upload.place.clone();
        let work = async move {
            let made = worker::make(&file, &limits).await;
            if matches!(made, Err(Refused::TooSlow)) {
                // Before the turn goes on, so that the next one is somebody else's.
                place.got_stuck();
            }
            made.map_err(|refused| Rejected::new(refused, &file))
        };
        let made = ticket.work(work).await??;

        for copy in &made.copies {
            let path = upload.key.file(&copy.name())?;
            upload.promise().write(copy.bytes.len() as u64);
            upload.files.keep(&path, copy.bytes.clone()).await?;
        }
        let left_out = made.left_out.clone();
        let file = self.describe(&made);
        let library = upload.library();
        let caller = who_asks_now(&upload.caller).await?;
        let saved = library.save(&caller, &upload.incoming, &file, upload.room).await?;
        if !saved.already {
            // It's no error when the task is gone: the server is stopping, and the files have their picture.
            let _ = self.upload.keep.send(());
        }
        Ok(Done { saved, left_out })
    }

    /// A video lies beside the picture that has it, so it lives and dies with that. What was sent has a key of its own, which
    /// nobody keeps.
    async fn finish_film(&self, id: Id, steps: &watch::Sender<Step>) -> Result<Done, Wrong> {
        let upload = &self.upload;
        let mut ticket = upload.place.wait();
        ticket
            .turn(|ahead| {
                steps.send_replace(Step::InLine(ahead));
            })
            .await?;
        steps.send_replace(Step::Making);
        let most = upload.settings.largest_video();
        let file = upload.files.read(&upload.key.file(ORIGINAL)?, most).await?;
        let work = laravel::task::spawn_blocking(move || componentor_pictures::video(file));
        let (file, about) = ticket.work(work).await?.map_err(laravel::Error::from)??;
        let caller = who_asks_now(&upload.caller).await?;
        let library = upload.library();
        let key = library.film_place(&caller, id).await?;
        let film = media::PictureCopy {
            // What is under an address never changes, so another video has another name.
            name: format!("film-{}.mp4", &self.hash[..24]),
            kind: media::CopyKind::Film,
            width: about.width,
            height: about.height,
            bytes: file.len() as u64,
        };
        upload.promise().write(film.bytes);
        upload.files.keep(&key.file(&film.name)?, file).await?;
        let view = library.save_film(&caller, id, Some((&key, &film)), upload.room).await?;
        Ok(Done {
            saved: Saved { view, already: false },
            left_out: Vec::new(),
        })
    }

    fn describe(&self, made: &Made) -> PictureFile {
        let copies = made.copies.iter().map(|copy| media::PictureCopy {
            name: copy.name(),
            kind: match copy.kind {
                CopyKind::Still => media::CopyKind::Still,
                CopyKind::FirstFrame => media::CopyKind::FirstFrame,
                CopyKind::Moving => media::CopyKind::Moving,
                CopyKind::Drawing => media::CopyKind::Drawing,
            },
            width: copy.width,
            height: copy.height,
            bytes: copy.bytes.len() as u64,
        });
        let hidden = made.hidden.iter().map(|hidden| match hidden {
            Hidden::Place => media::Hidden::Place,
            Hidden::Camera => media::Hidden::Camera,
        });
        PictureFile {
            key: self.upload.key.clone(),
            format: match made.format {
                Format::Jpeg => PictureFormat::Jpeg,
                Format::Png => PictureFormat::Png,
                Format::WebP => PictureFormat::Webp,
                Format::Gif => PictureFormat::Gif,
                Format::Svg => PictureFormat::Svg,
            },
            bytes: self.bytes,
            width: made.width,
            height: made.height,
            hash: self.hash.clone(),
            copies: copies.collect(),
            film: None,
            hidden: hidden.collect(),
        }
    }
}
