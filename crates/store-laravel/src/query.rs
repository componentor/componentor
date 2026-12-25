//! The core's [`Query`] as a Laravel query.

use componentor_core::record::{ColumnType, Scalar};
use componentor_core::{Comparison, Cursor, Filter, Id, Kind, Query, SortKey, Target};
use laravel::db::{self, AssertSqlSafe, Builder, Condition, Connection, Driver, Expr, col};

use crate::convert::{uuid, value};

/// The query for one page plus one row. `query` must be [valid](Query::validate).
pub(crate) fn build(connection: &Connection, query: &Query) -> laravel::Result<Builder> {
    let mut builder = matching(connection, query)?;
    let order = query.full_order();
    if let Some(cursor) = &query.after {
        builder = builder.filter(after(query.kind, &order, cursor)?);
    }
    for key in &order {
        let column = col(&key.column);
        builder = builder.order_by(if key.descending { column.desc() } else { column.asc() });
    }
    Ok(builder.limit(u64::from(query.limit) + 1))
}

/// The rows that meet the conditions, in no order and without an end.
pub(crate) fn matching(connection: &Connection, query: &Query) -> laravel::Result<Builder> {
    let mut builder = connection.table(query.kind.table());
    for filter in &query.filters {
        builder = builder.filter(condition(connection, query.kind, filter)?);
    }
    Ok(builder)
}

fn target(kind: Kind, target: &Target) -> (Expr, ColumnType) {
    match target {
        Target::Column(name) => (col(name), column_type(kind, name)),
        // The core allows only lowercase letters, digits and underscores in a field name.
        Target::Field(name) => (col(format!("fields->{name}")), ColumnType::Json),
    }
}

fn column_type(kind: Kind, name: &str) -> ColumnType {
    kind.column(name).map_or(ColumnType::Text, |column| column.ty)
}

fn condition(connection: &Connection, kind: Kind, filter: &Filter) -> laravel::Result<Condition> {
    Ok(match filter {
        Filter::Compare {
            target: on,
            comparison,
            value: with,
        } => {
            let (expr, ty) = target(kind, on);
            compare(expr, *comparison, with, ty)?
        }
        Filter::In { target: on, values } => {
            let (expr, ty) = target(kind, on);
            let conditions = values
                .iter()
                .map(|with| compare(expr.clone(), Comparison::Eq, with, ty))
                .collect::<laravel::Result<Vec<_>>>()?;
            db::any(conditions)
        }
        Filter::IsNull(on) => target(kind, on).0.is_null(),
        Filter::IsNotNull(on) => target(kind, on).0.is_not_null(),
        Filter::HasTerm(terms) => {
            let terms: Vec<Expr> = terms.iter().map(|id| term(connection, *id)).collect();
            let having = connection
                .table(Kind::TermRelationship.table())
                .filter(col("object_kind").eq(kind.as_str()))
                .filter(col("term_id").is_in(terms))
                .select(["object_id"]);
            col("id").is_in(having)
        }
        Filter::MayContain { column, text } => {
            let is_json = column_type(kind, column) == ColumnType::Json;
            let pattern = pattern(text, is_json);
            // A column's name comes from the core, and has only letters and underscores.
            let column = match connection.driver() {
                Driver::Postgres if is_json => format!("lower({column}::text)"),
                _ => format!("lower({column})"),
            };
            let column = AssertSqlSafe(column);
            Expr::from(db::raw!(column)).like(pattern)
        }
        Filter::HasDraft(filter) => {
            let mut drafts = connection.table(Kind::Draft.table());
            if let Some(filter) = filter {
                drafts = drafts.filter(condition(connection, Kind::Draft, filter)?);
            }
            col("id").is_in(drafts.select(["id"]))
        }
        Filter::Any(filters) => {
            let conditions = filters.iter().map(|filter| condition(connection, kind, filter));
            db::any(conditions.collect::<laravel::Result<Vec<_>>>()?)
        }
    })
}

/// What `LIKE` finds `text` with, and more.
///
/// `lower` changes A to Z on every database, and some change more. So any other character stands for whichever one
/// there is, also what `LIKE` gives a meaning. In JSON, some have another character in front.
fn pattern(text: &str, is_json: bool) -> String {
    let mut pattern = String::from("%");
    for character in text.chars() {
        match character {
            '"' | '\\' if is_json => pattern.push('%'),
            character if is_json && character.is_control() => pattern.push('%'),
            '%' | '_' | '\\' => pattern.push('_'),
            // The only letter that can become two.
            'İ' => pattern.push('%'),
            character if character.is_ascii() => pattern.push(character.to_ascii_lowercase()),
            _ => pattern.push('_'),
        }
    }
    pattern.push('%');
    pattern
}

/// PostgreSQL makes one plan for a prepared statement, whatever its values. A term with three posts and
/// one with most of the site's need different ones, so there the term is part of the SQL. An id is only
/// hexadecimal digits and hyphens.
fn term(connection: &Connection, id: Id) -> Expr {
    match connection.driver() {
        Driver::Postgres => db::raw!(AssertSqlSafe(format!("'{}'::uuid", uuid(id)))).into(),
        _ => {
            let id = uuid(id);
            db::raw!("{id}").into()
        }
    }
}

fn compare(expr: Expr, comparison: Comparison, with: &Scalar, ty: ColumnType) -> laravel::Result<Condition> {
    let with = value(with, ty)?;
    Ok(match comparison {
        Comparison::Eq => expr.eq(with),
        Comparison::Ne => expr.ne(with),
        Comparison::Lt => expr.lt(with),
        Comparison::Le => expr.le(with),
        Comparison::Gt => expr.gt(with),
        Comparison::Ge => expr.ge(with),
    })
}

/// The rows after `cursor`: past it on the first key, or level on that and past it on the next,
/// and so on. The keys may have different directions, so a row comparison wouldn't do.
fn after(kind: Kind, order: &[SortKey], cursor: &Cursor) -> laravel::Result<Condition> {
    let keys: Vec<_> = order.iter().zip(&cursor.0).collect();
    let mut past = Vec::with_capacity(keys.len());
    for (index, (key, with)) in keys.iter().enumerate() {
        let comparison = if key.descending { Comparison::Lt } else { Comparison::Gt };
        let ty = |key: &SortKey| column_type(kind, &key.column);
        let mut condition = compare(col(&key.column), comparison, with, ty(key))?;
        for (level, with) in &keys[..index] {
            condition &= compare(col(&level.column), Comparison::Eq, with, ty(level))?;
        }
        past.push(condition);
    }
    Ok(db::any(past))
}

#[cfg(test)]
mod tests {
    use super::pattern;

    #[test]
    fn a_pattern_finds_at_least_what_was_asked_for() {
        assert_eq!(pattern("Rye 14", false), "%rye 14%");
        assert_eq!(pattern("Blåbær", false), "%bl_b_r%");
        assert_eq!(pattern(r"100% a_b\c", false), "%100_ a_b_c%");
        assert_eq!(pattern(r#"a\b "c""#, true), "%a%b %c%%");
        assert_eq!(pattern("a\tb", true), "%a%b%");
        assert_eq!(pattern("İs", true), "%%s%");
    }
}
