//! Where entries were on the site, so that their old addresses lead to them (record 0016).
//!
//! A line is about one place, and not about a whole address. So a page with a thousand others under it takes one line when
//! it moves. Lines are only written with a changeset, while the change log is locked, so nobody else writes any then.

use componentor_core::ports::PlaceLeft;
use componentor_core::query::MAX_LIMIT;
use componentor_core::{ChangeSet, Holder, Id, Kind, LanguageTag, Operation, Place, Record, Result, Scalar, Timestamp};
use laravel::db::{Builder, Connection, Values, col};

use crate::convert::{read, read_id, timestamp, uuid};
use crate::port;

const TABLE: &str = "old_addresses";

pub(crate) async fn left(
    connection: &Connection,
    post_type: &str,
    language: &LanguageTag,
    slugs: &[String],
) -> Result<Vec<PlaceLeft>> {
    let lines = connection
        .table(TABLE)
        .filter(col("type").eq(post_type.to_owned()))
        .filter(col("language").eq(language.as_str().to_owned()))
        .filter(col("slug").is_in(slugs.to_vec()))
        .order_by(col("left_at").desc())
        .order_by(col("id").desc())
        .limit(u64::from(MAX_LIMIT));
    let rows = lines.into_query().select().await.map_err(port)?;
    let read = |row| {
        let parent: Option<laravel::str::Uuid> = read(row, "parent_id")?;
        Ok(PlaceLeft {
            entry: read_id(row, "entry_id")?,
            parent: parent.map(|id| Id::from_bytes(*id.as_bytes())),
            slug: read(row, "slug")?,
            taken: read(row, "taken")?,
        })
    };
    rows.iter().map(read).collect()
}

/// The rows of `table` at a place.
fn at(connection: &Connection, table: &'static str, place: &Place) -> Builder {
    let parent = col("parent_id");
    connection
        .table(table)
        .filter(col("type").eq(place.post_type.clone()))
        .filter(col("language").eq(place.language.as_str().to_owned()))
        .filter(col("slug").eq(place.slug.clone()))
        .filter(match place.parent {
            Some(id) => parent.eq(uuid(id)),
            None => parent.is_null(),
        })
}

async fn insert(
    connection: &Connection,
    (id, entry): (Id, Id),
    place: &Place,
    taken: bool,
    now: Timestamp,
) -> laravel::Result<()> {
    let values = Values::new()
        .set("id", uuid(id))
        .set("entry_id", uuid(entry))
        .set("type", place.post_type.clone())
        .set("language", place.language.as_str().to_owned())
        .set("parent_id", place.parent.map(uuid))
        .set("slug", place.slug.clone())
        .set("taken", taken)
        .set("left_at", timestamp(now)?);
    connection.table(TABLE).insert(values).await?;
    Ok(())
}

async fn take(connection: &Connection, place: &Place) -> laravel::Result<()> {
    let led = at(connection, TABLE, place).filter(col("taken").eq(false));
    led.update(Values::new().set("taken", true)).await?;
    Ok(())
}

/// Do what a changeset says about places, in its transaction.
pub(crate) async fn write(connection: &Connection, changes: &ChangeSet) -> laravel::Result<()> {
    for moved in &changes.moves {
        let Some(left) = &moved.leaves else { continue };
        let place = &left.place;
        let own = at(connection, TABLE, place).filter(col("entry_id").eq(uuid(moved.entry)));
        own.delete().await?;
        let taken = match left.was {
            Holder::Public => {
                take(connection, place).await?;
                false
            }
            Holder::Hidden => at(connection, TABLE, place).exists().await?,
            Holder::Trashed => {
                let others = at(connection, Kind::Post.table(), place).filter(col("id").ne(uuid(moved.entry)));
                at(connection, TABLE, place).exists().await? || others.exists().await?
            }
        };
        insert(connection, (left.id, moved.entry), place, taken, changes.at).await?;
    }
    // Last, so that two entries can change places with each other.
    for place in changes.moves.iter().filter_map(|moved| moved.takes.as_ref()) {
        take(connection, place).await?;
    }
    for write in &changes.writes {
        if (write.operation, write.record.kind) == (Operation::Delete, Kind::Post) {
            forget(connection, &write.record, changes.at).await?;
        }
    }
    Ok(())
}

/// An entry is deleted for good. Nothing leads to it any more. What was under it, and has moved since, still has its old
/// addresses, which go through this one. So its places stay for as long as there is any of those.
async fn forget(connection: &Connection, record: &Record, now: Timestamp) -> laravel::Result<()> {
    let of = |id: Id| connection.table(TABLE).filter(col("entry_id").eq(uuid(id)));
    let under = |id: Id| connection.table(TABLE).filter(col("parent_id").eq(uuid(id)));
    if under(record.id).exists().await? {
        of(record.id).update(Values::new().set("taken", true)).await?;
        let text = |column| match record.get(column) {
            Some(Scalar::Text(text)) => text.clone(),
            _ => String::new(),
        };
        let place = Place {
            post_type: text("type"),
            language: text("language").parse()?,
            parent: match record.get("parent_id") {
                Some(Scalar::Id(id)) => Some(*id),
                _ => None,
            },
            slug: text("slug"),
        };
        if !place.slug.is_empty() {
            insert(connection, (record.id, record.id), &place, true, now).await?;
        }
        return Ok(());
    }
    let mut gone = vec![record.id];
    while let Some(id) = gone.pop() {
        let above = of(id).filter(col("parent_id").is_not_null());
        let mut above: Vec<laravel::str::Uuid> = above.pluck("parent_id").await?;
        above.sort_unstable();
        above.dedup();
        of(id).delete().await?;
        // Those that only stayed for this one.
        for parent in above {
            let parent = Id::from_bytes(*parent.as_bytes());
            let posts = connection.table(Kind::Post.table()).filter(col("id").eq(uuid(parent)));
            if !under(parent).exists().await? && !posts.exists().await? {
                gone.push(parent);
            }
        }
    }
    Ok(())
}
