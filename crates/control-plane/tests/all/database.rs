use laravel::db;
use laravel::testing::prelude::*;

/// Runs on each engine in CI, so every one is reachable from this app.
#[laravel::test]
async fn it_has_a_working_database(_app: Application) -> laravel::Result<()> {
    let answer = db::query!("SELECT 40 + 2").scalar::<i64>().await?;
    assert_eq!(answer, Some(42));
    Ok(())
}
