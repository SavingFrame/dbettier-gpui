use std::collections::HashMap;

use crate::{
    database::{
        DatabaseTable,
        client::{RowEdit, RowInsert},
        result::{CellEdit, ExecutedStatement, QueryOutput},
        target::TableTarget,
    },
    runtime,
};
use gpui::{Context, EventEmitter, Task};

use super::{
    catalog::{DatabaseSchema, LoadState},
    client::DatabaseClient,
    profile::DatabaseConnectionProfile,
};

pub(crate) struct DatabaseSession {
    state: DatabaseSessionState,
    connection_task: Option<Task<()>>,
    table_tasks: HashMap<String, Task<()>>,
}

pub(crate) enum DatabaseSessionState {
    Disconnected,
    Connecting,
    Connected {
        connection: DatabaseClient,
        schemas: LoadState<Vec<DatabaseSchema>>,
    },
    Failed(String),
}

#[derive(Clone)]
pub(crate) enum DatabaseSessionEvent {
    ConnectionFailed {
        profile_id: String,
        profile_name: String,
        error: String,
    },
}

impl EventEmitter<DatabaseSessionEvent> for DatabaseSession {}

impl DatabaseSession {
    pub(crate) fn new(profile: DatabaseConnectionProfile, cx: &mut Context<Self>) -> Self {
        let connection_task = Self::connect(profile, cx);

        Self {
            state: DatabaseSessionState::Connecting,
            connection_task: Some(connection_task),
            table_tasks: HashMap::new(),
        }
    }

    pub(crate) fn state(&self) -> &DatabaseSessionState {
        &self.state
    }

    fn find_table(&self, schema_name: &str, name: &str) -> Option<&DatabaseTable> {
        let DatabaseSessionState::Connected {
            connection: _,
            schemas: schemas_state,
        } = &self.state
        else {
            return None;
        };
        let LoadState::Loaded(schemas) = schemas_state else {
            return None;
        };
        let Some(schema) = schemas
            .iter()
            .find(|schema| schema.name.as_str() == schema_name)
        else {
            return None;
        };
        let LoadState::Loaded(tables) = &schema.tables else {
            return None;
        };

        tables.iter().find(|table| table.name.as_str() == name)
    }

    pub(crate) fn load_tables(&mut self, schema_name: &str, cx: &mut Context<Self>) {
        let DatabaseSessionState::Connected {
            connection,
            schemas: LoadState::Loaded(schemas),
        } = &mut self.state
        else {
            return;
        };
        let Some(schema) = schemas.iter_mut().find(|schema| schema.name == schema_name) else {
            return;
        };
        if matches!(schema.tables, LoadState::Loading | LoadState::Loaded(_)) {
            return;
        }

        schema.tables = LoadState::Loading;
        let connection = connection.clone();
        let schema_name = schema_name.to_owned();
        let task_schema_name = schema_name.clone();
        cx.notify();

        let task = cx.spawn(async move |session, cx| {
            let schema_name_for_query = task_schema_name.clone();
            let result = runtime::spawn_result(cx, "database table loading", async move {
                connection.list_tables(&schema_name_for_query).await
            })
            .await;

            if let Err(error) = session.update(cx, |session, cx| {
                let DatabaseSessionState::Connected {
                    schemas: LoadState::Loaded(schemas),
                    ..
                } = &mut session.state
                else {
                    return;
                };
                let Some(schema) = schemas
                    .iter_mut()
                    .find(|schema| schema.name == task_schema_name)
                else {
                    return;
                };

                schema.tables = LoadState::from_result(result);
                cx.notify();
            }) {
                eprintln!("failed to update database session after loading tables: {error}");
            }
        });
        self.table_tasks.insert(schema_name, task);
    }

    pub(crate) fn connect(profile: DatabaseConnectionProfile, cx: &mut Context<Self>) -> Task<()> {
        let profile_id = profile.uuid.clone();
        let profile_name = profile.name.clone();
        cx.spawn(async move |session, cx| {
            let result = runtime::spawn_result(cx, "database connection", async move {
                let client = DatabaseClient::from_connection_profile(profile).await?;
                let schemas = client.list_schemas().await;
                Ok::<_, super::client::DatabaseError>((client, schemas))
            })
            .await;

            if let Err(error) = session.update(cx, |session, cx| {
                session.state = match result {
                    Ok((connection, schemas)) => DatabaseSessionState::Connected {
                        connection,
                        schemas: LoadState::from_result(schemas),
                    },
                    Err(error) => {
                        cx.emit(DatabaseSessionEvent::ConnectionFailed {
                            profile_id,
                            profile_name,
                            error: error.clone(),
                        });
                        DatabaseSessionState::Failed(error)
                    }
                };
                cx.notify();
            }) {
                eprintln!("failed to update database session after connecting: {error}");
            }
        })
    }

