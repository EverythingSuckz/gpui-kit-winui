mod columns;
mod draw;
mod input;
mod shape;
mod state;

use std::cmp::Ordering;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{
    AnyElement, App, ElementId, Entity, Hsla, InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Refineable as _,
    RenderOnce, SharedString, StyleRefinement, Styled, Subscription, Window, px,
};

use crate::list_view::SelectionMode;
use crate::menu_flyout::MenuFlyout;
use crate::tokens::keys;
use crate::{ActiveWinUiTheme as _, flyout};
use crate::zoom::div;

pub use columns::TableViewColumnWidth;
pub use state::{SortDirection, TableViewState};

type Text<T> = Rc<dyn Fn(&T) -> SharedString>;
type Content = Rc<dyn Fn(&mut Window, &mut App) -> AnyElement>;
type CellContent<T> = Rc<dyn Fn(&T, &mut Window, &mut App) -> AnyElement>;
type Passes<T> = Rc<dyn Fn(&T) -> bool>;
type ParentOf<T> = Rc<dyn Fn(&T) -> Option<SharedString>>;
type Compare<T> = Rc<dyn Fn(&T, &T) -> Ordering>;
type Commit<T> = Rc<dyn Fn(&T, &str, &mut Window, &mut App) -> bool>;
type SortedHandler = Rc<dyn Fn(Option<(&SharedString, SortDirection)>, &mut Window, &mut App)>;
type EditingHandler = Rc<dyn Fn(&bool, &mut Window, &mut App)>;
type Menu<T> = Rc<dyn Fn(TableViewTarget<T>) -> Option<MenuFlyout>>;
type SelectionHandler = Rc<dyn Fn(Option<&SharedString>, &mut Window, &mut App)>;

/// The orders a header's clicks go through (`TableViewSortCycle`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TableViewSortCycle {
    #[default]
    AscendingDescending,
    AscendingDescendingNone,
    DescendingAscending,
    DescendingAscendingNone,
}

impl TableViewSortCycle {
    fn next(self, current: Option<SortDirection>) -> Option<SortDirection> {
        use SortDirection::{Ascending, Descending};
        let (first, second, clears) = match self {
            Self::AscendingDescending => (Ascending, Descending, false),
            Self::AscendingDescendingNone => (Ascending, Descending, true),
            Self::DescendingAscending => (Descending, Ascending, false),
            Self::DescendingAscendingNone => (Descending, Ascending, true),
        };
        match current {
            Some(current) if current == first => Some(second),
            Some(_) if clears => None,
            _ => Some(first),
        }
    }
}

/// `TableViewDensity`: rows at least 30, 40 or 48 high.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TableViewDensity {
    Compact,
    #[default]
    Standard,
    Comfortable,
}

/// `TableViewGridLinesVisibility`, for the rows; the header always has its lines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TableViewGridLines {
    #[default]
    All,
    Horizontal,
    Vertical,
    None,
}

