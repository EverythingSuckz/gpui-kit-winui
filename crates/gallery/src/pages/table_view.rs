//! WinUI's TableView.

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::base::input::InputState;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FontWeight, IntoElement, ParentElement, SharedString, Styled, Task, WeakEntity,
    Window, px,
};
use gpui_kit_winui::tokens::keys;
use gpui_kit_winui::{
    ActiveWinUiTheme as _, Button, ComboBox, InfoBar, InfoBarSeverity, MenuFlyout, MenuFlyoutItem, PersonPicture, ProgressBar, RatingControl,
    SelectionMode, SortDirection, TableView, TableViewColumn, TableViewColumnWidth, TableViewDensity, TableViewGridLines, TableViewSortCycle,
    TableViewState, TableViewTarget, TextBox, ToggleSwitch,
};

use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::{Div, div};

const PAGE: &str = "TableView";
const COPY: &str = "\u{e8c8}";
const DELETE: &str = "\u{e74d}";
const NO_COMMAND: &str = "No menu command chosen.";
const CATEGORIES: [&str; 3] = ["Alpha", "Beta", "Gamma"];

/// TableViewSampleItem.cs
#[derive(Clone)]
struct Item {
    id: usize,
    name: SharedString,
    category: SharedString,
    value: usize,
}

impl Item {
    fn list(count: usize) -> Rc<[Self]> {
        (0..count)
            .map(|i| Self {
                id: i + 1,
                name: format!("Item {}", i + 1).into(),
                category: CATEGORIES[i % 3].into(),
                value: [25, 80, 50, 100, 10][i % 5],
            })
            .collect()
    }

    fn status(&self) -> &'static str {
        if self.id.is_multiple_of(2) { "Paused" } else { "Active" }
    }

    fn rating(&self) -> usize {
        (self.id - 1) % 5 + 1
    }
}

/// TableViewHierarchyItem.cs
#[derive(Clone)]
struct File {
    id: usize,
    parent: Option<usize>,
    name: &'static str,
    kind: &'static str,
    size: &'static str,
}

#[rustfmt::skip]
const FILES: [File; 13] = [
    File { id: 1, parent: None, name: "Documents", kind: "Folder", size: "" },
    File { id: 2, parent: Some(1), name: "Projects", kind: "Folder", size: "" },
    File { id: 3, parent: Some(2), name: "Roadmap.docx", kind: "Document", size: "24 KB" },
    File { id: 4, parent: Some(2), name: "Budget.xlsx", kind: "Spreadsheet", size: "18 KB" },
    File { id: 5, parent: Some(1), name: "Notes.txt", kind: "Text file", size: "2 KB" },
    File { id: 6, parent: None, name: "Pictures", kind: "Folder", size: "" },
    File { id: 7, parent: Some(6), name: "Vacation", kind: "Folder", size: "" },
    File { id: 8, parent: Some(7), name: "Beach.jpg", kind: "Image", size: "2.4 MB" },
    File { id: 9, parent: Some(7), name: "Sunset.jpg", kind: "Image", size: "3.1 MB" },
    File { id: 10, parent: Some(6), name: "Profile.png", kind: "Image", size: "640 KB" },
    File { id: 11, parent: None, name: "Music", kind: "Folder", size: "" },
    File { id: 12, parent: Some(11), name: "Playlist.m3u", kind: "Playlist", size: "1 KB" },
    File { id: 13, parent: None, name: "Readme.md", kind: "Markdown file", size: "4 KB" },
];

/// TableViewLiveItem.cs
#[derive(Clone)]
struct LiveItem {
    id: usize,
    parent: Option<usize>,
    name: &'static str,
    value: i32,
    change: i32,
}

impl LiveItem {
    fn list() -> Rc<[Self]> {
        [
            (1, None, "Alpha", 72),
            (2, Some(1), "Alpha 1", 45),
            (3, Some(1), "Alpha 2", 88),
            (4, None, "Bravo", 31),
            (5, Some(4), "Bravo 1", 60),
            (6, Some(4), "Bravo 2", 12),
            (7, None, "Charlie", 54),
            (8, Some(7), "Charlie 1", 27),
            (9, Some(7), "Charlie 2", 66),
        ]
        .into_iter()
        .map(|(id, parent, name, value)| Self { id, parent, name, value, change: 0 })
        .collect()
    }

