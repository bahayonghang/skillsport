//! SQLite connection-pool construction.

use std::path::Path;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::Row;

use super::types::DbPool;

fn pool_options() -> SqlitePoolOptions {
    SqlitePoolOptions::new().after_connect(|connection, _metadata| {
        Box::pin(async move {
            sqlx::query("PRAGMA foreign_keys = ON")
                .execute(&mut *connection)
                .await?;
            let enabled = sqlx::query("PRAGMA foreign_keys")
                .fetch_one(&mut *connection)
                .await?
                .try_get::<i64, _>(0)?;
            if enabled != 1 {
                return Err(sqlx::Error::InvalidArgument(
                    "SQLite foreign key enforcement could not be enabled".to_string(),
                ));
            }
            Ok(())
        })
    })
}

pub(crate) async fn create_pool(db_path: &Path) -> Result<DbPool, sqlx::Error> {
    let options = SqliteConnectOptions::new()
        .filename(db_path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal);

    pool_options()
        .max_connections(5)
        .connect_with(options)
        .await
}

#[cfg(any(test, feature = "test-support"))]
pub(crate) async fn create_memory_pool() -> Result<DbPool, sqlx::Error> {
    pool_options().connect(":memory:").await
}

#[cfg(any(test, feature = "test-support"))]
pub(crate) async fn create_memory_pool_single_conn() -> Result<DbPool, sqlx::Error> {
    // Follow sqlx `Pool::acquire`'s contract for single-connection `:memory:`
    // pools: disabling `test_before_acquire` (with no `before_acquire` or
    // `after_connect` callbacks) removes the `.await` yield points between
    // popping the idle connection and returning it, so cancelling an in-flight
    // query never drops the sole `:memory:` connection and wipes the schema.
    let options = SqliteConnectOptions::new()
        .in_memory(true)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .idle_timeout(None)
        .max_lifetime(None)
        .test_before_acquire(false)
        .connect_with(options)
        .await?;
    let enabled: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
        .fetch_one(&pool)
        .await?;
    if enabled != 1 {
        return Err(sqlx::Error::InvalidArgument(
            "SQLite foreign key enforcement could not be enabled".to_string(),
        ));
    }
    Ok(pool)
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Waker};

    use super::*;

    #[tokio::test]
    async fn single_conn_memory_pool_survives_cancelled_acquire_and_aborted_queries() {
        let pool = create_memory_pool_single_conn().await.unwrap();
        let fk: i64 = sqlx::query_scalar("PRAGMA foreign_keys")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(fk, 1);

        sqlx::query("CREATE TABLE sentinel (id INTEGER PRIMARY KEY)")
            .execute(&pool)
            .await
            .unwrap();
        sqlx::query("INSERT INTO sentinel (id) VALUES (42)")
            .execute(&pool)
            .await
            .unwrap();

        while pool.num_idle() == 0 {
            tokio::task::yield_now().await;
        }

        // Poll `acquire()` once while the sole connection is idle and drop it
        // immediately. With `test_before_acquire(true)` (sqlx default), the
        // connection is popped and then awaits `ping()`; dropping the future
        // there drops the only `:memory:` connection and wipes the schema.
        {
            let mut fut = pin!(pool.acquire());
            let mut cx = Context::from_waker(Waker::noop());
            let _ = fut.as_mut().poll(&mut cx);
        }

        let value: i64 = sqlx::query_scalar("SELECT id FROM sentinel")
            .fetch_one(&pool)
            .await
            .expect("schema must survive a cancelled acquire on single-conn :memory: pool");
        assert_eq!(value, 42);

        // Hammer the pool with aborted concurrent queries (as happens when
        // `CentralModel::reload` replaces an in-flight `Library::load`).
        for _ in 0..200 {
            let p = pool.clone();
            let handle = tokio::spawn(async move {
                let _ = tokio::try_join!(
                    sqlx::query_scalar::<_, i64>("SELECT id FROM sentinel").fetch_one(&p),
                    sqlx::query_scalar::<_, i64>("SELECT id FROM sentinel").fetch_one(&p),
                    sqlx::query_scalar::<_, i64>("SELECT id FROM sentinel").fetch_one(&p),
                );
            });
            tokio::task::yield_now().await;
            handle.abort();
            let _ = handle.await;
        }

        let after: i64 = sqlx::query_scalar("SELECT id FROM sentinel")
            .fetch_one(&pool)
            .await
            .expect("schema must survive repeated aborted queries");
        assert_eq!(after, 42);
    }
}
