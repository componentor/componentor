//! The newest entries of each type, without what is in them.

use componentor_core::ports::{CopyOutline, Outline};
use componentor_core::record::{COMMON_COLUMNS, Column, FIELDS, Scalar};
use componentor_core::{Error, Id, Kind, Query, Result, Row as Values};
use laravel::db::{self, Connection, Row, Selection, col};
use laravel::str::Uuid;

use crate::convert::{read, read_id, read_scalar, read_timestamp, uuid};
use crate::port;
use crate::query::matching;

/// One question. The database numbers the entries of each type by when they changed, with only their ids, and joins what there is
/// to know about the first ones.
pub(crate) async fn of_each(
    connection: &Connection,
    query: &Query,
    most: u32,
    copies_by: Option<Id>,
) -> Result<Vec<Outline>> {
    if query.kind != Kind::Post {
        return Err(Error::Invalid(format!("a {} has no type", query.kind)));
    }
    // An entry counts at the later of its two times.
    let nth = match copies_by.map(uuid) {
        None => db::raw!(
            "ROW_NUMBER() OVER (PARTITION BY posts.type ORDER BY COALESCE((SELECT drafts.updated_at FROM drafts \
             WHERE drafts.id = posts.id AND drafts.updated_at > posts.updated_at), posts.updated_at) DESC, posts.id DESC)"
        ),
        Some(author) => db::raw!(
            "ROW_NUMBER() OVER (PARTITION BY posts.type ORDER BY COALESCE((SELECT drafts.updated_at FROM drafts \
             WHERE drafts.id = posts.id AND drafts.updated_at > posts.updated_at AND posts.author_id = {author}), \
             posts.updated_at) DESC, posts.id DESC)"
        ),
    };
    let numbered = matching(connection, query)
        .map_err(port)?
        .select((col("id"), nth.alias("nth")));
    let columns = || {
        let common = COMMON_COLUMNS.iter().filter(|column| column.name == "updated_at");
        common
            .chain(Kind::Post.columns())
            .filter(|column| column.name != FIELDS)
    };
    let mut selected: Vec<Selection> = vec![
        col("posts.id").alias("id"),
        col("drafts.id").alias("copy_id"),
        col("drafts.title").alias("copy_title"),
        col("drafts.slug").alias("copy_slug"),
        col("drafts.updated_at").alias("copy_updated_at"),
        col("revisions.snapshot").alias("base"),
    ];
    selected.extend(columns().map(|column| col(format!("posts.{}", column.name)).alias(column.name)));
    let rows = connection
        .table(db::sub(numbered, "numbered"))
        .join(Kind::Post.table(), col("posts.id").eq(col("numbered.id")))
        .left_join(Kind::Draft.table(), col("drafts.id").eq(col("posts.id")))
        // What the copy was made from, when that isn't what is live now.
        .left_join(
            "revisions",
            col("revisions.entity_id").eq(col("posts.id"))
                & col("revisions.entity_kind").eq(Kind::Post.as_str())
                & col("revisions.number").eq(col("drafts.base_version"))
                & col("drafts.base_version").ne(col("posts.version")),
        )
        .filter(col("numbered.nth").le(i64::from(most)))
        .select(selected)
        .into_query()
        .select()
        .await
        .map_err(port)?;
    rows.iter().map(|row| outline(row, columns())).collect()
}

fn outline<'a>(row: &Row, columns: impl Iterator<Item = &'a Column>) -> Result<Outline> {
    let value =
        |column: &Column| -> Result<(String, Scalar)> { Ok((column.name.to_owned(), read_scalar(column, row)?)) };
    let copy = match read::<Option<Uuid>>(row, "copy_id")? {
        None => None,
        Some(_) => Some(CopyOutline {
            title: read(row, "copy_title")?,
            slug: read(row, "copy_slug")?,
            updated_at: read_timestamp(row, "copy_updated_at")?,
            base: read(row, "base")?,
        }),
    };
    Ok(Outline {
        entry: Values {
            id: read_id(row, "id")?,
            values: columns.map(value).collect::<Result<_>>()?,
        },
        copy,
    })
}
