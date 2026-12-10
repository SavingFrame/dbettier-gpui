use std::ops::RangeInclusive;

use gpui::base::input::{EditorMode, InputBaseState, InputMode};
use gpui::component::table::{ColumnSort, TableEvent};
use gpui::{App, Context, Entity, Focusable, Subscription, Window, div, prelude::*, px, relative};
use gpui_kit::assets::IconName;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Sizable as _, Size,
    button::{Button, ButtonVariants as _},
    dock::{BasePanel, Panel, PanelEvent},
    input::{Editor, EditorState, Input, InputEvent, InputState},
    menu::{DropdownMenu as _, PopupMenuItem},
    spinner::Spinner,
    table::{Column, DataTable, TableDelegate, TableState},
};

use super::super::query::{QuerySource, QueryState, QueryStatus, SortDirection, SortField};
use crate::database::result::CellEdit as CellValueEdit;
use crate::database::session::DatabaseSession;
use crate::query_tab::{ApplyTableChanges, CancelCellEdit};

struct CellEditor {
    input_state: Entity<InputState>,
    cell: (usize, usize),
    _input_event_subscription: Subscription,
}
struct ResultsTable {
    query_state: Entity<QueryState>,
    session: Entity<DatabaseSession>,

    pending_rows: Vec<Vec<Option<CellValueEdit>>>,
    cell_edit: Option<CellEditor>,
    selection: Option<(RangeInclusive<usize>, RangeInclusive<usize>)>,
}

impl ResultsTable {
    fn new(query_state: Entity<QueryState>, session: Entity<DatabaseSession>) -> Self {
        Self {
            query_state,
            session,
            pending_rows: Vec::new(),
            cell_edit: None,
            selection: None,
        }
    }
}

impl TableDelegate for ResultsTable {
    fn columns_count(&self, cx: &App) -> usize {
        self.query_state
            .read(cx)
            .results
            .as_ref()
            .map_or(0, |output| output.columns.len() + 1)
    }

    fn rows_count(&self, cx: &App) -> usize {
        self.query_state
            .read(cx)
            .results
            .as_ref()
            .map_or(0, |output| output.rows.len() + self.pending_rows.len())
    }

    fn column(&self, column_index: usize, cx: &App) -> Column {
        let Some(column_index) = column_index.checked_sub(1) else {
            return Column::new("row-number", "#")
                .width(40.)
                .fixed_left()
                .selectable(true)
                .resizable(false)
                .movable(false)
                .text_right();
        };
        let query_state = self.query_state.read(cx);

        let Some(output) = query_state.results.as_ref() else {
            return Column::default();
        };

        let Some(column) = output.columns.get(column_index) else {
            return Column::default();
        };

        let cells = output.rows.iter().filter_map(|row| row.get(column_index));
        let longest_cell = cells
            .map(|v| v.value.to_string().chars().count())
            .max()
            .unwrap_or(0);
        let estimated_chars = longest_cell.max(column.name.clone().chars().count());
        let width = (estimated_chars as f32 * 8.0 + 32.0).clamp(64.0, 400.0);

        let col = Column::new(format!("column-{column_index}"), column.name.clone())
            .width(width)
            .p_0();

        let QuerySource::Table(query) = &query_state.query else {
            return col;
        };

        match query
            .ordering()
            .iter()
            .find(|v| v.column_name == column.name.clone())
        {
            Some(sort_field) => match sort_field.direction {
                SortDirection::Ascending => col.ascending(),
                SortDirection::Descending => col.descending(),
            },
            None => col.sortable(),
        }
    }

    fn loading(&self, cx: &App) -> bool {
        self.query_state.read(cx).is_loading()
    }

    fn render_loading(
        &mut self,
        _size: Size,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .gap_2()
            .text_color(cx.theme().muted_foreground)
            .child(Spinner::new())
            .child("Loading results…")
    }

    fn render_empty(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let message = self
            .query_state
            .read(cx)
            .error_string
            .clone()
            .unwrap_or_else(|| "No rows returned".to_owned());

        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(cx.theme().muted_foreground)
            .child(message)
    }

