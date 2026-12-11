use gpui::{App, Entity, Window, div, prelude::*, px};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _,
    button::{Button, ButtonVariants as _},
    menu::{DropdownMenu as _, PopupMenuItem},
};

use crate::database::session::DatabaseSession;
use crate::query_tab::query::QueryState;

#[derive(IntoElement)]
pub(super) struct PaginationBar {
    query_state: Entity<QueryState>,
    session: Entity<DatabaseSession>,
}

impl PaginationBar {
    pub(super) fn new(
        query_state: Entity<QueryState>,
        session: Entity<DatabaseSession>,
    ) -> PaginationBar {
        Self {
            query_state,
            session,
        }
    }
}

impl RenderOnce for PaginationBar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let query_state = self.query_state.read(cx);
        let loading = query_state.is_loading();
        let disabled = loading || query_state.results.is_none();
        let navigation_button = |id, icon, tooltip, disabled| {
            Button::new(id)
                .ghost()
                .small()
                .icon(icon)
                .tooltip(tooltip)
                .disabled(disabled)
        };
        let limit = query_state.page_size();
        let offset = query_state.offset();
        let rows_to = query_state
            .total_rows
            .map_or(offset + limit, |total| (offset + limit).min(total));
        let page_number = format!("{}-{}", offset + 1, rows_to);
        let total_rows = query_state.total_rows;
        let total_label =
            total_rows.map_or_else(|| "of ?".to_owned(), |total| format!("of {total}"));
        let has_next_page = query_state.has_next_page();
        let has_previous_page = query_state.has_previous_page();

        div()
            .flex_none()
            .flex()
            .items_center()
            .gap_1()
            .ml_2()
            .px_1()
            .h(px(32.))
            .rounded_md()
            .border_1()
            .border_color(cx.theme().border)
            .bg(cx.theme().secondary)
            .child(
                navigation_button(
                    "first-results-page",
                    IconName::SkipBack,
                    "First page",
                    !has_previous_page,
                )
                .on_click({
                    let query_state = self.query_state.clone();
                    let session = self.session.clone();
                    move |_, _, cx| {
                        query_state.update(cx, |query_state, cx| {
                            query_state.first_page(cx, session.clone());
                        });
                    }
                }),
            )
            .child(
                navigation_button(
                    "previous-results-page",
                    IconName::ChevronLeft,
                    "Previous page",
                    !has_previous_page,
                )
                .on_click({
                    let query_state = self.query_state.clone();
                    let session = self.session.clone();
                    move |_, _, cx| {
                        query_state.update(cx, |query_state, cx| {
                            query_state.previous_page(cx, session.clone());
                        });
                    }
                }),
            )
            .child(
                Button::new("results-page-indicator")
                    .ghost()
                    .small()
                    .label(page_number)
                    .dropdown_caret(true)
                    .tooltip("Rows per page")
                    .disabled(disabled)
                    .dropdown_menu({
                        let session = self.session.clone();
                        let query_state = self.query_state.clone();
                        move |menu, _, _| {
                            let dropdown_menu_item =
                                |label: &'static str, page_size: Option<u64>, checked: bool| {
                                    let session = session.clone();
                                    let query_state = query_state.clone();
                                    PopupMenuItem::new(label).checked(checked).on_click(
                                        move |_, _, cx| {
                                            let session = session.clone();
                                            query_state.update(cx, |query_state, cx| {
                                                query_state.set_page_size(
                                                    cx,
                                                    page_size,
                                                    session.clone(),
                                                );
                                            })
                                        },
                                    )
                                };
                            menu.label("Rows per page")
                                .item(dropdown_menu_item("100", Some(100), limit == 100))
                                .item(dropdown_menu_item("200", Some(200), limit == 200))
                                .item(dropdown_menu_item("500", Some(500), limit == 500))
                                .item(dropdown_menu_item("1000", Some(1000), limit == 1000))
                                .item(dropdown_menu_item("All", None, total_rows == Some(limit)))
                        }
                    }),
            )
            .child(
                Button::new("results-total-rows")
                    .ghost()
                    .small()
                    .label(total_label)
                    .tooltip("Fetch total row count")
                    .disabled(disabled)
                    .on_click({
                        let query_state = self.query_state.clone();
                        let session = self.session.clone();
                        move |_, _, cx| {
                            query_state.update(cx, |query_state, cx| {
                                query_state.fetch_total_rows(cx, session.clone());
                            });
                        }
                    }),
            )
            .child(
                navigation_button(
                    "next-results-page",
                    IconName::ChevronRight,
                    "Next page",
                    !has_next_page,
                )
                .on_click({
                    let query_state = self.query_state.clone();
                    let session = self.session.clone();
                    move |_, _, cx| {
                        query_state.update(cx, |query_state, cx| {
                            query_state.next_page(cx, session.clone());
                        });
                    }
                }),
            )
            .child(
                navigation_button(
                    "last-results-page",
                    IconName::SkipForward,
                    "Last page",
                    total_rows.is_none() || !has_next_page,
                )
                .on_click({
                    let query_state = self.query_state.clone();
                    let session = self.session.clone();
                    move |_, _, cx| {
                        query_state.update(cx, |query_state, cx| {
                            query_state.last_page(cx, session.clone());
                        });
                    }
                }),
            )
            .child(
                div()
                    .h(px(18.))
                    .border_l_1()
                    .border_color(cx.theme().border)
                    .mx_1(),
            )
            .child(navigation_button(
                "results-pagination-options",
                IconName::EllipsisVertical,
                "Pagination options",
                disabled,
            ))
    }
}
