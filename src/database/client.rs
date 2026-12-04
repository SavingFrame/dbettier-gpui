use std::collections::HashMap;

use futures::TryFutureExt;
use serde_json::error::Category::Data;

use crate::database::{result::QueryOutput, target::TableTarget};

use super::{
    backends::PostgresClient,
    catalog::{DatabaseSchema, DatabaseTable},
    profile::{DatabaseBackend, DatabaseConnectionProfile},
};

#[derive(Debug, thiserror::Error)]
pub enum DatabaseError {
    #[error("failed to connect to database: {0}")]
    Connect(#[source] sqlx::Error),

    #[error("failed to list database schemas: {0}")]
    ListSchemas(#[source] sqlx::Error),

    #[error("failed to list tables in schema {schema_name}: {source}")]
    ListTables {
        schema_name: String,
        #[source]
        source: sqlx::Error,
    },

    #[error("failed to execute query: {0}")]
    ExecuteQuery(#[source] sqlx::Error),

    #[error("table has no primary key, can't update it")]
    NoPrimaryKeys,
}

#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct ConnectionParameters {
    pub(crate) host: String,
    pub(crate) port: String,
    pub(crate) database: String,
    pub(crate) username: String,
    pub(crate) password: String,
    pub(crate) ssl_mode: String,
}

#[derive(Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) enum ConnectionDetails {
    Parameters(ConnectionParameters),
    Uri(String),
}

#[derive(Clone)]
pub enum DatabaseClient {
    PostgreSql(PostgresClient),
}

impl DatabaseClient {
    pub async fn close(&self) {
        match self {
            DatabaseClient::PostgreSql(database) => database.close().await,
        }
    }

    pub async fn list_schemas(&self) -> Result<Vec<DatabaseSchema>, DatabaseError> {
        match self {
            DatabaseClient::PostgreSql(database) => database
                .query_list_schemas()
                .await
                .map_err(DatabaseError::ListSchemas),
        }
    }

    pub async fn execute_query(&self, query: String) -> Result<QueryOutput, DatabaseError> {
        match self {
            DatabaseClient::PostgreSql(database) => database
                .execute_query(query)
                .await
                .map_err(DatabaseError::ExecuteQuery),
        }
    }

    pub async fn apply_table_edits(
        &self,
        query_output: QueryOutput,
        table: DatabaseTable,
        target: TableTarget,
    ) -> Result<Vec<QueryOutput>, DatabaseError> {
        let mut changed_rows = query_output
            .rows
            .iter()
            .filter(|v| v.iter().any(|cell| cell.has_new_value()))
            .peekable();
        let mut outputs = Vec::new();
        if changed_rows.peek().is_none() {
            outputs.push(query_output);
            return Ok(outputs);
        };
        let driver_client = match self {
            DatabaseClient::PostgreSql(driver_client) => driver_client,
        };
        let mut transaction = driver_client
            .start_transaction()
            .await
            .map_err(DatabaseError::ExecuteQuery)?;

        let Some(primary_keys) = table.primary_keys() else {
            return Err(DatabaseError::NoPrimaryKeys);
        };
        let Some(primary_key_indexes) = primary_keys
            .key_columns
            .iter()
            .map(|key_name| {
                query_output
                    .columns
                    .iter()
                    .position(|column| column.name.as_str() == key_name.as_str())
            })
            .collect::<Option<Vec<usize>>>()
        else {
            return Err(DatabaseError::NoPrimaryKeys);
        };

        for row in changed_rows {
            let mut set = HashMap::new();
            for (column, cell) in query_output.columns.iter().zip(row.iter()) {
                if let Some(new_value) = &cell.new_value {
                    set.insert(column.name.as_str().to_string(), new_value);
                }
            }
            let mut where_ = HashMap::new();
            for (key_name, &key_ix) in primary_keys.key_columns.iter().zip(&primary_key_indexes) {
                let cell = row.get(key_ix).ok_or(DatabaseError::NoPrimaryKeys)?;
                where_.insert(key_name.as_str(), &cell.value);
            }

            match driver_client
                .update(target.clone(), where_, set, &mut transaction)
                .await
            {
                Ok(output) => outputs.push(output),
                Err(error) => return Err(DatabaseError::ExecuteQuery(error)),
            }
        }
        transaction
            .commit()
            .await
            .map_err(DatabaseError::ExecuteQuery)?;
        Ok(outputs)
    }

    pub async fn list_tables(
        &self,
        schema_name: &str,
    ) -> Result<Vec<DatabaseTable>, DatabaseError> {
        match self {
            DatabaseClient::PostgreSql(database) => database
                .query_list_tables(schema_name)
                .await
                .map_err(|source| DatabaseError::ListTables {
                    schema_name: schema_name.to_string(),
                    source,
                }),
        }
    }

    pub async fn from_connection_profile(
        profile: DatabaseConnectionProfile,
    ) -> Result<Self, DatabaseError> {
        match profile.backend {
            DatabaseBackend::PostgreSql => {
                PostgresClient::new(ConnectionDetails::Parameters(profile.fields))
                    .await
                    .map(DatabaseClient::PostgreSql)
                    .map_err(DatabaseError::Connect)
            }
        }
    }

    pub async fn test_connection(
        connection_details: ConnectionDetails,
        backend: DatabaseBackend,
    ) -> Result<String, DatabaseError> {
        match backend {
            DatabaseBackend::PostgreSql => PostgresClient::test_connection(connection_details)
                .await
                .map_err(DatabaseError::Connect),
        }
    }
}
