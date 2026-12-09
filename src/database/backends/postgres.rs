use futures::TryStreamExt;
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use sqlx::{
    Column, Connection, Either, Executor, PgPool, Postgres, QueryBuilder, Row, TypeInfo, ValueRef,
    postgres::{PgConnection, PgPoolOptions, PgRow},
    types::chrono::{DateTime, NaiveDate, NaiveDateTime, Utc},
};

use crate::database::{
    ConstraintType, DatabaseSchema, DatabaseTable, LoadState, TableColumn, TableConstraint,
    TableIndex,
    client::{ConnectionDetails, RowEdit, RowInsert},
    result::{Cell, CellEdit, CellValue, ExecutedStatement, QueryOutput, ResultColumn},
    target::TableTarget,
};

#[derive(Clone)]
pub struct PostgresClient {
    pool: PgPool,
}

impl PostgresClient {
    pub async fn query_list_schemas(&self) -> Result<Vec<DatabaseSchema>, sqlx::Error> {
        let rows = sqlx::query("SELECT schema_name FROM information_schema.schemata")
            .fetch_all(&self.pool)
            .await?;
        rows.into_iter()
            .map(|row| {
                Ok(DatabaseSchema {
                    name: row.try_get(0)?,
                    tables: LoadState::NotLoaded,
                })
            })
            .collect()
    }

    pub async fn query_list_tables(
        &self,
        schema_name: &str,
    ) -> Result<Vec<DatabaseTable>, sqlx::Error> {
        let rows =
            sqlx::query("SELECT table_name FROM information_schema.tables WHERE table_schema = $1 ORDER BY table_name")
                .bind(schema_name)
                .fetch_all(&self.pool)
                .await?;
        let mut tables: Vec<DatabaseTable> = rows
            .into_iter()
            .map(|row| {
                Ok(DatabaseTable {
                    name: row.try_get(0)?,
                    columns: Vec::new(),
                    constraints: Vec::new(),
                    indexes: Vec::new(),
                })
            })
            .collect::<Result<_, sqlx::Error>>()?;

        self.load_columns_for_tables(schema_name, &mut tables)
            .await?;
        self.load_constraints_for_tables(schema_name, &mut tables)
            .await?;
        self.load_indexes_for_tables(schema_name, &mut tables)
            .await?;
        Ok(tables)
    }

