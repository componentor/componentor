use app::api::ServerHost;
use componentor_core::operations::Host as _;
use componentor_core::ports::Clock as _;
use componentor_core::{Hlc, NodeId, Timestamp};
use laravel::testing::prelude::*;

#[laravel::test]
async fn a_stranger_hears_that_the_api_works_and_not_which_version(app: Application) {
    let answer = app.get("/api/v1/status").await;
    answer.assert_ok();
    assert_eq!(answer.text(), r#"{"status":"ok"}"#);
    for path in ["/", "/up", "/api/v1/status", "/dashboard/sign-in", "/start.css"] {
        let answer = app.get(path).await;
        let headers = format!("{:?}", answer.headers());
        for version in [componentor_core::VERSION, laravel::VERSION] {
            let is_told = answer.text().contains(version) || headers.contains(version);
            assert!(!is_told, "{version} at {path}");
        }
    }
}

#[laravel::test]
async fn the_health_check_answers(app: Application) {
    app.get("/up").await.assert_ok();
}

/// The clock that every change gets.
#[laravel::test]
async fn every_value_is_higher_than_all_before_it(_app: Application) {
    let host = ServerHost::start().unwrap();
    let mut last = host.tick(None).unwrap();
    for _ in 0..1_000 {
        let next = host.tick(None).unwrap();
        assert!(next > last);
        last = next;
    }
    // Also than one from a clock that was a year ahead.
    let ahead = Timestamp::from_unix_millis(host.now().unix_millis() + 31_536_000_000);
    let ahead = Hlc::new(ahead, 7, NodeId(1)).unwrap();
    assert!(host.tick(Some(ahead)).unwrap() > ahead);
    assert_ne!(ServerHost::start().unwrap().tick(None).unwrap().node(), last.node());
}
