//! Rows in an order, however long they are.
//!
//! MySQL sorts rows with everything in them, and refuses when one is larger than the memory that a connection sorts in:
//! 256 KB, as it comes. A page can be many times that. More memory would only move the limit, because rows are also
//! merged several at once. So then the ids are sorted alone, and the rows are put in their order. The other databases
//! never refuse.
//!
//! Every query for rows that hold what somebody wrote goes through here, unless its order is that of an index which it
//! must use anyway.

use std::collections::HashMap;

use laravel::db::{Builder, DatabaseError, Row, col};
use laravel::str::Uuid;

use crate::convert::read;

/// The rows of `sorted`, a query with an order. Of `columns`, which must have the id, or all.
pub(crate) async fn rows(sorted: Builder, columns: Option<&[&str]>) -> laravel::Result<Vec<Row>> {
    let whole = select(sorted.clone(), columns);
    match whole.into_query().select().await {
        Err(error) if had_no_room(&error) => ids_first(&sorted, columns).await,
        read => read,
    }
}

async fn ids_first(sorted: &Builder, columns: Option<&[&str]>) -> laravel::Result<Vec<Row>> {
    loop {
        let ids = sorted.clone().select(["id"]).into_query().select().await?;
        let ids = ids.iter().map(|row| read::<Uuid>(row, "id"));
        let ids: Vec<Uuid> = ids.collect::<Result<_, _>>()?;
        // Still with what was asked for: somebody can have put one in the trash in between.
        let unsorted = sorted.clone().unordered().filter(col("id").is_in(ids.clone()));
        let rows = select(unsorted, columns).into_query().select().await?;
        let of = |row: Row| Ok((read::<Uuid>(&row, "id")?, row));
        let mut rows: HashMap<Uuid, Row> = rows.into_iter().map(of).collect::<laravel::Result<_>>()?;
        let rows: Vec<Row> = ids.iter().filter_map(|id| rows.remove(id)).collect();
        // Fewer when somebody deleted one in between, or changed it so that it doesn't belong here. The page would then seem to be the last one.
        if rows.len() == ids.len() {
            return Ok(rows);
        }
    }
}

fn select(builder: Builder, columns: Option<&[&str]>) -> Builder {
    match columns {
        Some(columns) => builder.select(columns),
        None => builder,
    }
}

fn had_no_room(error: &laravel::Error) -> bool {
    const OUT_OF_SORT_MEMORY: u16 = 1038;
    error
        .downcast_ref::<DatabaseError>()
        .and_then(DatabaseError::as_server_error)
        .is_some_and(|server| server.mysql_errno == Some(OUT_OF_SORT_MEMORY))
}