    async fn load_columns_for_tables(
        &self,
        schema_name: &str,
        tables: &mut [DatabaseTable],
    ) -> Result<(), sqlx::Error> {
        let rows = sqlx::query("SELECT table_name, column_name, column_default, is_nullable, data_type, character_maximum_length, is_identity
        FROM information_schema.columns
        WHERE table_schema = $1
        order by ordinal_position").bind(schema_name).fetch_all(&self.pool).await?;
        let mut columns_by_table: HashMap<String, Vec<TableColumn>> = HashMap::new();

        for row in rows {
            let table_name: String = row.try_get("table_name")?;

            let raw_is_identity: String = row.try_get("is_identity")?;
            let column_default: Option<String> = row.try_get("column_default")?;

            let is_auto_increment = raw_is_identity == "YES"
                || column_default
                    .as_deref()
                    .is_some_and(|default| default.starts_with("nextval("));

            let table_column = TableColumn {
                name: row.try_get("column_name")?,
                default: column_default,
                is_nullable: row.try_get::<String, _>("is_nullable")? == "YES",
                data_type: row.try_get("data_type")?,
                character_maximum_length: row
                    .try_get::<Option<i32>, _>("character_maximum_length")?
                    .map(|value| value as u32),
                is_auto_increment,
            };
            columns_by_table
                .entry(table_name)
                .or_default()
                .push(table_column);
        }
        for table in tables {
            table.columns = columns_by_table.remove(&table.name).unwrap_or_default();
        }
        Ok(())
    }

    async fn load_constraints_for_tables(
        &self,
        schema_name: &str,
        tables: &mut [DatabaseTable],
    ) -> Result<(), sqlx::Error> {
        let rows = sqlx::query(
            "SELECT constraint_name, table_name, constraint_type, is_deferrable, nulls_distinct,
       ARRAY(
       SELECT kcu.column_name::text
       FROM information_schema.key_column_usage AS kcu
       WHERE kcu.constraint_catalog = tc.constraint_catalog
         AND kcu.constraint_schema = tc.constraint_schema
         AND kcu.constraint_name = tc.constraint_name
         AND kcu.table_catalog = tc.table_catalog
         AND kcu.table_schema = tc.table_schema
         AND kcu.table_name = tc.table_name
       ORDER BY kcu.ordinal_position
        ) AS key_columns
        FROM information_schema.table_constraints AS tc
        WHERE table_schema = $1;",
        )
        .bind(schema_name)
        .fetch_all(&self.pool)
        .await?;
        let mut constraints_by_table: HashMap<String, Vec<TableConstraint>> = HashMap::new();

        for row in rows {
            let table_name: String = row.try_get("table_name")?;

            let table_constraint = TableConstraint {
                name: row.try_get("constraint_name")?,
                constraint_type: ConstraintType::from_str(row.try_get("constraint_type")?),
                is_deferrable: row.try_get::<String, _>("is_deferrable")? == "YES",
                nulls_distinct: row
                    .try_get::<Option<String>, _>("nulls_distinct")?
                    .map(|v| v == "YES"),
                key_columns: row.try_get::<Vec<String>, _>("key_columns")?,
            };
            constraints_by_table
                .entry(table_name)
                .or_default()
                .push(table_constraint);
        }
        for table in tables {
            table.constraints = constraints_by_table.remove(&table.name).unwrap_or_default();
        }
        Ok(())
    }

    async fn load_indexes_for_tables(
        &self,
        schema_name: &str,
        tables: &mut [DatabaseTable],
    ) -> Result<(), sqlx::Error> {
        let rows = sqlx::query(
            "SELECT table_class.relname AS table_name,
                    index_class.relname AS index_name,
                    index_metadata.indisunique AS is_unique,
                    index_metadata.indisprimary AS is_primary,
                    pg_get_indexdef(index_metadata.indexrelid) AS definition
             FROM pg_catalog.pg_index AS index_metadata
             JOIN pg_catalog.pg_class AS table_class
               ON table_class.oid = index_metadata.indrelid
             JOIN pg_catalog.pg_class AS index_class
               ON index_class.oid = index_metadata.indexrelid
             JOIN pg_catalog.pg_namespace AS namespace
               ON namespace.oid = table_class.relnamespace
             WHERE namespace.nspname = $1
             ORDER BY table_class.relname, index_class.relname",
        )
        .bind(schema_name)
        .fetch_all(&self.pool)
        .await?;
        let mut indexes_by_table: HashMap<String, Vec<TableIndex>> = HashMap::new();

        for row in rows {
            let table_name: String = row.try_get("table_name")?;
            indexes_by_table
                .entry(table_name)
                .or_default()
                .push(TableIndex {
                    name: row.try_get("index_name")?,
                    definition: row.try_get("definition")?,
                    is_unique: row.try_get("is_unique")?,
                    is_primary: row.try_get("is_primary")?,
                });
        }

        for table in tables {
            table.indexes = indexes_by_table.remove(&table.name).unwrap_or_default();
        }
        Ok(())
    }

    pub async fn execute_query(&self, query: String) -> Result<ExecutedStatement, sqlx::Error> {
        let mut connection = self.pool.acquire().await?;
        self.execute_on(&mut connection, sqlx::raw_sql(sqlx::AssertSqlSafe(query)))
            .await
    }

    pub(crate) async fn start_transaction(
        &self,
    ) -> Result<sqlx::Transaction<'static, sqlx::Postgres>, sqlx::Error> {
        self.pool.begin().await
    }

