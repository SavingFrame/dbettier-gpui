use std::{fmt, time::Duration};

use sqlx::types::BigDecimal;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum CellValue {
    Null,
    Boolean(bool),
    Integer(i64),
    #[allow(unused)]
    UnsignedInteger(u64),
    Float(f64),
    BigDecimal(BigDecimal),
    // Preserve exact decimal precision rather than converting to floating point.
    #[allow(unused)]
    Decimal(String),
    Uuid(uuid::Uuid),
    Text(String),
    Bytes(Vec<u8>),
    // Preserve database precision and timezone information in temporal values.
    Date(String),
    #[allow(unused)]
    Time(String),
    Timestamp(String),
    Json(serde_json::Value),
    TextArray(Vec<String>),
}

impl fmt::Display for CellValue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Null => formatter.write_str("NULL"),
            Self::Boolean(value) => write!(formatter, "{value}"),
            Self::Integer(value) => write!(formatter, "{value}"),
            Self::UnsignedInteger(value) => write!(formatter, "{value}"),
            Self::Float(value) => write!(formatter, "{value}"),
            Self::Uuid(value) => write!(formatter, "{value}"),
            Self::BigDecimal(value) => write!(formatter, "{value}"),
            Self::Decimal(value)
            | Self::Text(value)
            | Self::Date(value)
            | Self::Time(value)
            | Self::Timestamp(value) => formatter.write_str(value),

            Self::TextArray(value) => {
                let comma_separated = value.join(", ");
                let _ = write!(formatter, "[{comma_separated}]");
                Ok(())
            }
            Self::Bytes(bytes) => {
                formatter.write_str("\\x")?;
                for byte in bytes {
                    write!(formatter, "{byte:02x}")?;
                }
                Ok(())
            }
            Self::Json(value) => write!(formatter, "{value}"),
        }
    }
}

#[derive(Clone)]
pub(crate) enum CellEdit {
    Text(String),
    #[allow(unused)]
    SetNull,
}

impl CellEdit {
    pub fn display_text(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::SetNull => "NULL".to_owned(),
        }
    }
}

#[derive(Clone)]
pub(crate) struct Cell {
    pub(crate) value: CellValue,
    pub(crate) new_value: Option<CellEdit>,
}

impl Cell {
    pub(crate) fn display_text(&self) -> String {
        match &self.new_value {
            Some(CellEdit::Text(text)) => text.to_string(),
            Some(CellEdit::SetNull) => "NULL".to_string(),
            None => self.value.to_string(),
        }
    }

    pub(crate) fn has_new_value(&self) -> bool {
        self.new_value.is_some()
    }
}

#[derive(Clone)]
pub(crate) struct ResultColumn {
    pub(crate) name: String,
    pub(crate) column_type: String,
}

#[derive(Clone)]
pub(crate) struct QueryOutput {
    pub(crate) columns: Vec<ResultColumn>,
    pub(crate) rows: Vec<Vec<Cell>>,
    pub(crate) rows_affected: u64,
    pub(crate) elapsed: Duration,
}

impl QueryOutput {
    pub fn modified_rows(&self) -> impl Iterator<Item = &[Cell]> {
        self.rows
            .iter()
            .filter(|row| row.iter().any(|cell| cell.has_new_value()))
            .map(Vec::as_slice)
    }
}

#[derive(Clone)]
pub(crate) struct ExecutedStatement {
    pub(crate) sql: String,
    pub(crate) output: QueryOutput,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_display_without_losing_text_precision() {
        let cases = [
            (CellValue::Null, "NULL"),
            (CellValue::Boolean(true), "true"),
            (CellValue::Integer(-42), "-42"),
            (CellValue::UnsignedInteger(u64::MAX), "18446744073709551615"),
            (CellValue::Float(1.5), "1.5"),
            (CellValue::Decimal("123.4500".to_owned()), "123.4500"),
            (CellValue::Text(String::new()), ""),
            (CellValue::Bytes(vec![0, 15, 255]), "\\x000fff"),
            (CellValue::Bytes(Vec::new()), "\\x"),
            (CellValue::Date("2026-01-01".to_owned()), "2026-01-01"),
            (CellValue::Time("12:30:00".to_owned()), "12:30:00"),
            (
                CellValue::Timestamp("2026-01-01T12:30:00+02:00".to_owned()),
                "2026-01-01T12:30:00+02:00",
            ),
            (CellValue::Json(serde_json::json!({"id": 1})), "{\"id\":1}"),
        ];

        for (value, expected) in cases {
            assert_eq!(value.to_string(), expected);
        }
    }
}
