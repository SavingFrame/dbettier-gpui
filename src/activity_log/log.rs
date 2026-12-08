use std::ops::Range;

use chrono::{DateTime, Local};
use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, HighlightStyle, SharedString,
    StyleRefinement, StyledText, Subscription, Window,
    component::{
        Rope,
        highlighter::{HighlightTheme, SyntaxHighlighter},
    },
    div,
    prelude::*,
    px,
};
use gpui_kit::component::{
    ActiveTheme as _, Sizable as _,
    dock::{BasePanel, Panel, PanelEvent},
    h_flex,
    message_scroller::{MessageScroller, MessageScrollerState},
    tag::Tag,
    v_flex,
};

use crate::activity_log::store::{ActivityLogEntryAdded, ActivityLogStore};

const TIMESTAMP_WIDTH: f32 = 64.;
const KIND_WIDTH: f32 = 64.;

#[derive(Clone)]
pub struct SqlLog {
    pub sql: SharedString,
    pub highlighter: Vec<(Range<usize>, HighlightStyle)>,
}

#[derive(Clone)]
pub enum LogValue {
    Query(SqlLog),
    Success(SharedString),
    Info(SharedString),
    Warning(SharedString),
    Error(SharedString),
}

impl LogValue {
    fn label(&self) -> &'static str {
        match self {
            Self::Query(_) => "SQL",
            Self::Success(_) => "OK",
            Self::Info(_) => "INFO",
            Self::Warning(_) => "WARN",
            Self::Error(_) => "ERROR",
        }
    }

    fn tag(&self) -> Tag {
        match self {
            Self::Query(_) => Tag::info(),
            Self::Success(_) => Tag::success(),
            Self::Info(_) => Tag::secondary(),
            Self::Warning(_) => Tag::warning(),
            Self::Error(_) => Tag::danger(),
        }
    }
}

#[derive(Clone)]
pub struct ActivityLogEntry {
    pub timestamp: SharedString,
    pub value: LogValue,
}

impl ActivityLogEntry {
    pub fn new(value: LogValue) -> Self {
        let now: DateTime<Local> = Local::now();
        Self {
            timestamp: SharedString::new(now.format("%H:%M:%S").to_string()),
            value,
        }
    }
}

pub(crate) struct ActivityLog {
    message_scroller: Entity<MessageScrollerState>,
    focus_handle: FocusHandle,
    _subscription: Subscription,
    store: Entity<ActivityLogStore>,
}

impl ActivityLog {
    pub(crate) fn new(_window: &mut Window, cx: &mut Context<Self>) -> ActivityLog {
        let store = ActivityLogStore::global(cx);
        let count = store.read(cx).entries.len();
        let message_scroller = cx.new(|cx| MessageScrollerState::new(count, cx));
        let subscription = cx.subscribe(&store, |log, _, _: &ActivityLogEntryAdded, cx| {
            log.message_scroller.update(cx, |state, cx| {
                state.append(1, cx);
            });
            cx.notify();
        });
        ActivityLog {
            message_scroller,
            focus_handle: cx.focus_handle(),
            store,
            _subscription: subscription,
        }
    }
}

fn render_entry(entry: &ActivityLogEntry, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme();
    let hover_background = theme.muted;
    let (message_color, text, highlighter) = match entry.value.clone() {
        LogValue::Error(text) => (theme.danger, text, None),
        LogValue::Warning(text) => (theme.warning, text, None),
        LogValue::Success(text) | LogValue::Info(text) => (theme.foreground, text, None),
        LogValue::Query(sql_log) => (theme.foreground, sql_log.sql, Some(sql_log.highlighter)),
    };
    let text = match highlighter {
        Some(highlighter) => StyledText::new(text)
            .with_highlights(highlighter)
            .into_any_element(),
        None => text.into_any_element(),
    };

    h_flex()
        .w_full()
        .items_start()
        .gap_3()
        .px_3()
        .py_1()
        .border_b_1()
        .border_color(theme.border.opacity(0.5))
        .font_family(theme.mono_font_family.clone())
        .text_size(theme.mono_font_size)
        .hover(move |style| style.bg(hover_background))
        .child(
            div()
                .flex_none()
                .w(px(TIMESTAMP_WIDTH))
                .text_color(theme.muted_foreground)
                .child(entry.timestamp.clone()),
        )
        .child(
            div().flex_none().w(px(KIND_WIDTH)).child(
                entry
                    .value
                    .tag()
                    .small()
                    .outline()
                    .child(entry.value.label()),
            ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(message_color)
                .child(text),
        )
}

impl BasePanel for ActivityLog {
    fn panel_name(&self) -> &'static str {
        "ActivityLog"
    }

    fn closable(&self, _: &App) -> bool {
        false
    }
}

impl EventEmitter<PanelEvent> for ActivityLog {}

impl Panel for ActivityLog {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        "Activity log"
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }
}
impl Focusable for ActivityLog {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for ActivityLog {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let root = v_flex()
            .size_full()
            .min_h_0()
            .bg(theme.background)
            .text_color(theme.foreground);

        if self.store.read(cx).entries.is_empty() {
            return root.child(
                div()
                    .flex_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("No activity yet"),
            );
        }

        let view = cx.entity().downgrade();
        let scroller = MessageScroller::new(
            "activity-log",
            self.message_scroller.clone(),
            move |index, _window, cx| {
                let cx: &App = cx;
                let entry = view.upgrade().and_then(|view| {
                    view.read(cx)
                        .store
                        .read(cx)
                        .entries
                        .get(index)
                        .map(|e| render_entry(e, cx))
                });
                match entry {
                    Some(entry) => entry.into_any_element(),
                    None => div().into_any_element(),
                }
            },
        )
        // The scroller is built for chat and spaces rows apart. Log rows draw
        // their own padding and separators instead.
        .with_list_style(StyleRefinement::default().px_0().py_0())
        .with_row_style(StyleRefinement::default().px_0().pb_0())
        .size_full()
        .min_h_0();

        root.child(scroller)
    }
}
