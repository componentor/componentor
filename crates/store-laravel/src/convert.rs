//! Between the core's values and the database's.

use componentor_core::record::{Column, ColumnType, Scalar};
use componentor_core::{Id, Kind, Record, Result, Timestamp};
use laravel::db::{Decode, Row, Value, Values};
use laravel::str::Uuid;

use crate::port;

pub(crate) fn uuid(id: Id) -> Uuid {
    Uuid::from_bytes(*id.as_bytes())
}

/// A version or revision number, as the signed integer that every database has.
pub(crate) fn signed(number: u64) -> laravel::Result<i64> {
    Ok(i64::try_from(number)?)
}

pub(crate) fn timestamp(at: Timestamp) -> laravel::Result<laravel::time::Timestamp> {
    Ok(laravel::time::Timestamp::from_millisecond(at.unix_millis())?)
}

pub(crate) fn value(scalar: &Scalar, ty: ColumnType) -> laravel::Result<Value<'static>> {
    Ok(match scalar {
        Scalar::Null => match ty {
            ColumnType::Id => Value::Uuid(None),
            ColumnType::Text | ColumnType::Language => Value::Text(None),
            ColumnType::Int => Value::BigInteger(None),
            ColumnType::Bool => Value::Boolean(None),
            ColumnType::Timestamp => Value::Timestamp(None),
            ColumnType::Json => Value::Json(None),
        },
        Scalar::Bool(value) => Value::Boolean(Some(*value)),
        Scalar::Int(value) => Value::BigInteger(Some(*value)),
        Scalar::Text(value) => Value::Text(Some(value.clone().into())),
        Scalar::Id(value) => Value::Uuid(Some(uuid(*value))),
        Scalar::Timestamp(value) => Value::Timestamp(Some(timestamp(*value)?)),
        // Spelled out, because `Value` converts from so many types that inference gives up.
        Scalar::Json(value) => <Value<'_> as From<serde_json::Value>>::from(value.clone()),
    })
}

/// Every column of `record`, ready to insert or update.
pub(crate) fn record_values(record: &Record) -> laravel::Result<Values> {
    let mut values = Values::new()
        .set("id", uuid(record.id))
        .set("version", signed(record.version)?)
        .set("clocks", record.clocks_json())
        .set("created_at", timestamp(record.created_at)?)
        .set("updated_at", timestamp(record.updated_at)?);
    for column in record.kind.columns() {
        let scalar = record.get(column.name).unwrap_or(&Scalar::Null);
        values = values.set(column.name, value(scalar, column.ty)?);
    }
    Ok(values)
}

pub(crate) fn read<T: Decode>(row: &Row, column: &str) -> Result<T> {
    row.try_get(column).map_err(port)
}

pub(crate) fn read_id(row: &Row, column: &str) -> Result<Id> {
    Ok(Id::from_bytes(*read::<Uuid>(row, column)?.as_bytes()))
}

pub(crate) fn read_timestamp(row: &Row, column: &str) -> Result<Timestamp> {
    let at: laravel::time::Timestamp = read(row, column)?;
    Ok(Timestamp::from_unix_millis(at.as_millisecond()))
}

pub(crate) fn read_unsigned(row: &Row, column: &str) -> Result<u64> {
    let number: i64 = read(row, column)?;
    u64::try_from(number).map_err(|error| port(error.into()))
}

pub(crate) fn read_record(kind: Kind, row: &Row) -> Result<Record> {
    let mut record = Record::new(kind, read_id(row, "id")?);
    record.version = read_unsigned(row, "version")?;
    record.clocks = Record::clocks_from_json(&read(row, "clocks")?)?;
    record.created_at = read_timestamp(row, "created_at")?;
    record.updated_at = read_timestamp(row, "updated_at")?;
    for column in kind.columns() {
        record.set(column.name, read_scalar(column, row)?);
    }
    Ok(record)
}

pub(crate) fn read_scalar(column: &Column, row: &Row) -> Result<Scalar> {
    let name = column.name;
    let scalar = match column.ty {
        ColumnType::Id => read::<Option<Uuid>>(row, name)?.map(|value| Scalar::Id(Id::from_bytes(*value.as_bytes()))),
        ColumnType::Text | ColumnType::Language => read::<Option<String>>(row, name)?.map(Scalar::Text),
        ColumnType::Int => read::<Option<i64>>(row, name)?.map(Scalar::Int),
        ColumnType::Bool => read::<Option<bool>>(row, name)?.map(Scalar::Bool),
        ColumnType::Timestamp => read::<Option<laravel::time::Timestamp>>(row, name)?
            .map(|at| Scalar::Timestamp(Timestamp::from_unix_millis(at.as_millisecond()))),
        // Not an `Option`: a JSON `null`, such as an option set to null, is a value.
        ColumnType::Json => Some(Scalar::Json(read(row, name)?)),
    };
    Ok(scalar.unwrap_or(Scalar::Null))
}
