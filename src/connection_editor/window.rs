use gpui::{
    AnyWindowHandle, App, AppContext as _, Bounds, Entity, TaskExt, TitlebarOptions, WindowBounds,
    WindowOptions, px, size,
};

use super::ConnectionEditor;
use crate::database::DatabaseConnectionProfile;

/// The caller can subscribe to the returned editor entity to handle Save and Test requests.
/// The window owns the editor independently of the workspace.
pub(crate) fn open(profile: Option<DatabaseConnectionProfile>, cx: &mut App) {
    let title = if profile.is_some() {
        "Edit database connection"
    } else {
        "Add database connection"
    };
    let bounds = Bounds::centered(None, size(px(600.), px(760.)), cx);
    gpui_kit::open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(500.), px(440.))),
            titlebar: Some(TitlebarOptions {
                title: Some(title.into()),
                ..Default::default()
            }),
            ..Default::default()
        },
        cx,
        move |window, cx| {
            let editor = cx.new(|cx| ConnectionEditor::new(profile.as_ref(), window, cx));
            let name = editor.read(cx).name.clone();
            name.update(cx, |name, cx| name.focus(window, cx));
            editor
        },
    )
    .detach_and_log_err(cx)
}
