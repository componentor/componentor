//! How fast a file must arrive. An upload that hardly moves would keep a file and a connection for hours.
//!
//! We wait for 45 seconds, and each 2 KB that arrive give back one of them. The slowest phone connections that are still in
//! use (GPRS) do twice that. So whoever sends a photo that way waits long, but it arrives, and there can be 45 seconds
//! without a byte on the way, which are a tunnel or a lift.
//!
//! The framework has a limit of its own for every request: a minute of waiting for each 16 KB (`server.body_timeout`).
//! Ours always ends first, at 53 seconds for that much, so there is only one rule to know.

use std::time::Duration;

use futures_util::{Stream, StreamExt as _, stream};
use laravel::axum::body::Bytes;
use tokio::time::{Instant, timeout};

const PATIENCE: Duration = Duration::from_secs(45);
/// So many bytes a second are enough, for however long it takes.
const ENOUGH: u32 = 2 * 1024;

/// Nothing came, or too little.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooSlow;

/// `body` for as long as it's fast enough. Time that is spent on what came already doesn't count.
pub fn fast_enough<S, E>(body: S) -> impl Stream<Item = Result<Result<Bytes, E>, TooSlow>> + Send + 'static
where
    S: Stream<Item = Result<Bytes, E>> + Send + 'static,
    E: Send + 'static,
{
    stream::unfold((Box::pin(body), Some(PATIENCE)), |(mut body, patience)| async move {
        let patience = patience?;
        let since = Instant::now();
        let Ok(piece) = timeout(patience, body.next()).await else {
            return Some((Err(TooSlow), (body, None)));
        };
        let piece = piece?;
        let bytes = piece.as_ref().map_or(0, Bytes::len);
        let earned = Duration::from_secs(bytes as u64) / ENOUGH;
        let patience = (patience.saturating_sub(since.elapsed()) + earned).min(PATIENCE);
        Some((Ok(piece), (body, Some(patience))))
    })
}

#[cfg(test)]
mod tests {
    use std::convert::Infallible;
    use std::time::Duration;

    use futures_util::{StreamExt as _, stream};
    use laravel::axum::body::Bytes;
    use laravel::config::Env;
    use laravel::config::server::Server;
    use tokio::time::{Instant, sleep};

    use super::{ENOUGH, PATIENCE, TooSlow, fast_enough};

    /// How many bytes arrive when a piece comes after each of these waits, and how it ends.
    async fn arrives(pieces: Vec<(u64, usize)>) -> (usize, Option<TooSlow>) {
        let body = stream::unfold(pieces.into_iter(), |mut pieces| async {
            let (wait, bytes) = pieces.next()?;
            sleep(Duration::from_secs(wait)).await;
            Some((Ok::<_, Infallible>(Bytes::from(vec![0; bytes])), pieces))
        });
        let mut body = Box::pin(fast_enough(body));
        let mut arrived = 0;
        while let Some(piece) = body.next().await {
            match piece {
                Ok(piece) => arrived += piece.unwrap().len(),
                Err(slow) => return (arrived, Some(slow)),
            }
        }
        (arrived, None)
    }

    #[tokio::test(start_paused = true)]
    async fn a_poor_connection_is_fast_enough_for_hours() {
        // 4 KB a second, in small pieces, and in one lump a minute.
        assert_eq!(arrives(vec![(1, 4_096); 6_000]).await, (24_576_000, None));
        assert_eq!(arrives(vec![(40, 245_760); 100]).await, (24_576_000, None));
    }

    #[tokio::test(start_paused = true)]
    async fn a_connection_can_be_gone_for_three_quarters_of_a_minute() {
        // A usual one, and a poor one that needs as long to make up for it.
        for (bytes, seconds) in [(20_000, 40), (4_096, 45)] {
            let mut pieces = vec![(1, bytes); seconds];
            pieces.push((44, bytes));
            pieces.extend(vec![(1, bytes); seconds]);
            pieces.push((44, bytes));
            assert_eq!(arrives(pieces).await, ((seconds * 2 + 2) * bytes, None));
        }
    }

    #[test]
    fn our_rule_ends_before_the_one_of_the_framework() {
        let most = PATIENCE + Duration::from_secs(16 * 1024) / ENOUGH;
        assert!(most < *Server::from_env(&Env::from_iter([("NAME", "value")])).body_timeout);
    }

    #[tokio::test(start_paused = true)]
    async fn whoever_sends_next_to_nothing_is_stopped() {
        // What comes makes it a little longer.
        let soon = PATIENCE..PATIENCE + Duration::from_secs(8);
        let begun = Instant::now();
        assert_eq!(arrives(vec![(1, 270); 100_000]).await.1, Some(TooSlow));
        assert!(soon.contains(&begun.elapsed()));
        // A fast beginning doesn't pay for the rest.
        let mut pieces = vec![(0, 5_000_000)];
        pieces.extend(vec![(1, 270); 100_000]);
        let begun = Instant::now();
        assert_eq!(arrives(pieces).await.1, Some(TooSlow));
        assert!(soon.contains(&begun.elapsed()));
        assert_eq!(arrives(vec![(46, 1_000_000)]).await, (0, Some(TooSlow)));
    }
}