/// What a [`TableView`]'s context menu was asked for on.
#[derive(Clone, Copy, Debug)]
pub enum TableViewTarget<'a, T> {
    Cell { item: &'a T, column: &'a str },
    /// A row beside its cells.
    Row { item: &'a T },
    Header { column: &'a str },
    /// The empty space under the rows.
    Table,
}

enum Cell<T> {
    Text(Text<T>),
    Element(CellContent<T>),
}

/// A column of a [`TableView`].
pub struct TableViewColumn<T> {
    id: SharedString,
    header: SharedString,
    header_content: Option<Content>,
    header_style: StyleRefinement,
    header_tooltip: Option<SharedString>,
    cell: Cell<T>,
    tooltip: Option<Text<T>>,
    compare: Option<Compare<T>>,
    sort_cycle: TableViewSortCycle,
    sorted: Option<SortDirection>,
    width: TableViewColumnWidth,
    min_width: f32,
    max_width: f32,
    can_resize: bool,
    frozen: bool,
    visible: bool,
    commit: Option<Commit<T>>,
}

impl<T: 'static> TableViewColumn<T> {
    fn with_cell(header: impl Into<SharedString>, cell: Cell<T>, compare: Option<Compare<T>>) -> Self {
        let header = header.into();
        Self {
            id: header.clone(),
            header,
            header_content: None,
            header_style: StyleRefinement::default(),
            header_tooltip: None,
            cell,
            tooltip: None,
            compare,
            sort_cycle: TableViewSortCycle::default(),
            sorted: None,
            width: TableViewColumnWidth::Px(columns::DEFAULT_WIDTH),
            min_width: columns::DEFAULT_MIN,
            max_width: f32::INFINITY,
            can_resize: true,
            frozen: false,
            visible: true,
            commit: None,
        }
    }

    /// A `TableViewTextColumn`. It sorts by its text; give a number column
    /// [`sort_by_key`](Self::sort_by_key).
    pub fn text(header: impl Into<SharedString>, text: impl Fn(&T) -> SharedString + 'static) -> Self {
        let text: Text<T> = Rc::new(text);
        let key = text.clone();
        let compare: Compare<T> = Rc::new(move |a, b| {
            let (a, b) = (key(a), key(b));
            a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(&b))
        });
        Self::with_cell(header, Cell::Text(text), Some(compare))
    }

    /// A `TableViewTemplateColumn`: cells of any content, with no padding of
    /// their own. It sorts once it has a [`sort_by_key`](Self::sort_by_key).
    pub fn new<E: IntoElement>(header: impl Into<SharedString>, cell: impl Fn(&T, &mut Window, &mut App) -> E + 'static) -> Self {
        Self::with_cell(header, Cell::Element(Rc::new(move |item, window, cx| cell(item, window, cx).into_any_element())), None)
    }

    /// What handlers and [`TableViewState`] call the column: its header, unless set here.
    pub fn id(mut self, id: impl Into<SharedString>) -> Self {
        self.id = id.into();
        self
    }

    /// Any content in place of the header's text.
    pub fn header_content<E: IntoElement>(mut self, content: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        self.header_content = Some(Rc::new(move |window, cx| content(window, cx).into_any_element()));
        self
    }

    /// `HeaderStyle`: background, text colour and weight, `justify_end()` for
    /// a right-aligned header.
    pub fn header_style(mut self, style: impl FnOnce(StyleRefinement) -> StyleRefinement) -> Self {
        self.header_style = style(self.header_style);
        self
    }

    /// `HeaderToolTip`.
    pub fn header_tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.header_tooltip = Some(text.into());
        self
    }

    /// `CellToolTipBinding`.
    pub fn tooltip(mut self, text: impl Fn(&T) -> SharedString + 'static) -> Self {
        self.tooltip = Some(Rc::new(text));
        self
    }

    /// `SortMemberPath`: what the column sorts by.
    pub fn sort_by_key<K: Ord>(mut self, key: impl Fn(&T) -> K + 'static) -> Self {
        self.compare = Some(Rc::new(move |a, b| key(a).cmp(&key(b))));
        self
    }

    /// `CanSort="False"`.
    pub fn unsortable(mut self) -> Self {
        self.compare = None;
        self
    }

    pub fn sort_cycle(mut self, cycle: TableViewSortCycle) -> Self {
        self.sort_cycle = cycle;
        self
    }

    /// The table starts out sorted by this column.
    pub fn sorted(mut self, direction: SortDirection) -> Self {
        self.sorted = Some(direction);
        self
    }

    /// 120 by default.
    pub fn width(mut self, width: impl Into<TableViewColumnWidth>) -> Self {
        self.width = width.into();
        self
    }

    pub fn min_width(mut self, width: Pixels) -> Self {
        self.min_width = width.as_f32();
        self
    }

    pub fn max_width(mut self, width: Pixels) -> Self {
        self.max_width = width.as_f32();
        self
    }

    pub fn can_resize(mut self, can_resize: bool) -> Self {
        self.can_resize = can_resize;
        self
    }

    /// `FrozenEdge="Leading"`, for the first columns: they stay in place while
    /// the others scroll sideways, and can't be resized.
    pub fn frozen(mut self, frozen: bool) -> Self {
        self.frozen = frozen;
        self
    }

    /// `Visibility`.
    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// Makes a text column's cells editable: a double click or F2 opens a text
    /// box. `commit` stores the new text; returning false (it isn't valid)
    /// keeps the box open.
    pub fn on_commit(mut self, commit: impl Fn(&T, &str, &mut Window, &mut App) -> bool + 'static) -> Self {
        self.commit = Some(Rc::new(commit));
        self
    }
}