    fn render_td(
        &mut self,
        row_index: usize,
        column_index: usize,
        _window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(column_index) = column_index.checked_sub(1) else {
            return div()
                .w_full()
                .min_w_0()
                .truncate()
                .text_right()
                .text_color(cx.theme().muted_foreground)
                .child((row_index + 1).to_string())
                .into_any_element();
        };

        if let Some(cell_edit) = &self.cell_edit
            && (row_index, column_index) == cell_edit.cell
        {
            return div()
                .key_context("CellEdit")
                .on_action(cx.listener(|state, _: &CancelCellEdit, window, cx| {
                    state.delegate_mut().cell_edit = None;
                    state.focus_handle(cx).focus(window, cx);
                    cx.notify();
                }))
                .child(
                    Input::new(&cell_edit.input_state)
                        .bordered(false)
                        .focus_bordered(false)
                        .appearance(false),
                )
                .into_any_element();
        }

        let results = self.query_state.read(cx).results.as_ref();
        let results_row_count = results.map_or(0, |results| results.rows.len());
        let (text, is_modified) = if let Some(cell) = results
            .and_then(|output| output.rows.get(row_index))
            .and_then(|row| row.get(column_index))
        {
            (cell.display_text(), cell.has_new_value())
        } else if let Some(pending_row_index) = row_index.checked_sub(results_row_count)
            && let Some(row) = self.pending_rows.get(pending_row_index)
            && let Some(cell) = row.get(column_index)
        {
            match cell {
                Some(CellValueEdit::Text(text)) => (text.clone(), true),
                Some(CellValueEdit::SetNull) => ("NULL".to_owned(), true),
                None => (String::new(), true),
            }
        } else {
            (("Missing cell").to_owned(), false)
        };

        let is_cell_selected = match &self.selection {
            Some(selection) => {
                selection.0.contains(&row_index) && selection.1.contains(&column_index)
            }
            None => false,
        };

        div()
            .relative()
            .size_full()
            .px(px(6.))
            .py(px(3.))
            .truncate()
            .when(is_modified, |div| div.bg(cx.theme().warning).opacity(0.18))
            .when(is_cell_selected, |this| {
                this.child(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(cx.theme().tokens.table_active)
                        .border_1()
                        .border_color(cx.theme().table_active_border),
                )
            })
            .text_color(cx.theme().foreground)
            .child(text)
            .into_any_element()
    }

    fn perform_sort(
        &mut self,
        col_ix: usize,
        sort: ColumnSort,
        _: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) {
        let Some(column_id) = col_ix.checked_sub(1) else {
            eprintln!("Cannot substract 1 from column_id");
            return;
        };
        let session = self.session.clone();
        self.query_state.update(cx, |query_state, cx| {
            let column = query_state
                .results
                .as_ref()
                .and_then(|output| output.columns.get(column_id));
            let Some(column) = column else {
                return;
            };
            let QuerySource::Table(query) = &mut query_state.query else {
                return;
            };
            match sort {
                ColumnSort::Ascending => {
                    query.add_ordering(SortField {
                        column_name: column.name.clone(),
                        direction: SortDirection::Ascending,
                    });
                }
                ColumnSort::Descending => {
                    query.add_ordering(SortField {
                        column_name: column.name.clone(),
                        direction: SortDirection::Descending,
                    });
                }
                ColumnSort::Default => {
                    query.remove_ordering(column.name.clone());
                }
            }
            query_state.execute(cx, session);
        })
    }
}

pub(crate) struct TableView {
    state: Entity<TableState<ResultsTable>>,
    // NOTE: We also have query_state in the ResultsTable. Not sure if we want to store it in both structs
    query_state: Entity<QueryState>,
    session: Entity<DatabaseSession>,
    filter_input: Entity<EditorState>,
    ordering_input: Entity<EditorState>,
    // We need to store column names to compare it later with new query and update table header only
    // if columns changed.
    column_names: Option<Vec<String>>,
    _query_observation: Subscription,
    _ordering_observation: Subscription,
    _filtering_subscription: Subscription,
    _editor_subscription: Subscription,
}