    pub async fn insert(
        &self,
        target: TableTarget,
        insert: RowInsert,
        transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    ) -> Result<ExecutedStatement, sqlx::Error> {
        let table_name = target.table_name.clone();
        let schema_name = target.schema_name.clone();
        let from_clause = format!("\"{schema_name}\".\"{table_name}\"",);
        let mut query_builder: QueryBuilder<Postgres> = QueryBuilder::new("INSERT INTO ");
        query_builder.push(format!("{from_clause} ("));
        let mut columns = query_builder.separated(", ");
        for (column, _) in insert.columns.clone() {
            columns.push(column);
        }
        query_builder.push(") VALUES (");
        let mut values = query_builder.separated(", ");
        for (value, (_, column_type)) in insert.changes.iter().zip(insert.columns) {
            match value {
                Some(CellEdit::Text(value)) => {
                    values
                        .push_bind(value.as_str())
                        .push_unseparated(format!("::{column_type}"));
                }
                Some(CellEdit::SetNull) => {
                    values.push("NULL");
                }
                None => {
                    values.push("DEFAULT");
                }
            };
        }
        query_builder.push(")");
        self.execute_on(&mut *transaction, query_builder.build())
            .await
    }

    pub async fn update(
        &self,
        target: TableTarget,
        edit: RowEdit,
        transaction: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    ) -> Result<ExecutedStatement, sqlx::Error> {
        let table_name = target.table_name.clone();
        let schema_name = target.schema_name.clone();
        let from_clause = format!("\"{schema_name}\".\"{table_name}\"",);
        let mut query_builder: QueryBuilder<Postgres> = QueryBuilder::new("UPDATE ");
        query_builder.push(from_clause);
        query_builder.push(" SET ");
        let mut assignments = query_builder.separated(", ");
        for (column, column_type, value) in edit.changes {
            match value {
                CellEdit::Text(value) => {
                    assignments
                        .push(format!("{column} = "))
                        .push_bind_unseparated(value.as_str())
                        .push_unseparated(format!("::{column_type}"));
                }
                CellEdit::SetNull => {
                    assignments.push(format!("{column} = NULL"));
                }
            }
        }

        query_builder.push(" WHERE ");

        let mut where_clause = query_builder.separated(" AND ");
        for (column, column_type, value) in edit.original_primary_key {
            where_clause
                .push(format!("{column} = "))
                .push_bind_unseparated(value.to_string())
                .push_unseparated(format!("::{column_type}"));
        }
        self.execute_on(&mut *transaction, query_builder.build())
            .await
    }

