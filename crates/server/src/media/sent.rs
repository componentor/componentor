//! The body of a request that is a file.

use std::sync::Arc;
use std::time::Duration;

use futures_util::{Stream, StreamExt as _, stream};
use laravel::axum::Error;
use laravel::axum::body::{Body, BodyDataStream, Bytes};
use laravel::config::config;
use tokio::sync::Mutex;

use super::Wrong;
use crate::config::pictures::Pictures;

/// For how long the rest of a file is read that is refused already.
const PATIENCE: Duration = Duration::from_mins(1);

/// A file that is on its way. It can be refused in the middle, for example because the disk is full. If the connection
/// were closed then, a browser that is still sending would say that it broke, and nobody would read why. So the rest is
/// read and thrown away first.
#[derive(Debug, Clone)]
pub struct Sent(Arc<Mutex<BodyDataStream>>);

impl Sent {
    pub fn new(body: Body) -> Self {
        Self(Arc::new(Mutex::new(body.into_data_stream())))
    }

    /// What arrives, from where it is now.
    pub fn pieces(&self) -> impl Stream<Item = Result<Bytes, Error>> + Send + 'static {
        stream::unfold(Arc::clone(&self.0), |body| async {
            let piece = body.lock().await.next().await?;
            Some((piece, body))
        })
    }

    /// Before it's said why the file was refused while it arrived. Nothing more comes of one that broke off.
    pub async fn read_away_for(&self, wrong: &Wrong) {
        if !matches!(wrong, Wrong::Broken) {
            self.read_away(config().section::<Pictures>().largest()).await;
        }
    }

    /// At most about so many bytes. It makes no difference whether all of the rest comes.
    pub async fn read_away(&self, most: u64) {
        let rest = async {
            let (mut body, mut read) = (self.0.lock().await, 0);
            while let Some(Ok(piece)) = body.next().await {
                read += piece.len() as u64;
                if read > most {
                    break;
                }
            }
        };
        let _ = tokio::time::timeout(PATIENCE, rest).await;
    }
}