/// A WinUI 3 TableView: rows of cells under column headers that sort, resize
/// and freeze, with filtering, grouping, nesting, editing and context menus.
/// Only the rows in view are built. All rows are as high as the first one needs.
#[derive(IntoElement)]
pub struct TableView<T: 'static> {
    id: ElementId,
    items: Rc<[T]>,
    key: Text<T>,
    columns: Vec<TableViewColumn<T>>,
    state: Option<Entity<TableViewState>>,
    filter: Option<(SharedString, Passes<T>)>,
    group: Option<(SharedString, Text<T>)>,
    parent: Option<ParentOf<T>>,
    live_shaping: bool,
    mode: SelectionMode,
    density: TableViewDensity,
    grid_lines: TableViewGridLines,
    row_background: Option<Hsla>,
    alternating_row_background: Option<Hsla>,
    empty: Option<Content>,
    headers: bool,
    read_only: bool,
    can_sort: bool,
    can_resize: bool,
    on_sorted: Option<SortedHandler>,
    on_selection_change: Option<SelectionHandler>,
    on_editing: Option<EditingHandler>,
    context_flyout: Option<Menu<T>>,
    style: StyleRefinement,
}

impl<T: 'static> TableView<T> {
    /// `key` names an item for as long as it exists: selection, expansion and
    /// the rows' motion follow it.
    pub fn new(id: impl Into<ElementId>, items: impl Into<Rc<[T]>>, key: impl Fn(&T) -> SharedString + 'static) -> Self {
        Self {
            id: id.into(),
            items: items.into(),
            key: Rc::new(key),
            columns: Vec::new(),
            state: None,
            filter: None,
            group: None,
            parent: None,
            live_shaping: true,
            mode: SelectionMode::Single,
            density: TableViewDensity::default(),
            grid_lines: TableViewGridLines::default(),
            row_background: None,
            alternating_row_background: None,
            empty: None,
            headers: true,
            read_only: false,
            can_sort: true,
            can_resize: true,
            on_sorted: None,
            on_selection_change: None,
            on_editing: None,
            context_flyout: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn column(mut self, column: TableViewColumn<T>) -> Self {
        self.columns.push(column);
        self
    }

    pub fn columns(mut self, columns: impl IntoIterator<Item = TableViewColumn<T>>) -> Self {
        self.columns.extend(columns);
        self
    }

    /// Keeps the table's state with the caller, who can sort, expand and select through it.
    pub fn state(mut self, state: &Entity<TableViewState>) -> Self {
        self.state = Some(state.clone());
        self
    }

    /// Shows the items `passes` lets through. `criterion` names the filter:
    /// the table filters again when it changes, so give it the text searched for.
    pub fn filter(mut self, criterion: impl Into<SharedString>, passes: impl Fn(&T) -> bool + 'static) -> Self {
        self.filter = Some((criterion.into(), Rc::new(passes)));
        self
    }

    /// Groups rows under expandable headers. `name` names the grouping, as `filter`'s criterion does.
    pub fn group_by(mut self, name: impl Into<SharedString>, group: impl Fn(&T) -> SharedString + 'static) -> Self {
        self.group = Some((name.into(), Rc::new(group)));
        self
    }

    /// Nests every item under the one whose key `parent` gives.
    pub fn parent_by(mut self, parent: impl Fn(&T) -> Option<SharedString> + 'static) -> Self {
        self.parent = Some(Rc::new(parent));
        self
    }

    /// `IsLiveShaping`: whether rows move as their items' values change. Off,
    /// they stay in place until the next sort, filter or grouping.
    pub fn live_shaping(mut self, live: bool) -> Self {
        self.live_shaping = live;
        self
    }

    /// `Single`, or `None`; a table has no multiple selection.
    pub fn selection_mode(mut self, mode: SelectionMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn density(mut self, density: TableViewDensity) -> Self {
        self.density = density;
        self
    }

    pub fn grid_lines(mut self, lines: TableViewGridLines) -> Self {
        self.grid_lines = lines;
        self
    }

    pub fn row_background(mut self, color: impl Into<Hsla>) -> Self {
        self.row_background = Some(color.into());
        self
    }

    /// The background of every second row.
    pub fn alternating_row_background(mut self, color: impl Into<Hsla>) -> Self {
        self.alternating_row_background = Some(color.into());
        self
    }

    /// `EmptyTemplate`: shown when there are no rows.
    pub fn empty<E: IntoElement>(mut self, content: impl Fn(&mut Window, &mut App) -> E + 'static) -> Self {
        self.empty = Some(Rc::new(move |window, cx| content(window, cx).into_any_element()));
        self
    }

    /// `HeadersVisibility`.
    pub fn headers(mut self, visible: bool) -> Self {
        self.headers = visible;
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    /// `CanUserSortColumns`.
    pub fn can_sort(mut self, can_sort: bool) -> Self {
        self.can_sort = can_sort;
        self
    }

    /// `CanUserResizeColumns`.
    pub fn can_resize(mut self, can_resize: bool) -> Self {
        self.can_resize = can_resize;
        self
    }

    /// The column and direction after the user sorts, `None` back in the items' own order.
    pub fn on_sorted(mut self, handler: impl Fn(Option<(&SharedString, SortDirection)>, &mut Window, &mut App) + 'static) -> Self {
        self.on_sorted = Some(Rc::new(handler));
        self
    }

    /// The selected item's key.
    pub fn on_selection_change(mut self, handler: impl Fn(Option<&SharedString>, &mut Window, &mut App) + 'static) -> Self {
        self.on_selection_change = Some(Rc::new(handler));
        self
    }

    /// `BeginningEdit` (true), and an edit committed or cancelled (false).
    pub fn on_editing(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_editing = Some(Rc::new(handler));
        self
    }

    /// The menu for a right click, Shift+F10 or the Menu key on `target`, if it has one.
    pub fn context_flyout(mut self, menu: impl Fn(TableViewTarget<T>) -> Option<MenuFlyout> + 'static) -> Self {
        self.context_flyout = Some(Rc::new(menu));
        self
    }
}

impl<T: 'static> Styled for TableView<T> {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// Draws the table's view again when a state the caller holds changes.
struct Watch {
    state: Entity<TableViewState>,
    _subscription: Subscription,
}

impl<T: 'static> TableView<T> {
    fn child_id(&self, name: impl Into<SharedString>) -> ElementId {
        ElementId::NamedChild(Arc::new(self.id.clone()), name.into())
    }

    fn table_state(&self, window: &mut Window, cx: &mut App) -> Entity<TableViewState> {
        let Some(state) = self.state.clone() else {
            return window.use_keyed_state(self.child_id("winui-table"), cx, |_, cx| TableViewState::new(cx));
        };
        let watch = |cx: &mut gpui_kit::Context<Watch>| Watch {
            state: state.clone(),
            _subscription: cx.observe(&state, |_, _, cx| cx.notify()),
        };
        let held = window.use_keyed_state(self.child_id("winui-table-watch"), cx, |_, cx| watch(cx));
        if held.read(cx).state != state {
            held.update(cx, |held, cx| *held = watch(cx));
        }
        state
    }

    fn find(&self, key: &SharedString) -> Option<&T> {
        self.items.iter().find(|item| &(self.key)(item) == key)
    }

    fn column_named(&self, id: &str) -> Option<&TableViewColumn<T>> {
        self.columns.iter().find(|c| c.id == id)
    }

    fn sortable(&self, column: &TableViewColumn<T>) -> bool {
        self.can_sort && column.compare.is_some()
    }

    fn editable(&self, column: &TableViewColumn<T>) -> bool {
        !self.read_only && column.commit.is_some() && matches!(column.cell, Cell::Text(_))
    }

    /// The open context menu, for the target it was opened on.
    fn menu(&self, state: &Entity<TableViewState>, window: &mut Window, cx: &mut App) -> Option<AnyElement> {
        let owner = self.child_id("context");
        let popup = flyout::state(&owner, window, cx);
        if !flyout::is_visible(&popup, cx) {
            return None;
        }
        let target = state.read(cx).menu.clone()?;
        let menu = self.menu_for(&target)?;
        flyout::popup(&owner, menu.into(), popup, window, cx)
    }
}

impl<T: 'static> RenderOnce for TableView<T> {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let style = std::mem::take(&mut self.style);
        let state = self.table_state(window, cx);
        self.reshape(&state, window, cx);
        let table = Rc::new(self);
        input::settle_edit(&table, &state, window, cx);
        input::open_asked(&table, &state, window, cx);
        let menu = table.menu(&state, window, cx);
        let focus = state.read(cx).focus.clone();
        let body = draw::body(&table, &state, window, cx);

        let t = cx.winui();
        let mut root = div()
            .id(table.id.clone())
            .track_focus(&focus)
            .relative()
            .flex()
            .flex_col()
            .font_family(t.font_family.clone())
            .text_size(px(t.number(keys::TABLE_VIEW_CELL_FONT_SIZE)))
            .line_height(px(draw::LINE))
            .text_color(t.color(keys::TABULAR_SURFACE_ROW_FOREGROUND_BRUSH))
            .bg(t.color(keys::TABULAR_SURFACE_ROW_BACKGROUND_BRUSH))
            .border_1()
            .border_color(t.color(keys::TABULAR_SURFACE_OUTER_BORDER_BRUSH))
            .rounded(t.radius(keys::CONTROL_CORNER_RADIUS))
            .child(body)
            .child(input::track_resize(&state))
            .children(menu);
        root = input::listen(root, &table, &state);
        root.style().refine(&style);
        root
    }
}