    async fn execute_on<'query>(
        &self,
        connection: &mut sqlx::PgConnection,
        mut query: impl sqlx::Execute<'query, Postgres> + 'query,
    ) -> Result<ExecutedStatement, sqlx::Error> {
        let started = Instant::now();

        // let sql = sqlx::AssertSqlSafe(query).into_sql_str();
        let arguments = query.take_arguments().map_err(sqlx::Error::Encode)?;
        let sql = query.sql();
        let mut stream = (&mut *connection).fetch_many((sql.clone(), arguments));
        println!("sql {}", sql.as_str());
        let mut columns = None;

        let mut rows = Vec::new();
        let mut rows_affected = 0;

        while let Some(result) = stream.try_next().await? {
            match result {
                Either::Left(result) => rows_affected += result.rows_affected(),
                Either::Right(row) => {
                    columns.get_or_insert_with(|| {
                        row.columns()
                            .iter()
                            .map(|column| ResultColumn {
                                name: column.name().to_owned(),
                                column_type: column.type_info().name().to_owned(),
                            })
                            .collect()
                    });
                    rows.push(decode_row(row)?);
                }
            }
        }
        drop(stream);
        let columns = match columns {
            Some(columns) => columns,
            None => {
                let description = connection.describe(sql.clone()).await?;
                description
                    .columns()
                    .iter()
                    .map(|column| ResultColumn {
                        name: column.name().to_owned(),
                        column_type: column.type_info().name().to_owned(),
                    })
                    .collect()
            }
        };
        Ok(ExecutedStatement {
            sql: sql.as_str().to_string(),
            output: QueryOutput {
                rows,
                rows_affected,
                columns,
                elapsed: started.elapsed(),
            },
        })
    }

    pub async fn new(connection_details: ConnectionDetails) -> Result<Self, sqlx::Error> {
        let pool = PgPoolOptions::new()
            .acquire_timeout(Duration::new(5, 0))
            .connect(&Self::details_to_uri(connection_details))
            .await?;
        Ok(Self { pool })
    }

    pub async fn close(&self) {
        self.pool.close().await;
    }

    pub(crate) fn details_to_uri(connection_details: ConnectionDetails) -> String {
        match connection_details {
            ConnectionDetails::Parameters(params) => {
                let mut uri = format!("postgresql://{}", params.username);
                if !params.password.is_empty() {
                    uri.push_str(&format!(":{}", params.password));
                };
                uri.push_str(&format!(
                    "@{}:{}/{}",
                    params.host, params.port, params.database
                ));
                uri
            }
            ConnectionDetails::Uri(uri) => uri,
        }
    }

    pub async fn test_connection(
        connection_details: ConnectionDetails,
    ) -> Result<String, sqlx::Error> {
        let connection_uri = Self::details_to_uri(connection_details);
        let mut conn = PgConnection::connect(&connection_uri).await?;
        let row = sqlx::query("SELECT version();")
            .fetch_one(&mut conn)
            .await?;
        row.try_get(0)
    }
}
fn decode_cell(row: &PgRow, index: usize) -> Result<Cell, sqlx::Error> {
    let value = row.try_get_raw(index)?;

    if value.is_null() {
        return Ok(Cell {
            value: CellValue::Null,
            new_value: None,
        });
    }

    let cell = match value.type_info().name() {
        "BOOL" => CellValue::Boolean(row.try_get(index)?),
        "INT2" => CellValue::Integer(i64::from(row.try_get::<i16, _>(index)?)),
        "INT4" => CellValue::Integer(i64::from(row.try_get::<i32, _>(index)?)),
        "INT8" => CellValue::Integer(row.try_get(index)?),
        "FLOAT4" => CellValue::Float(f64::from(row.try_get::<f32, _>(index)?)),
        "FLOAT8" => CellValue::Float(row.try_get(index)?),
        "NUMERIC" => CellValue::BigDecimal(row.try_get(index)?),
        "TEXT" | "VARCHAR" | "BPCHAR" | "NAME" => CellValue::Text(row.try_get(index)?),
        "TEXT[]" => CellValue::TextArray(row.try_get(index)?),
        "BYTEA" => CellValue::Bytes(row.try_get(index)?),
        "UUID" => CellValue::Uuid(row.try_get::<uuid::Uuid, _>(index)?),
        "JSONB" | "JSON" => CellValue::Json(row.try_get(index)?),
        "TIMESTAMPTZ" => {
            let timestamp = row.try_get::<DateTime<Utc>, _>(index)?;
            CellValue::Timestamp(timestamp.to_string())
        }
        "TIMESTAMP" => {
            let timestamp = row.try_get::<NaiveDateTime, _>(index)?;
            CellValue::Timestamp(timestamp.to_string())
        }
        "DATE" => {
            let date = row.try_get::<NaiveDate, _>(index)?;
            CellValue::Date(date.to_string())
        }
        type_name => {
            return Err(sqlx::Error::Decode(
                std::io::Error::new(
                    std::io::ErrorKind::Unsupported,
                    format!("Unsupported PostgreSQL type: {type_name}"),
                )
                .into(),
            ));
        }
    };

    Ok(Cell {
        value: cell,
        new_value: None,
    })
}

fn decode_row(row: PgRow) -> Result<Vec<Cell>, sqlx::Error> {
    (0..row.len())
        .map(|index| decode_cell(&row, index))
        .collect()
}
