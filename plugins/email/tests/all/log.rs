use std::io;
use std::sync::{Arc, Mutex};

use componentor_email::Outcome;

use crate::{message, open};

#[derive(Clone, Default)]
struct Written(Arc<Mutex<Vec<u8>>>);

impl io::Write for Written {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// What is in the log after an email.
async fn logged(development: bool) -> String {
    let written = Written::default();
    let writer = written.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let sender = open("log", &[], development, None).unwrap();
    assert!(!sender.abilities().delivers);
    let _here = tracing::subscriber::set_default(subscriber);
    assert_eq!(sender.send(&message()).await, Outcome::Accepted { id: None });
    let written = written.0.lock().unwrap().clone();
    String::from_utf8(written).unwrap()
}

#[tokio::test]
async fn the_whole_email_is_in_the_log_only_in_development() {
    let all = logged(true).await;
    for part in [
        "0197-abc",
        "SECRET-TEXT",
        "SECRET-HTML",
        "ann@xn--bcher-kva.example",
        "Your login",
    ] {
        assert!(all.contains(part), "{part} in {all}");
    }
    let little = logged(false).await;
    assert!(
        little.contains("an email would be sent") && little.contains("0197-abc"),
        "{little}"
    );
    for part in ["SECRET", "ann@", "Your login"] {
        assert!(!little.contains(part), "{part} in {little}");
    }
}
