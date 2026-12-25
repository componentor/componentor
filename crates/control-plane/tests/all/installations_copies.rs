//! The same installation through two copies of the app at once, as during a deployment. These tests commit.

use crate::support::copies::with_two_copies;
use app::installations::{self, Report};
use laravel::Application;

#[tokio::test(flavor = "multi_thread")]
async fn calls_at_the_same_moment_are_counted_once_each() {
    with_two_copies(
        |app| app,
        async |one, two| {
            // Not around midnight, where some would count for each day.
            for app in [one, two] {
                app.travel_to(laravel::time::Timestamp::from_second(1_800_014_400).unwrap());
            }
            let count = async |app: &Application, number: u8| {
                let report = format!(r#"{{"number":"{number:032x}","version":"0.1.0"}}"#);
                let report = Report::read(report.as_bytes()).unwrap();
                let ip = [10, 0, 0, number].into();
                let counted = app.scope(async || installations::count(&report, ip).await).await;
                assert!(counted.unwrap());
            };
            // Each of ten comes four times, and the first of the day is a race too.
            for number in 0..10 {
                tokio::join!(
                    count(one, number),
                    count(two, number),
                    count(one, number),
                    count(two, number),
                    count(two, number + 100),
                );
            }
            let numbers = one.scope(async || installations::numbers().await).await.unwrap();
            assert_eq!((numbers.known, numbers.ever), (20, 20));
            assert_eq!(numbers.days.iter().map(|day| day.heard).sum::<i64>(), 20);
        },
    )
    .await
    .unwrap();
}