    fn update(&mut self, by: i32) {
        let value = (self.value + by).clamp(0, 100);
        self.change = value - self.value;
        self.value = value;
    }

    fn change_text(&self) -> SharedString {
        match self.change {
            0 => "–".into(),
            up if up > 0 => format!("▲ {up}").into(),
            down => format!("▼ {}", -down).into(),
        }
    }

    fn trend(&self) -> &'static str {
        match self.change {
            0 => "Steady",
            up if up > 0 => "Rising",
            _ => "Falling",
        }
    }
}

/// State the page's samples keep between frames. Numbers are the options' selected indices.
pub(crate) struct State {
    basic: Rc<[Item]>,
    basic_mode: usize,
    basic_resize: bool,
    basic_frozen: bool,
    basic_sort: Option<(SharedString, SortDirection)>,
    basic_selected: Option<SharedString>,

    grouped: Rc<[Item]>,
    grouped_filter: Entity<InputState>,
    grouped_by: usize,
    grouped_table: Entity<TableViewState>,

    files: Rc<[File]>,
    files_filter: Entity<InputState>,
    files_table: Entity<TableViewState>,

    editing: Rc<[Item]>,
    name_missing: bool,
    read_only: bool,

    menus: Rc<[Item]>,
    hidden: Vec<&'static str>,
    menu_status: SharedString,

    live: Rc<[LiveItem]>,
    live_table: Entity<TableViewState>,
    live_mode: usize,
    live_updates: bool,
    live_shaping: bool,
    live_filter: bool,
    timer: Option<Task<()>>,
    seed: u64,

    many: Rc<[Item]>,
    none: Rc<[Item]>,
    density: usize,
    grid_lines: usize,
    banding: bool,
    is_empty: bool,
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let mut filter = |placeholder: &'static str| {
            let input = cx.new(|cx| TextBox::state(window, cx).placeholder(placeholder));
            cx.observe(&input, |_, _, cx| cx.notify()).detach();
            input
        };
        let (grouped_filter, files_filter) = (filter("Try Alpha or Item 2"), filter("Try jpg or Notes"));
        Self {
            basic: Item::list(5),
            basic_mode: 0,
            basic_resize: true,
            basic_frozen: true,
            basic_sort: None,
            basic_selected: None,
            grouped: Item::list(12),
            grouped_filter,
            grouped_by: 1,
            grouped_table: cx.new(TableViewState::new),
            files: FILES.into(),
            files_filter,
            files_table: cx.new(TableViewState::new),
            editing: Item::list(5),
            name_missing: false,
            read_only: false,
            menus: Item::list(5),
            hidden: Vec::new(),
            menu_status: NO_COMMAND.into(),
            live: LiveItem::list(),
            live_table: cx.new(TableViewState::new),
            live_mode: 0,
            live_updates: true,
            live_shaping: true,
            live_filter: false,
            timer: None,
            seed: 0x2545_f491_4f6c_dd1d,
            many: Item::list(1000),
            none: Rc::from([]),
            density: 1,
            grid_lines: 0,
            banding: true,
            is_empty: false,
        }
    }

    /// LiveTimer_Tick: three random items change by up to 15.
    fn tick(&mut self) {
        for _ in 0..3 {
            let (item, by) = (self.random(self.live.len() as u64) as usize, self.random(31) as i32 - 15);
            Rc::make_mut(&mut self.live)[item].update(by);
        }
    }

    fn random(&mut self, below: u64) -> u64 {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        self.seed % below
    }
}

fn update<R: Default>(this: &WeakEntity<Gallery>, cx: &mut App, f: impl FnOnce(&mut State) -> R) -> R {
    this.update(cx, |g, cx| {
        cx.notify();
        f(&mut g.table_view)
    })
    .unwrap_or_default()
}

