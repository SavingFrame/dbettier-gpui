use gpui::{
    App, Context, Entity, EventEmitter, Global, SharedString,
    component::{ActiveTheme, Rope, highlighter::SyntaxHighlighter},
};

use crate::{
    activity_log::{
        LogValue,
        log::{ActivityLogEntry, SqlLog},
    },
    database::result::QueryOutput,
};

struct GlobalActivityLogStore(Entity<ActivityLogStore>);

impl Global for GlobalActivityLogStore {}

pub(crate) struct ActivityLogEntryAdded;
pub struct ActivityLogStore {
    pub(crate) entries: Vec<ActivityLogEntry>,
    highlighter: SyntaxHighlighter,
}

impl EventEmitter<ActivityLogEntryAdded> for ActivityLogStore {}

impl ActivityLogStore {
    pub(crate) fn new() -> Self {
        Self {
            entries: Vec::new(),
            highlighter: SyntaxHighlighter::new("sql"),
        }
    }

    pub(crate) fn set_global(entity: Entity<Self>, cx: &mut App) {
        cx.set_global(GlobalActivityLogStore(entity));
    }

    pub(crate) fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalActivityLogStore>().0.clone()
    }

    #[allow(dead_code)]
    pub(crate) fn push(&mut self, entry: ActivityLogEntry, cx: &mut Context<Self>) {
        self.entries.push(entry);
        cx.emit(ActivityLogEntryAdded);
    }

    pub(crate) fn push_sql(
        &mut self,
        sql: SharedString,
        query_output: Option<&QueryOutput>,
        cx: &mut Context<Self>,
    ) {
        let rope = Rope::from_str(&sql);
        let theme = cx.theme().highlight_theme.clone();

        self.highlighter.update(None, &rope, None);
        let range = 0..sql.len();
        let styles = self.highlighter.styles(&range, &*theme);
        let text = match query_output {
            Some(query_output) => SharedString::new(format!(
                "{} - executed in {}s, {} rows affected",
                sql,
                query_output.elapsed.as_secs_f64(),
                query_output.rows_affected.clone(),
            )),
            None => sql,
        };

        self.entries
            .push(ActivityLogEntry::new(LogValue::Query(SqlLog {
                sql: SharedString::new(text),
                highlighter: styles,
            })));
        cx.emit(ActivityLogEntryAdded);
    }
}