impl TableView {
    pub(crate) fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        query_state: Entity<QueryState>,
        session: Entity<DatabaseSession>,
    ) -> Self {
        let state = cx.new(|cx| {
            TableState::new(
                ResultsTable::new(query_state.clone(), session.clone()),
                window,
                cx,
            )
            .row_selectable(true)
            .col_selectable(true)
            .cell_selectable(true)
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
            |view, input, event: &InputEvent, _window, cx| {
                view.on_filter_input_event(event, input, cx);
            },
        );

        let ordering_observation = cx.observe_in(&query_state, window, |view, _, window, cx| {
            view.on_ordering_update(cx, window);
        });
        let query_observation = cx.observe(&query_state, |view, _, cx| {
            view.on_query_state_update(cx);
        });

        let editor_subscription = cx.subscribe_in(
            &state,
            window,
            |view, _, event: &TableEvent, window, cx| match *event {
                TableEvent::DoubleClickedCell(row, column) => {
                    view.on_table_double_click_cell(row, column, cx, window)
                }
                TableEvent::SelectCell(row, column) => {
                    view.on_table_click_cell(row, column, cx, window)
                }
                _ => (),
            },
        );

        Self {
            state,
            query_state,
            session,
            filter_input,
            ordering_input,
            column_names: None,
            _query_observation: query_observation,
            _ordering_observation: ordering_observation,
            _filtering_subscription: filtering_subscription,
            _editor_subscription: editor_subscription,
        }
    }

    fn on_filter_input_event(
        &mut self,
        event: &InputEvent,
        input: &Entity<InputBaseState<EditorMode>>,
        cx: &mut Context<Self>,
    ) {
        if let InputEvent::PressEnter { .. } = event {
            let condition = input.read(cx).value().to_string();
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
    }

    fn on_table_double_click_cell(
        &mut self,
        row: usize,
        column: usize,
        cx: &mut Context<Self>,
        window: &mut Window,
    ) {
        let Some(data_column) = column.checked_sub(1) else {
            eprint!("no data column");
            return;
        };

        let results_row_count = self
            .query_state
            .read(cx)
            .results
            .as_ref()
            .map_or(0, |results| results.rows.len());
        let value = if row < results_row_count {
            self.query_state
                .read(cx)
                .results
                .as_ref()
                .and_then(|output| output.rows.get(row))
                .and_then(|cells| cells.get(data_column))
                .map(|cell| cell.display_text())
        } else {
            row.checked_sub(results_row_count)
                .and_then(|pending_row_index| {
                    self.state
                        .read(cx)
                        .delegate()
                        .pending_rows
                        .get(pending_row_index)
                        .and_then(|pending_row| pending_row.get(data_column))
                        .map(|slot| {
                            slot.as_ref()
                                .map(|cell| cell.display_text())
                                .unwrap_or_default()
                        })
                })
        };
        let Some(value) = value else {
            return;
        };

        if let Some((existing_row, existing_col)) = self
            .state
            .read(cx)
            .delegate()
            .cell_edit
            .as_ref()
            .map(|cell_edit| cell_edit.cell)
            && (row, data_column) == (existing_row, existing_col)
        {
            return;
        }
        let input_state = cx.new(|cx| InputState::new(window, cx).default_value(value));
        input_state.update(cx, |input, cx| {
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        let input_event_subscription = cx.subscribe_in(
            &input_state,
            window,
            move |view, state, event: &InputEvent, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    view.update_cell(state.clone(), cx);

                    let next_row = row.checked_add(1).filter(|&next_row| {
                        view.query_state
                            .read(cx)
                            .results
                            .as_ref()
                            .is_some_and(|output| next_row < output.rows.len())
                    });

                    view.state.update(cx, |state, cx| {
                        state.delegate_mut().cell_edit = None;
                        state.set_selected_cell(next_row.unwrap_or(row), column, cx);
                        if let Some(next_row) = next_row {
                            state.scroll_to_row(next_row, cx);
                        };
                        state.focus_handle(cx).focus(window, cx);
                        cx.notify();
                    });
                }
            },
        );
        self.state.update(cx, |state, cx| {
            state.delegate_mut().cell_edit = Some(CellEditor {
                input_state,
                cell: (row, data_column),
                _input_event_subscription: input_event_subscription,
            });
            cx.notify();
        })
    }

    fn update_cell(&mut self, state: Entity<InputBaseState<InputMode>>, cx: &mut Context<Self>) {
        let value = state.read(cx).text().to_string();
        let Some((row, column)) = self
            .state
            .read(cx)
            .delegate()
            .cell_edit
            .as_ref()
            .map(|cell_edit| cell_edit.cell)
        else {
            return;
        };
        let results_row_count = self
            .query_state
            .read(cx)
            .results
            .as_ref()
            .map_or(0, |results| results.rows.len());
        if row < results_row_count {
            self.query_state.update(cx, |query_state, cx| {
                if let Some(cell) = query_state
                    .results
                    .as_mut()
                    .and_then(|output| output.rows.get_mut(row))
                    .and_then(|row| row.get_mut(column))
                    && cell.value.to_string() != value
                {
                    cell.new_value = Some(crate::database::result::CellEdit::Text(value));
                    cx.notify();
                };
            })
        } else if let Some(pending_row_index) = row.checked_sub(results_row_count) {
            self.state.update(cx, |state, cx| {
                if let Some(cell) = state
                    .delegate_mut()
                    .pending_rows
                    .get_mut(pending_row_index)
                    .and_then(|pending_row| pending_row.get_mut(column))
                {
                    *cell = Some(crate::database::result::CellEdit::Text(value));
                    cx.notify();
                }
            })
        }
    }

    fn on_table_click_cell(
        &mut self,
        row: usize,
        column: usize,
        cx: &mut Context<Self>,
        _: &mut Window,
    ) {
        let Some(data_column) = column.checked_sub(1) else {
            return;
        };
        let Some(cell_edit) = self.state.read(cx).delegate().cell_edit.as_ref() else {
            return;
        };
        if (row, data_column) != cell_edit.cell {
            let input_state = cell_edit.input_state.clone();
            self.update_cell(input_state, cx);
            self.state.update(cx, |state, cx| {
                state.delegate_mut().cell_edit = None;
                cx.notify();
            })
        }
    }

    fn on_query_state_update(&mut self, cx: &mut Context<Self>) {
        let column_names = self.query_state.read(cx).results.as_ref().map(|result| {
            result
                .columns
                .iter()
                .map(|column| column.name.clone())
                .collect::<Vec<_>>()
        });
        let columns_changes = self.column_names != column_names;
        if columns_changes {
            self.column_names = column_names;
        }
        self.state.update(cx, |state, cx| {
            // Well, refresh is basically update table header, so we need to call it only when
            // header is changed. For example we dont need to call on ordering change, but we
            // need to call it if we opened another table.
            if columns_changes {
                state.refresh(cx);
            }
            state.delegate_mut().pending_rows = Vec::new();
            cx.notify();
        });
        cx.notify();
    }

    fn on_apply_table_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.query_state.update(cx, |state, cx| {
            let pending_rows = self.state.read(cx).delegate().pending_rows.clone();
            state.apply_table_changes(window, cx, self.session.clone(), pending_rows);
        })
    }

    fn on_ordering_update(&mut self, cx: &mut Context<Self>, window: &mut Window) {
        let ordering = match &self.query_state.read(cx).query {
            QuerySource::Table(query) => query.ordering_sql(),
            QuerySource::Sql(_) => String::new(),
        };
        self.ordering_input.update(cx, |input, cx| {
            input.set_value(ordering, window, cx);
        })
    }

    fn on_add_row_button(&mut self, cx: &mut Context<Self>) {
        let columns_count = self
            .query_state
            .read(cx)
            .results
            .as_ref()
            .map_or(0, |output| output.columns.len());
        self.state.update(cx, |state, cx| {
            state
                .delegate_mut()
                .pending_rows
                .push(vec![None; columns_count]);
            cx.notify();
        })
    }

    fn pagination_toolbar(&self, disabled: bool, cx: &mut Context<Self>) -> gpui::Div {
        let navigation_button = |id, icon, tooltip, disabled| {
            Button::new(id)
                .ghost()
                .small()
                .icon(icon)
                .tooltip(tooltip)
                .disabled(disabled)
        };
        let query_state = self.query_state.read(cx);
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

        let view = cx.entity().downgrade();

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
                .on_click(cx.listener(|view, _, _, cx| {
                    let session = view.session.clone();
                    view.query_state.update(cx, |query_state, cx| {
                        query_state.first_page(cx, session);
                    })
                })),
            )
            .child(
                navigation_button(
                    "previous-results-page",
                    IconName::ChevronLeft,
                    "Previous page",
                    !has_previous_page,
                )
                .on_click(cx.listener(|view, _, _, cx| {
                    let session = view.session.clone();
                    view.query_state.update(cx, |query_state, cx| {
                        query_state.previous_page(cx, session);
                    })
                })),
            )
            .child(
                Button::new("results-page-indicator")
                    .ghost()
                    .small()
                    .label(page_number)
                    .dropdown_caret(true)
                    .tooltip("Rows per page")
                    .disabled(disabled)
                    .dropdown_menu(move |menu, _, _| {
                        menu.label("Rows per page")
                            .item(
                                PopupMenuItem::new("100")
                                    .on_click(Self::page_size_callback(view.clone(), Some(100)))
                                    .checked(limit == 100),
                            )
                            .item(
                                PopupMenuItem::new("200")
                                    .on_click(Self::page_size_callback(view.clone(), Some(200)))
                                    .checked(limit == 200),
                            )
                            .item(
                                PopupMenuItem::new("500")
                                    .on_click(Self::page_size_callback(view.clone(), Some(500)))
                                    .checked(limit == 500),
                            )
                            .item(
                                PopupMenuItem::new("1000")
                                    .on_click(Self::page_size_callback(view.clone(), Some(1000)))
                                    .checked(limit == 1000),
                            )
                            .item(
                                PopupMenuItem::new("All")
                                    .on_click(Self::page_size_callback(view.clone(), None))
                                    .checked(total_rows == Some(limit)),
                            )
                    }),
            )
            .child(
                Button::new("results-total-rows")
                    .ghost()
                    .small()
                    .label(total_label)
                    .tooltip("Fetch total row count")
                    .disabled(disabled)
                    .on_click(cx.listener(|view, _, _, cx| {
                        let session = view.session.clone();
                        view.query_state.update(cx, |query_state, cx| {
                            query_state.fetch_total_rows(cx, session);
                        })
                    })),
            )
            .child(
                navigation_button(
                    "next-results-page",
                    IconName::ChevronRight,
                    "Next page",
                    !has_next_page,
                )
                .on_click(cx.listener(|view, _, _, cx| {
                    let session = view.session.clone();
                    view.query_state.update(cx, |query_state, cx| {
                        query_state.next_page(cx, session);
                    })
                })),
            )
            .child(
                navigation_button(
                    "last-results-page",
                    IconName::SkipForward,
                    "Last page",
                    query_state.total_rows.is_none() | !has_next_page,
                )
                .on_click(cx.listener(|view, _, _, cx| {
                    let session = view.session.clone();
                    view.query_state.update(cx, |query_state, cx| {
                        query_state.last_page(cx, session);
                    })
                })),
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

    fn page_size_callback(
        view: gpui::WeakEntity<Self>,
        page_size: Option<u64>,
    ) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
        move |_, _, cx| {
            if let Some(view) = view.upgrade() {
                view.update(cx, |view, cx| {
                    let session = view.session.clone();
                    view.query_state.update(cx, |query_state, cx| {
                        query_state.set_page_size(cx, page_size, session);
                    })
                })
            }
        }
    }
}