fn combo(
    this: &WeakEntity<Gallery>,
    id: &'static str,
    header: &'static str,
    items: &[&'static str],
    selected: usize,
    set: fn(&mut State, usize),
) -> ComboBox {
    let this = this.clone();
    ComboBox::new(id).header(header).items(items.iter().copied()).selected_index(Some(selected)).on_change(move |i: &usize, _, cx| {
        let i = *i;
        update(&this, cx, |s| set(s, i))
    })
}

/// A switch with its header and its off and on texts.
fn toggle(this: &WeakEntity<Gallery>, id: &'static str, text: [&'static str; 3], on: bool, set: fn(&mut State, bool)) -> ToggleSwitch {
    let this = this.clone();
    ToggleSwitch::new(id).header(text[0]).off_content(text[1]).on_content(text[2]).checked(on).on_click(move |on, _, cx| {
        let on = *on;
        update(&this, cx, |s| set(s, on))
    })
}

fn act(id: &'static str, label: &'static str, table: &Entity<TableViewState>, f: fn(&mut TableViewState, &mut Context<TableViewState>)) -> Button {
    let table = table.clone();
    Button::new(id).label(label).on_click(move |_, _, cx| table.update(cx, f))
}

/// StackPanel Spacing="12"
fn stack() -> Div {
    div().w_full().flex().flex_col().gap(px(12.))
}

fn options() -> Div {
    div().flex().flex_col().items_start().gap(px(12.))
}

/// HorizontalAlignment="Left"
fn left(table: impl IntoElement) -> Div {
    div().w_full().flex().child(table)
}

fn key(item: &Item) -> SharedString {
    item.id.to_string().into()
}

fn id_column(width: f32) -> TableViewColumn<Item> {
    TableViewColumn::text("ID", key).width(px(width)).sort_by_key(|item: &Item| item.id)
}

fn name_column(width: f32) -> TableViewColumn<Item> {
    TableViewColumn::text("Name", |item: &Item| item.name.clone()).width(px(width))
}

fn category_column(width: f32) -> TableViewColumn<Item> {
    TableViewColumn::text("Category", |item: &Item| item.category.clone()).width(px(width))
}

fn value_column(width: f32) -> TableViewColumn<Item> {
    TableViewColumn::text("Value", |item: &Item| item.value.to_string().into()).width(px(width)).sort_by_key(|item: &Item| item.value)
}

const STAR: TableViewColumnWidth = TableViewColumnWidth::Star(1.);

fn flag(on: bool) -> String {
    if on { "True" } else { "False" }.into()
}

