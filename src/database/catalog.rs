#[derive(Clone, Eq, PartialEq)]
pub enum ConstraintType {
    ForeignKey,
    Unique,
    PrimaryKey,
    Check,
    Other(String),
}

impl ConstraintType {
    pub(super) fn from_str(value: &str) -> Self {
        match value {
            "FOREIGN KEY" => ConstraintType::ForeignKey,
            "UNIQUE" => ConstraintType::Unique,
            "PRIMARY KEY" => ConstraintType::PrimaryKey,
            "CHECK" => ConstraintType::Check,
            other => ConstraintType::Other(other.to_string()),
        }
    }
}

#[derive(Clone)]
pub struct TableColumn {
    pub name: String,
    pub default: Option<String>,
    pub is_nullable: bool,
    pub data_type: String,
    pub character_maximum_length: Option<u32>,
    pub is_auto_increment: bool,
}

#[derive(Clone)]
pub struct TableConstraint {
    pub name: String,
    pub constraint_type: ConstraintType,
    pub is_deferrable: bool,
    pub nulls_distinct: Option<bool>,
    pub key_columns: Vec<String>,
}

#[derive(Clone)]
pub struct TableIndex {
    pub name: String,
    pub definition: String,
    pub is_unique: bool,
    pub is_primary: bool,
}

#[derive(Clone)]
pub struct DatabaseTable {
    pub name: String,
    pub columns: Vec<TableColumn>,
    pub constraints: Vec<TableConstraint>,
    pub indexes: Vec<TableIndex>,
}

impl DatabaseTable {
    pub(crate) fn primary_keys(&self) -> Option<&TableConstraint> {
        self.constraints
            .iter()
            .find(|constraint| constraint.constraint_type == ConstraintType::PrimaryKey)
    }
}

#[derive(Clone)]
pub enum LoadState<T> {
    NotLoaded,
    Loading,
    Loaded(T),
    Failed(String),
}

impl<T> LoadState<T> {
    pub(crate) fn from_result(result: Result<T, impl std::fmt::Display>) -> Self {
        match result {
            Ok(value) => Self::Loaded(value),
            Err(error) => Self::Failed(error.to_string()),
        }
    }
}

#[derive(Clone)]
pub struct DatabaseSchema {
    pub name: String,
    pub tables: LoadState<Vec<DatabaseTable>>,
}
