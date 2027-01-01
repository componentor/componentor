//! The files of a site's own fonts (record 0005, decision 42): from somebody's file to one that visitors get from the site
//! itself, and from nobody else.
//!
//! `componentor-fonts` reads a file and makes it anew. The file is kept as those of pictures are, and the core puts it into the
//! design. When that comes to nothing, the file is deleted again, at once or by the clean-up a day later.

use componentor_core::access::Caller;
use componentor_core::design::{FontFile, family_name, fewer_ranges, is_hash};
use componentor_core::files::FileKey;
use componentor_core::operations::{DesignView, Designs, Library, NewFont};
use componentor_core::ports::{Clock as _, Files as _, Storage};
use componentor_core::{Error, Timestamp};
use componentor_fonts::{Font, Kind};
pub use componentor_fonts::{MAX_BYTES, Refused};
use futures_util::{Stream, StreamExt as _};
use laravel::axum::body::{Body, Bytes};
use laravel::prelude::*;
use sha2::{Digest as _, Sha256};
use tokio::sync::Semaphore;
use tokio::task::spawn_blocking;

use crate::api::ServerHost;
use crate::files::FilesOn;
use crate::limits;
use crate::media::{Wrong, fast_enough};

/// For how long a key is set aside.
const SET_ASIDE: i64 = 24 * 60 * 60 * 1000;
/// Packing a large font takes all of a processor for some seconds, so there's one at a time.
static READING: Semaphore = Semaphore::const_new(1);

/// What a font is asked for by, from another server.
pub const ACCEPT: &str = "font/woff2,font/woff,font/ttf,font/otf,application/octet-stream;q=0.9";

/// What came of bringing a file.
#[derive(Debug)]
pub struct Brought {
    /// The design, as it is now.
    pub view: DesignView,
    /// The short name of the font that the file is in.
    pub font: String,
}

/// What somebody says about a file that they bring.
#[derive(Debug, Clone, Default)]
pub struct About {
    /// What the file is called.
    pub file: String,
    /// What to call the font instead of what the file says.
    pub name: Option<String>,
    /// What it's like, `sans`, `serif` or `mono`, instead of what the file says.
    pub like: Option<String>,
}

/// Whether the caller may bring a font now. Asked before anything of the file is read.
///
/// # Errors
///
/// When they may not, or have sent too much today.
pub async fn may_bring<S: Storage>(storage: &S, host: &ServerHost, caller: &Caller) -> std::result::Result<(), Wrong> {
    Designs::new(storage, host).may_add_fonts(caller).await?;
    if let Err(too_many) = limits::may_send(caller).await? {
        let wait = too_many.wait.as_secs();
        return Err(Error::TooMuch { wait }.into());
    }
    Ok(())
}

/// All of a file, as it arrives.
///
/// # Errors
///
/// [`Wrong::Broken`] when it stops, or hardly moves, and [`Refused::TooLarge`] when it's too large.
pub async fn collect<E: Send + 'static>(
    pieces: impl Stream<Item = std::result::Result<Bytes, E>> + Send + 'static,
) -> std::result::Result<Vec<u8>, Wrong> {
    let mut pieces = std::pin::pin!(fast_enough(pieces));
    let mut file = Vec::new();
    while let Some(piece) = pieces.next().await {
        let Ok(Ok(piece)) = piece else {
            return Err(Wrong::Broken);
        };
        if file.len() + piece.len() > MAX_BYTES {
            return Err(Wrong::Font(Refused::TooLarge));
        }
        file.extend_from_slice(&piece);
    }
    Ok(file)
}