impl Gallery {
    pub(crate) fn table_view_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = &cx.entity().downgrade();
        if self.table_view.timer.is_none() && self.table_view.live_updates {
            self.table_view.timer = Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    let goes_on = this.update(cx, |g, cx| {
                        let goes_on = g.page.as_ref() == PAGE && g.table_view.live_updates;
                        if goes_on {
                            g.table_view.tick();
                            cx.notify();
                        } else {
                            g.table_view.timer = None;
                        }
                        goes_on
                    });
                    if !goes_on.unwrap_or(false) {
                        return;
                    }
                }
            }));
        }
        vec![
            self.basic_table(this, cx),
            self.grouped_table(this, cx),
            self.file_table(cx),
            self.custom_table(cx),
            self.header_table(cx),
            self.editing_table(this, cx),
            self.menu_table(this, cx),
            self.live_table(this, cx),
            self.presentation_table(this, cx),
        ]
    }

    fn basic_table(&self, this: &WeakEntity<Self>, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.table_view;
        let (sorted, selected) = (this.clone(), this.clone());
        let mode = [SelectionMode::Single, SelectionMode::None][s.basic_mode];
        let table = TableView::new("basic-table", s.basic.clone(), key)
            .column(id_column(80.).unsortable().can_resize(false).frozen(s.basic_frozen))
            .column(name_column(220.).sort_cycle(TableViewSortCycle::AscendingDescendingNone))
            .column(category_column(180.).sort_cycle(TableViewSortCycle::AscendingDescendingNone))
            .column(value_column(140.).sort_cycle(TableViewSortCycle::DescendingAscendingNone))
            .selection_mode(mode)
            .can_resize(s.basic_resize)
            .on_sorted(move |sort, _, cx| {
                let sort = sort.map(|(column, direction)| (column.clone(), direction));
                update(&sorted, cx, |s| s.basic_sort = sort);
            })
            .on_selection_change(move |key, _, cx| {
                let key = key.cloned();
                update(&selected, cx, |s| s.basic_selected = key);
            })
            .h(px(280.))
            .max_w(px(480.));
        let sort_status = match &s.basic_sort {
            Some((column, SortDirection::Ascending)) => format!("Sorted by {column}, ascending."),
            Some((column, SortDirection::Descending)) => format!("Sorted by {column}, descending."),
            None => "Rows are in source order.".into(),
        };
        let selection_status = match s.basic_selected.as_ref().filter(|_| s.basic_mode == 0) {
            Some(id) => format!("Selected: Item {id} (ID {id})."),
            None => "No row selected.".into(),
        };
        let example = stack()
            .child(body(
                "Bind a collection to ItemsSource and define its columns. Select a header to sort or a row to select it. Drag a header's edge to resize, or double-click the edge to fit the column to its content. Freeze the first column and scroll horizontally to keep ID visible.",
            ))
            .child(left(table))
            .child(body("ID cannot be sorted or resized. Value sorts largest first; the third click restores source order."))
            .child(body(sort_status))
            .child(body(selection_status));
        let options = options()
            .child(combo(this, "basic-table-mode", "Selection mode", &["Single", "None"], s.basic_mode, |s, i| s.basic_mode = i))
            .child(toggle(this, "basic-table-resize", ["Column resizing", "Disabled", "Enabled"], s.basic_resize, |s, on| s.basic_resize = on))
            .child(toggle(this, "basic-table-frozen", ["First column", "Scrollable", "Frozen"], s.basic_frozen, |s, on| s.basic_frozen = on));
        let subs = [
            ("SelectionMode", ["Single", "None"][s.basic_mode].to_string()),
            ("CanUserResizeColumns", flag(s.basic_resize)),
            ("FrozenEdge", if s.basic_frozen { "Leading" } else { "None" }.to_string()),
        ];
        let code = sample(include_str!("../../samples/TableViewBasic.txt"), &subs);
        self.example("table-view-basic", code, example, None, Some(options.into_any_element()), cx)
    }

    fn grouped_table(&self, this: &WeakEntity<Self>, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.table_view;
        let query = s.grouped_filter.read(cx).value().trim().to_lowercase();
        let table = TableView::new("grouped-table", s.grouped.clone(), key)
            .state(&s.grouped_table)
            .column(name_column(0.).width(STAR))
            .column(category_column(140.))
            .column(value_column(100.))
            .when(s.grouped_by == 1, |table| table.group_by("category", |item: &Item| item.category.clone()))
            .when(!query.is_empty(), |table| {
                table.filter(query.clone(), move |item: &Item| {
                    item.name.to_lowercase().contains(&query) || item.category.to_lowercase().contains(&query)
                })
            })
            .empty(|_, _| body("No items match the filter."))
            .selection_mode(SelectionMode::None)
            .can_sort(false)
            .can_resize(false)
            .h(px(320.))
            .max_w(px(480.));
        let example = stack()
            .child(body(
                "Use one TableViewSource to filter and group the same collection. Filter by name or category, then change the grouping without clearing the filter.",
            ))
            .child(left(TextBox::new(&s.grouped_filter).header("Filter by name or category").w(px(300.))))
            .child(left(table));
        let options = options()
            .child(combo(this, "grouped-table-by", "Group by", &["None", "Category"], s.grouped_by, |s, i| s.grouped_by = i))
            .child(act("grouped-table-expand", "Expand all groups", &s.grouped_table, TableViewState::expand_all_groups))
            .child(act("grouped-table-collapse", "Collapse all groups", &s.grouped_table, TableViewState::collapse_all_groups));
        let code = sample(include_str!("../../samples/TableViewFilteringGrouping.txt"), &[]);
        self.example("table-view-grouping", code, example, None, Some(options.into_any_element()), cx)
    }

    fn file_table(&self, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.table_view;
        let query = s.files_filter.read(cx).value().trim().to_lowercase();
        let table = TableView::new("file-table", s.files.clone(), |file: &File| file.id.to_string().into())
            .state(&s.files_table)
            .column(TableViewColumn::text("Name", |file: &File| file.name.into()).width(STAR).min_width(px(200.)))
            .column(TableViewColumn::text("Type", |file: &File| file.kind.into()).width(px(130.)))
            .column(TableViewColumn::text("Size", |file: &File| file.size.into()).width(px(90.)))
            .parent_by(|file: &File| file.parent.map(|id| id.to_string().into()))
            .when(!query.is_empty(), |table| table.filter(query.clone(), move |file: &File| file.name.to_lowercase().contains(&query)))
            .empty(|_, _| body("No files or folders match the filter."))
            .grid_lines(TableViewGridLines::Horizontal)
            .can_sort(false)
            .can_resize(false)
            .h(px(320.))
            .max_w(px(480.));
        let example = stack()
            .child(body(
                "Show a flat collection as nested rows by telling TableViewSource how each item finds its parent. Expand a row with its chevron or the Right arrow key; Left collapses it, and * expands everything below the focused row.",
            ))
            .child(left(table));
        let options = options()
            .w(px(240.))
            .child(TextBox::new(&s.files_filter).header("Filter by name").w_full())
            .child(act("file-table-expand", "Expand all rows", &s.files_table, TableViewState::expand_all_rows))
            .child(act("file-table-collapse", "Collapse all rows", &s.files_table, TableViewState::collapse_all_rows));
        let code = sample(include_str!("../../samples/TableViewHierarchy.txt"), &[]);
        self.example("table-view-hierarchy", code, example, None, Some(options.into_any_element()), cx)
    }

    fn custom_table(&self, cx: &mut Context<Self>) -> AnyElement {
        let caption = |text: SharedString| div().text_size(px(12.)).line_height(px(16.)).child(text);
        let item = TableViewColumn::new("Item", move |item: &Item, _, cx| {
            let secondary = cx.winui().color(keys::TEXT_FILL_COLOR_SECONDARY_BRUSH);
            let names = div()
                .child(div().line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).child(item.name.clone()))
                .child(caption(item.category.clone()).text_color(secondary));
            let picture = PersonPicture::new().diameter(px(32.)).display_name(item.name.clone());
            div().px(px(12.)).py(px(6.)).flex().items_center().gap(px(12.)).child(picture).child(names)
        });
        let status = TableViewColumn::new("Status", move |item: &Item, _, cx| {
            let t = cx.winui();
            let badge = caption(item.status().into())
                .px(px(8.))
                .py(px(4.))
                .bg(t.color(keys::SUBTLE_FILL_COLOR_SECONDARY_BRUSH))
                .rounded(t.radius(keys::CONTROL_CORNER_RADIUS));
            div().px(px(12.)).flex().items_center().child(badge)
        });
        let value = TableViewColumn::new("Value", |item: &Item, _, _| {
            div()
                .px(px(12.))
                .flex()
                .items_center()
                .gap(px(12.))
                .child(div().flex_1().child(ProgressBar::new(("custom-value", item.id)).maximum(100.).value(item.value as f64).w_full()))
                .child(div().w(px(32.)).flex().justify_end().child(item.value.to_string()))
        });
        let rating = TableViewColumn::new("Rating", |item: &Item, _, _| {
            let rating = RatingControl::new(("custom-rating", item.id)).value(Some(item.rating() as f32)).read_only(true);
            div().px(px(12.)).flex().items_center().justify_center().child(rating)
        });
        let table = TableView::new("custom-table", self.table_view.basic.clone(), key)
            .column(id_column(64.))
            .column(
                item.width(px(200.))
                    .sort_by_key(|item: &Item| item.name.clone())
                    .tooltip(|item: &Item| item.name.clone())
                    .header_tooltip("The item's name and category"),
            )
            .column(status.width(px(120.)).sort_by_key(|item: &Item| item.status()))
            .column(value.width(px(220.)).sort_by_key(|item: &Item| item.value))
            .column(rating.width(px(180.)).sort_by_key(|item: &Item| item.rating()))
            .grid_lines(TableViewGridLines::None)
            .selection_mode(SelectionMode::None)
            .can_resize(false)
            .h(px(340.))
            .max_w(px(900.));
        let example = stack()
            .child(body(
                "Combine a text column with custom cells: an avatar and two lines of text, a status badge, a progress bar, and a read-only rating. SortMemberPath lets template columns sort by their underlying values.",
            ))
            .child(left(table));
        let code = sample(include_str!("../../samples/TableViewCustomColumns.txt"), &[]);
        self.example("table-view-custom-cells", code, example, None, None, cx)
    }

    fn header_table(&self, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.winui();
        let background = t.color(keys::SUBTLE_FILL_COLOR_SECONDARY_BRUSH);
        let accent = t.color(keys::ACCENT_TEXT_FILL_COLOR_PRIMARY_BRUSH);
        let plain = |column: TableViewColumn<Item>| column.header_style(|style| style.bg(background).font_weight(FontWeight::NORMAL));
        let table = TableView::new("header-table", self.table_view.basic.clone(), key)
            .column(plain(id_column(80.)))
            .column(plain(name_column(160.)))
            .column(plain(category_column(120.)))
            .column(value_column(100.).header_style(|style| style.bg(background).text_color(accent).justify_end()))
            .selection_mode(SelectionMode::None)
            .can_resize(false)
            .h(px(240.))
            .max_w(px(480.));
        let code = sample(include_str!("../../samples/TableViewCustomHeaders.txt"), &[]);
        self.example("table-view-custom-headers", code, left(table), None, None, cx)
    }

    fn editing_table(&self, this: &WeakEntity<Self>, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.table_view;
        let commit = |set: fn(&mut Item, SharedString), required: bool| {
            let this = this.clone();
            move |item: &Item, text: &str, _: &mut Window, cx: &mut App| {
                let (id, text) = (item.id, SharedString::from(text.trim().to_string()));
                update(&this, cx, |s| {
                    s.name_missing = required && text.is_empty();
                    if !s.name_missing
                        && let Some(item) = Rc::make_mut(&mut s.editing).iter_mut().find(|item| item.id == id)
                    {
                        set(item, text);
                    }
                    !s.name_missing
                })
            }
        };
        let editing = this.clone();
        let table = TableView::new("editing-table", s.editing.clone(), key)
            .column(id_column(80.))
            .column(name_column(180.).on_commit(commit(|item, name| item.name = name, true)))
            .column(category_column(180.).on_commit(commit(|item, category| item.category = category, false)))
            .read_only(s.read_only)
            .on_editing(move |_, _, cx| update(&editing, cx, |s| s.name_missing = false))
            .can_sort(false)
            .can_resize(false)
            .w_full()
            .h(px(260.));
        let example = stack()
            .child(body(
                "Double-click a Name or Category cell, or press F2, to edit. Press Enter to save or Esc to cancel. ID is always read-only. Clear a name to try INotifyDataErrorInfo validation, or make the whole table read-only.",
            ))
            // a closed bar still takes its place between the gaps
            .child(div().when(s.name_missing, |d| {
                d.child(
                    InfoBar::new("editing-table-error")
                        .severity(InfoBarSeverity::Error)
                        .title("Invalid value")
                        .message("Name is required. Enter a name or press Esc to cancel the edit.")
                        .closable(false)
                        .open(true),
                )
            }))
            .child(table);
        let options = toggle(this, "editing-table-read-only", ["Read-only", "Editable", "Read-only"], s.read_only, |s, on| s.read_only = on);
        let code = sample(include_str!("../../samples/TableViewEditingCells.txt"), &[("IsReadOnly", flag(s.read_only))]);
        self.example("table-view-editing", code, example, None, Some(options.into_any_element()), cx)
    }

    fn menu_table(&self, this: &WeakEntity<Self>, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.table_view;
        let shown = |name: &'static str| !s.hidden.contains(&name);
        let last_column = s.hidden.len() == 2;
        let this = this.clone();
        let menu = move |target: TableViewTarget<Item>| {
            let run = |f: Box<dyn Fn(&mut State)>| {
                let this = this.clone();
                move |_: &mut Window, cx: &mut App| update(&this, cx, |s| f(s))
            };
            let copy = |label: &'static str, text: String| {
                let this = this.clone();
                MenuFlyoutItem::new(label).icon(COPY).on_click(move |_, cx| {
                    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text.clone()));
                    update(&this, cx, |s| s.menu_status = format!("Copied \"{text}\".").into());
                })
            };
            Some(match target {
                TableViewTarget::Cell { item, column: "Name" } => MenuFlyout::new().item(copy("Copy name", item.name.to_string())),
                TableViewTarget::Cell { item, .. } | TableViewTarget::Row { item } => {
                    let (id, name) = (item.id, item.name.clone());
                    let next = CATEGORIES.iter().position(|c| item.category == *c).map_or(CATEGORIES[0], |i| CATEGORIES[(i + 1) % 3]);
                    let removed = name.clone();
                    MenuFlyout::new()
                        .item(copy("Copy row", format!("{}\t{}\t{}\t{}", item.id, item.name, item.category, item.value)))
                        .item(MenuFlyoutItem::new("Move to next category").on_click(run(Box::new(move |s| {
                            if let Some(item) = Rc::make_mut(&mut s.menus).iter_mut().find(|item| item.id == id) {
                                item.category = next.into();
                            }
                            s.menu_status = format!("Moved {name} to {next}.").into();
                        }))))
                        .separator()
                        .item(MenuFlyoutItem::new("Remove").icon(DELETE).on_click(run(Box::new(move |s| {
                            s.menus = s.menus.iter().filter(|item| item.id != id).cloned().collect();
                            s.menu_status = format!("Removed {removed}.").into();
                        }))))
                }
                TableViewTarget::Header { column } => {
                    let column = *["Name", "Category", "Value"].iter().find(|c| **c == column)?;
                    MenuFlyout::new()
                        .item(MenuFlyoutItem::new(format!("Hide {column}")).disabled(last_column).on_click(run(Box::new(move |s| {
                            s.hidden.push(column);
                            s.menu_status = format!("Hid the {column} column.").into();
                        }))))
                        .item(MenuFlyoutItem::new("Show all columns").on_click(run(Box::new(|s| {
                            s.hidden.clear();
                            s.menu_status = "Showed all columns.".into();
                        }))))
                }
                TableViewTarget::Table => MenuFlyout::new().item(MenuFlyoutItem::new("Restore all items").on_click(run(Box::new(|s| {
                    s.menus = Item::list(5);
                    s.menu_status = "Restored all items.".into();
                })))),
            })
        };
        let table = TableView::new("menu-table", s.menus.clone(), key)
            .column(name_column(0.).width(STAR).visible(shown("Name")))
            .column(category_column(140.).visible(shown("Category")))
            .column(value_column(100.).visible(shown("Value")))
            .context_flyout(menu)
            .can_sort(false)
            .can_resize(false)
            .h(px(280.))
            .max_w(px(480.));
        let example = stack()
            .child(body(
                "Right-click, press Shift+F10, or press the Menu key on a Name cell, any other cell, or a column header. Each opens its own menu; empty space below the rows opens the table's menu.",
            ))
            .child(left(table));
        let code = sample(include_str!("../../samples/TableViewContextMenu.txt"), &[]);
        self.example("table-view-context-menus", code, example, Some(body(s.menu_status.clone()).into_any_element()), None, cx)
    }

    fn live_table(&self, this: &WeakEntity<Self>, cx: &mut Context<Self>) -> AnyElement {
        let s = &self.table_view;
        let (grouped, nested) = (matches!(s.live_mode, 1 | 3), s.live_mode >= 2);
        let table = TableView::new("live-table", s.live.clone(), |item: &LiveItem| item.id.to_string().into())
            .state(&s.live_table)
            .column(TableViewColumn::text("Name", |item: &LiveItem| item.name.into()).width(STAR).min_width(px(160.)))
            .column(
                TableViewColumn::text("Value", |item: &LiveItem| item.value.to_string().into())
                    .width(px(100.))
                    .sort_by_key(|item: &LiveItem| item.value)
                    .sorted(SortDirection::Descending),
            )
            .column(TableViewColumn::text("Change", LiveItem::change_text).width(px(110.)).sort_by_key(|item: &LiveItem| item.change))
            .when(grouped, |table| table.group_by("trend", |item: &LiveItem| item.trend().into()))
            .when(nested, |table| table.parent_by(|item: &LiveItem| item.parent.map(|id| id.to_string().into())))
            .when(s.live_filter, |table| table.filter("50", |item: &LiveItem| item.value >= 50))
            .live_shaping(s.live_shaping)
            .empty(|_, _| body("No values of 50 or more right now."))
            .h(px(360.))
            .max_w(px(480.));
        let example = stack()
            .child(body(
                "A timer changes a few values every second. With live shaping on, each change re-applies the sort, filter, grouping, and hierarchy: rows move, switch trend groups, and stay under their parent, and the selected row stays selected.",
            ))
            .child(left(table));
        let (chosen, state) = (this.clone(), s.live_table.clone());
        let shaping = ComboBox::new("live-table-mode")
            .header("Shaping")
            .items(["Flat", "Grouped by trend", "Hierarchy", "Grouped hierarchy"])
            .selected_index(Some(s.live_mode))
            .on_change(move |i: &usize, _, cx| {
                let i = *i;
                update(&chosen, cx, |s| s.live_mode = i);
                if i >= 2 {
                    state.update(cx, TableViewState::expand_all_rows);
                }
            });
        let options = options()
            .child(shaping)
            .child(toggle(this, "live-table-updates", ["Updates", "Paused", "Every second"], s.live_updates, |s, on| s.live_updates = on))
            .child(toggle(
                this,
                "live-table-shaping",
                ["Live shaping", "Rows stay in place", "Rows move as values change"],
                s.live_shaping,
                |s, on| s.live_shaping = on,
            ))
            .child(toggle(this, "live-table-filter", ["Filter", "All rows", "Values of 50 or more"], s.live_filter, |s, on| s.live_filter = on));
        let code = sample(include_str!("../../samples/TableViewLiveData.txt"), &[]);
        self.example("table-view-live", code, example, None, Some(options.into_any_element()), cx)
    }

    fn presentation_table(&self, this: &WeakEntity<Self>, cx: &mut Context<Self>) -> AnyElement {
        const DENSITIES: [&str; 3] = ["Compact", "Standard", "Comfortable"];
        const LINES: [&str; 4] = ["All", "Horizontal", "Vertical", "None"];
        let s = &self.table_view;
        let t = cx.winui();
        let (card, band) = (t.color(keys::CARD_BACKGROUND_FILL_COLOR_DEFAULT_BRUSH), t.color(keys::SUBTLE_FILL_COLOR_SECONDARY_BRUSH));
        use TableViewDensity::{Comfortable, Compact, Standard};
        use TableViewGridLines::{All, Horizontal, None as NoLines, Vertical};
        let table = TableView::new("presentation-table", if s.is_empty { s.none.clone() } else { s.many.clone() }, key)
            .column(id_column(80.))
            .column(name_column(180.))
            .column(category_column(140.))
            .column(value_column(100.))
            .density([Compact, Standard, Comfortable][s.density])
            .grid_lines([All, Horizontal, Vertical, NoLines][s.grid_lines])
            .row_background(card)
            .when(s.banding, |table| table.alternating_row_background(band))
            .empty(|_, cx| {
                let symbols = cx.winui().symbol_font();
                div()
                    .max_w(px(320.))
                    .p(px(32.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.))
                    .child(div().font_family(symbols).text_size(px(32.)).line_height(px(32.)).child("\u{e9d9}"))
                    .child(div().text_size(px(20.)).line_height(px(28.)).font_weight(FontWeight::SEMIBOLD).child("No items"))
                    .child(body("Turn off the empty-state option to restore 1,000 items.").text_center())
            })
            .selection_mode(SelectionMode::None)
            .can_sort(false)
            .can_resize(false)
            .w_full()
            .h(px(320.));
        let example = stack()
            .child(body(
                "Change density, grid lines, and row banding, or clear the collection to show EmptyTemplate. This table has 1,000 items; only rows near the viewport are realized.",
            ))
            .child(table);
        let options = options()
            .child(combo(this, "presentation-table-density", "Density", &DENSITIES, s.density, |s, i| s.density = i))
            .child(combo(this, "presentation-table-lines", "Grid lines", &LINES, s.grid_lines, |s, i| s.grid_lines = i))
            .child(toggle(this, "presentation-table-banding", ["Row banding", "Off", "Alternating rows"], s.banding, |s, on| s.banding = on))
            .child(toggle(this, "presentation-table-empty", ["Data", "1,000 items", "Empty state"], s.is_empty, |s, on| s.is_empty = on));
        let subs = [
            ("AlternatingRowBackground", if s.banding { "ThemeResource SubtleFillColorSecondaryBrush" } else { "x:Null" }.to_string()),
            ("Density", DENSITIES[s.density].to_string()),
            ("GridLinesVisibility", LINES[s.grid_lines].to_string()),
        ];
        let code = sample(include_str!("../../samples/TableViewPresentation.txt"), &subs);
        self.example("table-view-presentation", code, example, None, Some(options.into_any_element()), cx)
    }
}