impl gpui::Focusable for TableView {
    fn focus_handle(&self, cx: &gpui::App) -> gpui::FocusHandle {
        self.state.read(cx).focus_handle(cx)
    }
}

impl gpui::EventEmitter<PanelEvent> for TableView {}

impl BasePanel for TableView {
    fn panel_name(&self) -> &'static str {
        "QueryResults"
    }

    fn closable(&self, _: &gpui::App) -> bool {
        false
    }
}

impl Panel for TableView {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        "Results"
    }

    fn inner_padding(&self, _: &gpui::App) -> bool {
        false
    }
}

impl Render for TableView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query_state = self.query_state.read(cx);
        let is_table_query = matches!(&query_state.query, QuerySource::Table(_));
        let loading = query_state.is_loading();
        let disabled = loading || query_state.results.is_none();
        let row_count = self.state.read(cx).delegate().rows_count(cx);
        let summary = if loading {
            "Loading results…".to_owned()
        } else if let Some(error) = &query_state.error_string {
            error.clone()
        } else {
            format!("{row_count} rows")
        };
        let pagination = self.pagination_toolbar(disabled, cx);
        let theme = cx.theme();

        div()
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(theme.background)
            .child(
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
                                        view.on_add_row_button(cx);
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
                                .on_click(cx.listener(
                                    |view, _, _, cx| {
                                        let session = view.session.clone();
                                        view.query_state.update(cx, |query_state, cx| {
                                            if !matches!(query_state.status, QueryStatus::Running) {
                                                query_state.execute(cx, session);
                                            }
                                        })
                                    },
                                )),
                            )
                            .child(pagination),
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
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .min_h_0()
                    .overflow_hidden()
                    .child(DataTable::new(&self.state).bordered(false).small())
                    .key_context("Table")
                    .on_action(cx.listener(|view, _: &ApplyTableChanges, window, cx| {
                        view.on_apply_table_changes(window, cx);
                    })),
            )
    }
}