    pub(crate) fn disconnect(&mut self, cx: &mut Context<Self>) {
        self.connection_task = None;
        self.table_tasks.clear();
        let state = std::mem::replace(&mut self.state, DatabaseSessionState::Disconnected);
        cx.notify();

        if let DatabaseSessionState::Connected { connection, .. } = state {
            // Pool shutdown must finish even if the registry releases this session.
            cx.spawn(async move |_, cx| {
                if let Err(error) =
                    runtime::spawn(cx, async move { connection.close().await }).await
                {
                    eprintln!("database disconnection task failed: {error}");
                }
            })
            .detach();
        }
    }

    pub(crate) fn reconnect(&mut self, cx: &mut Context<Self>, profile: DatabaseConnectionProfile) {
        self.disconnect(cx);
        let task = Self::connect(profile, cx);
        self.connection_task = Some(task);
        self.state = DatabaseSessionState::Connecting;
        cx.notify();
    }

    pub(crate) fn execute_query(
        &self,
        cx: &mut Context<Self>,
        query: String,
    ) -> Result<Task<Result<ExecutedStatement, String>>, String> {
        let DatabaseSessionState::Connected { connection, .. } = &self.state else {
            return Err("Cannot execute query: database is not connected".to_owned());
        };
        let connection = connection.clone();
        Ok(runtime::spawn_result(cx, "query execution", async move {
            connection.execute_query(query).await
        }))
    }

    pub(crate) fn apply_table_changes(
        &self,
        cx: &mut Context<Self>,
        query_output: &QueryOutput,
        pending_rows: Vec<Vec<Option<CellEdit>>>, // Create new row
        target: TableTarget,
    ) -> Result<Task<Result<Vec<ExecutedStatement>, String>>, String> {
        let DatabaseSessionState::Connected { connection, .. } = &self.state else {
            eprintln!("Cannot execute query: database is not connected");
            return Err("Cannot execute query: database is not connected".to_owned());
        };

        let connection = connection.clone();
        let edits = self.get_row_edits(query_output, target.clone())?;
        let mut inserts: Vec<RowInsert> = Vec::new();
        let insert_columns: Vec<(String, String)> = query_output
            .columns
            .iter()
            .map(|column| (column.name.clone(), column.column_type.clone()))
            .collect();
        for row in pending_rows {
            let mut changes: Vec<Option<CellEdit>> = Vec::new();
            for cell in row {
                changes.push(cell);
            }
            inserts.push(RowInsert {
                columns: insert_columns.clone(),
                changes,
            })
        }
        eprintln!("inserts {}", inserts.len());
        Ok(runtime::spawn_result(cx, "apply table edits", async move {
            connection.apply_table_changes(target, edits, inserts).await
        }))
    }

    fn get_row_edits(
        &self,
        query_output: &QueryOutput,
        target: TableTarget,
    ) -> Result<Vec<RowEdit>, String> {
        let Some(table) = self.find_table(&target.schema_name, &target.table_name) else {
            eprintln!("Cannot apply table edits: cannot find table");
            return Err("Cannot apply table edits: cannot find table".to_owned());
        };
        let changed_rows = query_output.modified_rows().peekable();

        let table = table.clone();
        let Some(primary_keys) = table.primary_keys() else {
            eprintln!("Cannot apply table edits: table has no primary key");
            return Err("Cannot apply table edits: table has no primary key".to_owned());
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
            eprintln!("Cannot apply table edits: primary key indexes");
            return Err("Cannot apply table edits: primary key indexes".to_owned());
        };

        let mut edits: Vec<RowEdit> = Vec::new();
        for row in changed_rows {
            let mut changes = Vec::new();
            for (column, cell) in query_output.columns.iter().zip(row.iter()) {
                if let Some(new_value) = &cell.new_value {
                    changes.push((
                        column.name.clone(),
                        column.column_type.clone(),
                        new_value.clone(),
                    ));
                }
            }

            let mut original_primary_key = Vec::new();
            for (key_name, &key_ix) in primary_keys.key_columns.iter().zip(&primary_key_indexes) {
                let cell = row
                    .get(key_ix)
                    .ok_or_else(|| format!("Row is missing primary key column {key_name}"))?;
                let column = query_output.columns.get(key_ix).ok_or_else(|| {
                    format!("Result is missing metadata for primary key column {key_name}")
                })?;
                original_primary_key.push((
                    key_name.clone(),
                    column.column_type.clone(),
                    cell.value.clone(),
                ));
            }
            edits.push(RowEdit {
                original_primary_key,
                changes,
            });
        }
        Ok(edits)
    }
}
