use crate::database::{backends::PostgresClient, client::ConnectionParameters};

#[derive(Debug, serde::Serialize, serde::Deserialize, Clone, Copy)]
pub enum DatabaseBackend {
    PostgreSql,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
pub struct DatabaseConnectionProfile {
    pub uuid: String,
    pub name: String,
    pub backend: DatabaseBackend,
    #[serde(flatten)]
    pub fields: ConnectionParameters,
}

impl DatabaseConnectionProfile {
    pub fn generate_uri(&self) -> String {
        match self.backend {
            DatabaseBackend::PostgreSql => PostgresClient::details_to_uri(
                super::client::ConnectionDetails::Parameters(self.fields.clone()),
            ),
        }
    }
}
