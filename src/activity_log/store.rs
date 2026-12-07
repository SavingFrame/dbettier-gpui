use gpui::{App, Context, Entity, EventEmitter, Global};

use crate::activity_log::log::ActivityLogEntry;

struct GlobalActivityLogStore(Entity<ActivityLogStore>);

impl Global for GlobalActivityLogStore {}

pub(crate) struct ActivityLogEntryAdded;
pub struct ActivityLogStore {
    pub(crate) entries: Vec<ActivityLogEntry>,
}

impl EventEmitter<ActivityLogEntryAdded> for ActivityLogStore {}

impl ActivityLogStore {
    pub(crate) fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub(crate) fn set_global(entity: Entity<Self>, cx: &mut App) {
        cx.set_global(GlobalActivityLogStore(entity));
    }

    pub(crate) fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalActivityLogStore>().0.clone()
    }

    pub(crate) fn push(&mut self, entry: ActivityLogEntry, cx: &mut Context<Self>) {
        self.entries.push(entry);
        cx.emit(ActivityLogEntryAdded);
    }
}
