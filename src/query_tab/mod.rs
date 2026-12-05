mod editor;
mod query;
mod tab;
mod table_view;

use gpui::KeyBinding;
pub(crate) use tab::QueryTab;

gpui::actions!(query_tab, [CancelCellEdit, ApplyTableChanges]);

pub(crate) fn init(cx: &mut gpui::App) {
    cx.bind_keys([
        KeyBinding::new("escape", CancelCellEdit, Some("CellEdit")),
        KeyBinding::new("ctrl-enter", ApplyTableChanges, Some("Table")),
    ]);
}