/// Bring a font, for a caller who [may](may_bring).
///
/// # Errors
///
/// [`Wrong::Font`] when the file can't be used, and [`Error::Invalid`] when a name can't be one or the site has too many
/// fonts.
pub async fn bring<S: Storage>(
    storage: &S,
    host: &ServerHost,
    caller: &Caller,
    about: About,
    bytes: Vec<u8>,
) -> std::result::Result<Brought, Wrong> {
    limits::received(caller, bytes.len() as u64).await?;
    let font = {
        let _turn = READING.acquire().await.map_err(laravel::Error::from)?;
        let read = spawn_blocking(move || componentor_fonts::read(&bytes));
        read.await.map_err(laravel::Error::from)?.map_err(Wrong::Font)?
    };
    let said = |name: &Option<String>| name.clone().filter(|name| !name.trim().is_empty());
    let name = said(&about.name)
        .or_else(|| said(&font.family))
        .or_else(|| name_of_file(&about.file))
        .unwrap_or_else(|| "Font".to_owned());
    let like = about.like.unwrap_or_else(|| like_of(font.kind).to_owned());

    let disk = FilesOn::chosen()?;
    let key = FileKey::generate(host)?;
    let until = host.now().unix_millis().saturating_add(SET_ASIDE);
    storage.set_aside(&key, Timestamp::from_unix_millis(until)).await?;
    let saved = async {
        let (file, woff2) = describe(key.clone(), font);
        disk.write(&file.path()?, woff2).await?;
        Designs::new(storage, host)
            .add_fonts(caller, &[NewFont { name, like, file }])
            .await
    };
    let saved = saved.await;
    // The same file can be there already. The clean-up does what fails here.
    let is_used = saved
        .as_ref()
        .is_ok_and(|(view, _)| view.design.fonts().keys().any(|one| *one == key));
    if !is_used && let Err(error) = Library::new(storage, host).give_up(&disk, &key).await {
        tracing::warn!(%error, "the file of a font is deleted later");
    }
    let (view, names) = saved?;
    let font = names.into_iter().next().unwrap_or_default();
    Ok(Brought { view, font })
}

const fn like_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Sans => "sans",
        Kind::Serif => "serif",
        Kind::Mono => "mono",
    }
}

/// What a font is called whose file doesn't say it.
fn name_of_file(name: &str) -> Option<String> {
    let last = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let stem = last.rsplit_once('.').map_or(last, |(stem, _)| stem);
    family_name(&stem.replace(['-', '_'], " "))
}

/// A font for the design, and its file.
fn describe(key: FileKey, font: Font) -> (FontFile, Vec<u8>) {
    let exactly = |number: f32| (f64::from(number) * 10_000.0).round() / 10_000.0;
    let both = |(least, most): (f32, f32)| (exactly(least), exactly(most));
    let hash = componentor_accounts::session::hex(&Sha256::digest(&font.woff2));
    let file = FontFile {
        key,
        hash: hash[..16].to_owned(),
        bytes: font.woff2.len() as u64,
        weight: font.weight,
        is_italic: font.is_italic,
        slant: font.slant.map(both),
        stretch: font.stretch.map(both),
        axes: font
            .axes
            .into_iter()
            .map(|(name, least, most)| (name, exactly(least), exactly(most)))
            .collect(),
        ascent: exactly(font.ascent),
        descent: exactly(font.descent),
        gap: exactly(font.gap),
        width: exactly(font.width),
        covers: fewer_ranges(&font.covers),
    };
    (file, font.woff2)
}

/// A file for visitors. `None` when there's none at this address. The key is as good as a password, and what is under one never
/// changes, so nothing else is asked.
///
/// The frame that somebody builds a page in counts as another site, so it asks with `?frame` and gets the leave to use the
/// file. No other site does.
///
/// # Errors
///
/// When the storage for files fails.
pub async fn visit(request: &Request, key: &str, name: &str) -> laravel::Result<Option<Response>> {
    let is_one = name.strip_suffix(".woff2").is_some_and(is_hash);
    let Some(key) = FileKey::parse(key).filter(|_| is_one) else {
        return Ok(None);
    };
    let tag = format!("\"{name}\"");
    let has_it = request.header("if-none-match").is_some_and(|tags| {
        tags.split(',')
            .any(|known| known.trim().trim_start_matches("W/") == tag)
    });
    let response = if has_it {
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        let file = match FilesOn::chosen()?.open(&key.file(name)?).await {
            Ok(file) => file,
            Err(Error::NotFound) => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        let size = file.metadata.size.to_string();
        let body = Body::from_stream(file.stream).into_response();
        body.with_header("content-length", size)
    };
    let response = response
        .with_header("content-type", "font/woff2")
        .with_header("content-security-policy", "default-src 'none'; sandbox")
        .with_header("x-content-type-options", "nosniff")
        .with_header("cache-control", "public, max-age=31536000, immutable")
        .with_header("etag", tag);
    Ok(Some(if request.uri().query() == Some("frame") {
        response.with_header("access-control-allow-origin", "null")
    } else {
        response
    }))
}

#[cfg(test)]
mod tests {
    use super::name_of_file;

    #[test]
    fn a_font_without_a_name_is_called_as_its_file() {
        for (file, name) in [
            ("My_Font-Bold.woff2", Some("My Font Bold")),
            ("C:\\fonts\\Blå.ttf", Some("Blå")),
            ("font", Some("font")),
            (".woff2", None),
            ("", None),
        ] {
            assert_eq!(name_of_file(file).as_deref(), name, "{file}");
        }
    }
}
