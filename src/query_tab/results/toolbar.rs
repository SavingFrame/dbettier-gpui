use gpui::{
    App, Context, Entity, Subscription, Window, assets::IconName, base::input::EditorState, div,
    prelude::*, px, relative,
};

use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    input::{Editor, InputEvent},
    table::TableState,
};

use crate::{
    database::session::DatabaseSession,
    query_tab::{
        query::{QuerySource, QueryState, QueryStatus},
        results::{delegate::ResultsTable, pagination::PaginationBar},
    },
};

pub(super) struct ResultsToolbar {
    query_state: Entity<QueryState>,
    session: Entity<DatabaseSession>,
    table_state: Entity<TableState<ResultsTable>>,
    filter_input: Entity<EditorState>,
    ordering_input: Entity<EditorState>,
    _subscriptions: Vec<Subscription>,
}

impl ResultsToolbar {
    pub(super) fn new(
        query_state: Entity<QueryState>,
        session: Entity<DatabaseSession>,
        table_state: Entity<TableState<ResultsTable>>,
        cx: &mut Context<Self>,
        window: &mut Window,
    ) -> Self {
        let ordering_observation = cx.observe_in(&query_state, window, |view, _, window, cx| {
            view.apply_ordering(cx, window);
        });

        let filter_input = cx.new(|cx| {
            EditorState::new(window, cx)
                .language("sql")
                .placeholder("Filter: SQL condition")
                .line_number(false)
                .folding(false)
                .soft_wrap(false)
                .searchable(false)
                .submit_on_enter(true)
        });
        let ordering_input = cx.new(|cx| {
            EditorState::new(window, cx)
                .language("sql")
                .placeholder("Order by (read-only)")
                .line_number(false)
                .folding(false)
                .soft_wrap(false)
                .searchable(false)
        });

        let filtering_subscription = cx.subscribe_in(
            &filter_input,
            window,
            |toolbar, _, event: &InputEvent, _window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    toolbar.apply_filtering(cx);
                }
            },
        );
        Self {
            query_state,
            session,
            table_state,
            filter_input,
            ordering_input,
            _subscriptions: vec![filtering_subscription, ordering_observation],
        }
    }

    fn apply_ordering(&self, cx: &mut Context<Self>, window: &mut Window) {
        let ordering = match &self.query_state.read(cx).query {
            QuerySource::Table(query) => query.ordering_sql(),
            QuerySource::Sql(_) => String::new(),
        };
        self.ordering_input.update(cx, |input, cx| {
            input.set_value(ordering, window, cx);
        })
    }

    fn apply_filtering(&self, cx: &mut Context<Self>) {
        let condition = self.filter_input.read(cx).value().to_string();
        let session = self.session.clone();
        self.query_state.update(cx, |query_state, cx| {
            let QuerySource::Table(query) = &mut query_state.query else {
                return;
            };
            let filtering = if condition.trim().is_empty() {
                None
            } else {
                Some(condition)
            };
            query.set_filtering(filtering);
            query_state.execute(cx, session);
        })
    }

    fn toolbar_button(
        id: &'static str,
        label: &'static str,
        icon: IconName,
        tooltip: &'static str,
    ) -> Button {
        Button::new(id)
            .ghost()
            .small()
            .icon(icon)
            .label(label)
            .tooltip(tooltip)
    }
}

impl Render for ResultsToolbar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let query_state = self.query_state.read(cx);
        let is_table_query = matches!(&query_state.query, QuerySource::Table(_));
        let loading = query_state.is_loading();
        let disabled = loading || query_state.results.is_none();

        let row_count = self.table_state.read(cx).delegate().total_rows(cx);
        let summary = if loading {
            "Loading results…".to_owned()
        } else if let Some(error) = &query_state.error_string {
            error.clone()
        } else {
            format!("{row_count} rows")
        };
        div()
            .h(px(40.))
            .flex_none()
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        Self::toolbar_button("add-row", "Row", IconName::Plus, "Add a row")
                            .on_click(cx.listener(|view, _, _, cx| {
                                view.table_state.update(cx, |state, cx| {
                                    state.delegate_mut().add_pending_row(cx);
                                })
                            })),
                    )
                    .child(
                        Self::toolbar_button(
                            "refresh-results",
                            "Refresh",
                            IconName::RefreshCw,
                            "Refresh results",
                        )
                        .disabled(disabled)
                        .on_click(cx.listener(|view, _, _, cx| {
                            let session = view.session.clone();
                            view.query_state.update(cx, |query_state, cx| {
                                if !matches!(query_state.status, QueryStatus::Running) {
                                    query_state.execute(cx, session);
                                }
                            })
                        })),
                    )
                    .child(PaginationBar::new(
                        self.query_state.clone(),
                        self.session.clone(),
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(is_table_query, |toolbar| {
                        toolbar.child(
                            div().flex_1().min_w_0().child(
                                Editor::new(&self.filter_input)
                                    .h(px(32.))
                                    .line_height(relative(1.))
                                    .text_sm()
                                    .aria_label("Filter SQL condition"),
                            ),
                        )
                    })
                    .when(is_table_query, |toolbar| {
                        toolbar.child(
                            div().flex_1().min_w_0().child(
                                Editor::new(&self.ordering_input)
                                    .h(px(32.))
                                    .line_height(relative(1.))
                                    .text_sm()
                                    .readonly(true)
                                    .aria_label("Ordering SQL expression"),
                            ),
                        )
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(summary),
            )
    }
}
