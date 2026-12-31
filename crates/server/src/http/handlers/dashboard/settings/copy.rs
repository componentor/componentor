//! The whole site as one file, for an administrator who wants to keep it or move it (record 0011, Decision 14). It's what
//! the command `backup` makes, so every Componentor takes it.

use componentor_accounts::audit::{self, Action};
use componentor_core::access::roles::MANAGE_OPTIONS;
use componentor_migrations::{Migrator, Release};
use fluent_bundle::FluentArgs;
use futures_util::{Stream, stream};
use laravel::axum::body::{Body, Bytes};
use laravel::config::config;
use laravel::db::{self, DatabaseManager};
use laravel::http::middleware::Timeout;
use laravel::prelude::*;
use laravel::time::ToSpan;
use tokio::fs::File;
use tokio::io::AsyncReadExt as _;
use tokio::sync::OwnedSemaphorePermit;
use url::Url;

use super::{Visit, confirm_first, go};
use crate::backup::archive::Holds;
use crate::backup::make::{self, Sending, Wanted};
use crate::backup::{owner, place, upgrade};
use crate::files::FilesOn;
use crate::limits::Room;
use crate::migrations::SITE;

pub const COPY: &str = "/dashboard/settings/copy";

const PIECE: usize = 256 * 1024;

pub fn routes(route: &mut Router) {
    route.get(COPY, show);
    // A large site takes a while to pack.
    route.post(COPY, download).middleware(Timeout::after(15.minutes()));
}

pub async fn show(session: Session, request: Request) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !person.access.has(MANAGE_OPTIONS) {
        return visit.refused().await;
    }
    let can = place::sqlite_file(&db::default_connection()?).is_some();
    visit.page("copy", data! { can }).await
}

pub async fn download(
    manager: Inject<DatabaseManager>,
    session: Session,
    request: Request,
) -> laravel::Result<Response> {
    let visit = Visit::begin(session, request).await?;
    let Some(person) = &visit.person else {
        return visit.sign_in_first();
    };
    if !person.access.has(MANAGE_OPTIONS) {
        return visit.refused().await;
    }
    if !visit.is_fresh().await? {
        return confirm_first(COPY);
    }
    let db = db::default_connection()?;
    let Some(database) = place::sqlite_file(&db) else {
        return go(COPY);
    };
    let Some(turn) = laravel::resolve::<Sending>().await?.take() else {
        visit.warn("whole-site-now")?;
        return go(COPY);
    };
    let needs = make::takes(&db).await?;
    if !laravel::resolve::<Room>().await?.has(needs)? {
        let mut args = FluentArgs::new();
        args.set("needs", place::size(needs));
        visit.warn_with(visit.text_with("whole-site-no-room", &args)?);
        return go(COPY);
    }
    let files = FilesOn::chosen()?;
    let folder = upgrade::own_folder(&database)?;
    let release = Migrator::new(db.clone(), &SITE).release().await?;
    let version = release.max(Some(env!("CARGO_PKG_VERSION").parse::<Release>()?));
    let version = version.map(|version| version.to_string()).unwrap_or_default();
    let wanted = Wanted {
        db: &db,
        manager: &manager,
        files: Some(&files),
        about: make::about(Holds::Site, version)?.from_site(owner::id(&database).ok()),
        database: Some(&database),
        to: &folder.join("download.tar"),
        overwrite: false,
    };
    let (file, size) = make::make_to_send(wanted).await?;
    audit::record(visit.by(person.id), Action::SiteDownloaded, None, None).await?;
    let body = Body::from_stream(pieces(File::from_std(file), turn));
    let name = format!("attachment; filename=\"{}\"", file_name());
    Ok(body
        .into_response()
        .with_header("content-type", "application/x-tar")
        .with_header("content-length", size.to_string())
        // It's mostly pictures, which don't get smaller. And without this, the browser can't say how much is left.
        .with_header("content-encoding", "identity")
        .with_header("content-disposition", name)
        .with_header("cache-control", "no-store"))
}

/// The file until its end, or until the browser goes away. Then it's gone, and the next one can be made.
fn pieces(file: File, turn: OwnedSemaphorePermit) -> impl Stream<Item = std::io::Result<Bytes>> {
    stream::try_unfold((file, turn), async |(mut file, turn)| {
        let mut piece = Vec::with_capacity(PIECE);
        let read = (&mut file).take(PIECE as u64).read_to_end(&mut piece).await?;
        Ok((read > 0).then(|| (Bytes::from(piece), (file, turn))))
    })
}

/// Such as `bakery.example-2026-12-31.tar`.
fn file_name() -> String {
    let address = Url::parse(&config().app.url).ok();
    let host = address.as_ref().and_then(Url::host_str).unwrap_or("site");
    let host: String = host
        .chars()
        .map(|letter| {
            if letter.is_ascii_alphanumeric() || letter == '.' {
                letter
            } else {
                '-'
            }
        })
        .collect();
    format!("{host}-{}.tar", laravel::now().date())
}
