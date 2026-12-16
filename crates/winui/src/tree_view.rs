use std::collections::HashSet;
use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Bounds, ElementId, Entity, FocusHandle, Hsla, InteractiveElement as _, IntoElement,
    ParentElement, Pixels, Refineable as _, RenderOnce, SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled,
    Window, canvas, div, px,
};

use crate::ActiveWinUiTheme as _;
use crate::checkbox::Checkbox;
use crate::list_view::SelectionMode;
use crate::tokens::keys;
use crate::visual::{CommonState, VisualState, track_pointer};

const INDENT: f32 = 16.;
// ExpandCollapseChevron: 14 either side of a 12px glyph box (8px glyph, padding 2)
const CHEVRON_PAD: f32 = 14.;
const GLYPH_BOX: f32 = 12.;
const GLYPH_SIZE: f32 = 8.;
const COLLAPSED_GLYPH: &str = "\u{e76c}";
const EXPANDED_GLYPH: &str = "\u{e70d}";
// MultiSelectCheckBox: 32 wide, 10 in
const CHECK_WIDTH: f32 = 32.;
const CHECK_MARGIN: f32 = 10.;
const INDICATOR: (f32, f32, f32) = (3., 16., 2.);
const DROP_LINE: f32 = 2.;

type IdsHandler = Rc<dyn Fn(&[SharedString], &mut Window, &mut App)>;
type IdHandler = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;
type MoveHandler = Rc<dyn Fn(&SharedString, TreeDrop, &mut Window, &mut App)>;

/// A node of a [`TreeView`]: its content and children, named by an id that
/// stays the same while the tree changes (expansion and selection follow it).
pub struct TreeViewNode {
    id: SharedString,
    content: AnyElement,
    children: Vec<TreeViewNode>,
    expanded: bool,
}

impl TreeViewNode {
    pub fn new(id: impl Into<SharedString>, content: impl IntoElement) -> Self {
        Self { id: id.into(), content: content.into_any_element(), children: Vec::new(), expanded: false }
    }

    pub fn children(mut self, children: impl IntoIterator<Item = TreeViewNode>) -> Self {
        self.children.extend(children);
        self
    }

    /// `IsExpanded` when the tree first shows the node.
    pub fn expanded(mut self, expanded: bool) -> Self {
        self.expanded = expanded;
        self
    }
}

/// Where a dragged node goes: among `parent`'s children (the roots for
/// `None`) at `index`, counted with the dragged node still in place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeDrop {
    pub parent: Option<SharedString>,
    pub index: usize,
}

/// A WinUI 3 TreeView: nodes in rows, indented by depth, with chevrons to
/// expand them and single or multiple (checkbox) selection.
#[derive(IntoElement)]
pub struct TreeView {
    id: ElementId,
    nodes: Vec<TreeViewNode>,
    mode: SelectionMode,
    on_selection_change: Option<IdsHandler>,
    on_item_invoked: Option<IdHandler>,
    on_move: Option<MoveHandler>,
    style: StyleRefinement,
}

impl TreeView {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            nodes: Vec::new(),
            mode: SelectionMode::Single,
            on_selection_change: None,
            on_item_invoked: None,
            on_move: None,
            style: StyleRefinement::default(),
        }
    }

    /// `RootNodes`.
    pub fn nodes(mut self, nodes: impl IntoIterator<Item = TreeViewNode>) -> Self {
        self.nodes.extend(nodes);
        self
    }

    /// `None`, `Single` or `Multiple` (check boxes; checking a node checks its subtree).
    pub fn selection_mode(mut self, mode: SelectionMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn on_selection_change(mut self, handler: impl Fn(&[SharedString], &mut Window, &mut App) + 'static) -> Self {
        self.on_selection_change = Some(Rc::new(handler));
        self
    }

    /// `ItemInvoked`: a click on a row (or Enter).
    pub fn on_item_invoked(mut self, handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_item_invoked = Some(Rc::new(handler));
        self
    }

    /// `CanDragItems` and `AllowDrop`: rows drag onto a node (becoming its
    /// last child) or between rows; the caller moves the node.
    pub fn on_move(mut self, handler: impl Fn(&SharedString, TreeDrop, &mut Window, &mut App) + 'static) -> Self {
        self.on_move = Some(Rc::new(handler));
        self
    }
}

impl Styled for TreeView {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// One shown row: a node with its place in the tree.
#[derive(Clone)]
struct Row {
    id: SharedString,
    depth: usize,
    parent: Option<SharedString>,
    index: usize,
    has_children: bool,
    expanded: bool,
}

/// The tree's shape, kept for selection and drops.
#[derive(Clone, Default)]
struct Shape {
    children: Vec<(Option<SharedString>, Vec<SharedString>)>,
}

impl Shape {
    fn children_of(&self, parent: Option<&SharedString>) -> &[SharedString] {
        self.children.iter().find(|(p, _)| p.as_ref() == parent).map_or(&[], |(_, c)| c.as_slice())
    }

    fn descendants(&self, id: &SharedString, out: &mut Vec<SharedString>) {
        for child in self.children_of(Some(id)) {
            out.push(child.clone());
            self.descendants(child, out);
        }
    }

    fn parent_of(&self, id: &SharedString) -> Option<Option<SharedString>> {
        self.children.iter().find(|(_, c)| c.contains(id)).map(|(p, _)| p.clone())
    }

    fn is_within(&self, id: &SharedString, ancestor: &SharedString) -> bool {
        let mut at = self.parent_of(id).flatten();
        while let Some(p) = at {
            if &p == ancestor {
                return true;
            }
            at = self.parent_of(&p).flatten();
        }
        false
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Check {
    Off,
    Partial,
    On,
}

/// A node's check box: its own mark for a leaf, else what its children add up to.
fn check_state(shape: &Shape, selected: &HashSet<SharedString>, id: &SharedString) -> Check {
    let children = shape.children_of(Some(id));
    if children.is_empty() {
        return if selected.contains(id) { Check::On } else { Check::Off };
    }
    let states: Vec<Check> = children.iter().map(|c| check_state(shape, selected, c)).collect();
    if states.iter().all(|s| *s == Check::On) {
        Check::On
    } else if states.iter().any(|s| *s != Check::Off) {
        Check::Partial
    } else {
        Check::Off
    }
}

/// Checking or unchecking a node marks its whole subtree, as ViewModel does.
fn toggle_check(shape: &Shape, selected: &mut HashSet<SharedString>, id: &SharedString) {
    let on = check_state(shape, selected, id) != Check::On;
    let mut subtree = vec![id.clone()];
    shape.descendants(id, &mut subtree);
    for node in subtree {
        if on {
            selected.insert(node);
        } else {
            selected.remove(&node);
        }
    }
}

struct TreeState {
    focus: FocusHandle,
    expanded: HashSet<SharedString>,
    seen: HashSet<SharedString>,
    selected: HashSet<SharedString>,
    current: Option<SharedString>,
    shape: Shape,
    rows: Vec<Row>,
    bounds: Vec<Bounds<Pixels>>,
    dragging: Option<SharedString>,
    over: Option<(usize, DropPlace)>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum DropPlace {
    Before,
    Into,
    After,
}

/// Where over a row of `height` a pointer `y` from its top drops: the outer
/// quarters go between rows, the middle into the node.
fn drop_place(y: f32, height: f32) -> DropPlace {
    if y < height / 4. {
        DropPlace::Before
    } else if y > height * 3. / 4. {
        DropPlace::After
    } else {
        DropPlace::Into
    }
}

/// The drop a place on `row` makes, or None where the node would land inside itself.
fn resolve_drop(state: &TreeState, row: usize, place: DropPlace) -> Option<TreeDrop> {
    let dragged = state.dragging.as_ref()?;
    let target = state.rows.get(row)?;
    let drop = match place {
        DropPlace::Into => TreeDrop { parent: Some(target.id.clone()), index: state.shape.children_of(Some(&target.id)).len() },
        DropPlace::After if target.expanded && target.has_children => TreeDrop { parent: Some(target.id.clone()), index: 0 },
        DropPlace::After => TreeDrop { parent: target.parent.clone(), index: target.index + 1 },
        DropPlace::Before => TreeDrop { parent: target.parent.clone(), index: target.index },
    };
    let inside = drop.parent.as_ref().is_some_and(|p| p == dragged || state.shape.is_within(p, dragged));
    (!inside).then_some(drop)
}

#[derive(Clone)]
pub struct TreeViewDrag {
    state: Entity<TreeState>,
    id: SharedString,
}

struct TreeDragPreview {
    label: AnyElementBuilder,
    opacity: f32,
    width: Pixels,
}

type AnyElementBuilder = Rc<dyn Fn() -> AnyElement>;

impl gpui_kit::Render for TreeDragPreview {
    fn render(&mut self, _: &mut Window, cx: &mut gpui_kit::Context<Self>) -> impl IntoElement {
        // drag previews are their own root: nothing above sets the font
        div().font_family(cx.winui().font_family.clone()).w(self.width).opacity(self.opacity).child((self.label)())
    }
}

struct RowLook {
    background: Hsla,
    foreground: Hsla,
    indicator: Option<Hsla>,
}

fn row_look(state: CommonState, selected: bool, cx: &App) -> RowLook {
    let t = cx.winui();
    use CommonState::*;
    let (bg, fg, indicator) = match (selected, state) {
        (false, Normal) => (keys::TREE_VIEW_ITEM_BACKGROUND, keys::TREE_VIEW_ITEM_FOREGROUND, None),
        (false, PointerOver) => (keys::TREE_VIEW_ITEM_BACKGROUND_POINTER_OVER, keys::TREE_VIEW_ITEM_FOREGROUND_POINTER_OVER, None),
        (false, Pressed) => (keys::TREE_VIEW_ITEM_BACKGROUND_PRESSED, keys::TREE_VIEW_ITEM_FOREGROUND_PRESSED, None),
        (false, Disabled) => (keys::TREE_VIEW_ITEM_BACKGROUND_DISABLED, keys::TREE_VIEW_ITEM_FOREGROUND_DISABLED, None),
        (true, Normal) => (
            keys::TREE_VIEW_ITEM_BACKGROUND_SELECTED,
            keys::TREE_VIEW_ITEM_FOREGROUND_SELECTED,
            Some(keys::TREE_VIEW_ITEM_SELECTION_INDICATOR_FOREGROUND),
        ),
        (true, PointerOver) => (
            keys::TREE_VIEW_ITEM_BACKGROUND_SELECTED_POINTER_OVER,
            keys::TREE_VIEW_ITEM_FOREGROUND_SELECTED_POINTER_OVER,
            Some(keys::TREE_VIEW_ITEM_SELECTION_INDICATOR_FOREGROUND_POINTER_OVER),
        ),
        (true, Pressed) => (
            keys::TREE_VIEW_ITEM_BACKGROUND_SELECTED_PRESSED,
            keys::TREE_VIEW_ITEM_FOREGROUND_SELECTED_PRESSED,
            Some(keys::TREE_VIEW_ITEM_SELECTION_INDICATOR_FOREGROUND_PRESSED),
        ),
        (true, Disabled) => (
            keys::TREE_VIEW_ITEM_BACKGROUND_SELECTED_DISABLED,
            keys::TREE_VIEW_ITEM_FOREGROUND_SELECTED_DISABLED,
            Some(keys::TREE_VIEW_ITEM_SELECTION_INDICATOR_FOREGROUND_DISABLED),
        ),
    };
    RowLook { background: t.color(bg), foreground: t.color(fg), indicator: indicator.map(|k| t.color(k)) }
}

/// The shown rows, their contents and the whole tree's shape.
#[derive(Default)]
struct Flat {
    shape: Shape,
    rows: Vec<Row>,
    contents: Vec<AnyElement>,
}

fn flatten(nodes: Vec<TreeViewNode>, depth: usize, parent: Option<SharedString>, state: &mut TreeState, out: &mut Flat, visible: bool) {
    let ids: Vec<SharedString> = nodes.iter().map(|n| n.id.clone()).collect();
    out.shape.children.push((parent.clone(), ids));
    for (index, node) in nodes.into_iter().enumerate() {
        if state.seen.insert(node.id.clone()) && node.expanded {
            state.expanded.insert(node.id.clone());
        }
        let expanded = state.expanded.contains(&node.id);
        let has_children = !node.children.is_empty();
        if visible {
            out.rows.push(Row { id: node.id.clone(), depth, parent: parent.clone(), index, has_children, expanded });
            out.contents.push(node.content);
        }
        flatten(node.children, depth + 1, Some(node.id.clone()), state, out, visible && expanded);
    }
}

impl RenderOnce for TreeView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.winui();
        let radius = t.radius(keys::CONTROL_CORNER_RADIUS);
        let [mx, my, _, _] = t.edges(keys::TREE_VIEW_ITEM_PRESENTER_MARGIN);
        let multi = self.mode == SelectionMode::Multiple;
        // TreeViewMultiSelectEnabled* states zero ContentPresenterGrid.Padding
        let [_, pt, _, pb] = if multi { [px(0.); 4] } else { t.edges(keys::TREE_VIEW_ITEM_PRESENTER_PADDING) };
        let content_min = t.number(keys::TREE_VIEW_ITEM_CONTENT_HEIGHT);
        let min_h = t.number(keys::TREE_VIEW_ITEM_MIN_HEIGHT);
        let check_min_h = t.number(keys::TREE_VIEW_ITEM_MULTI_SELECT_CHECK_BOX_MIN_HEIGHT);
        let font_size = t.number(keys::CONTROL_CONTENT_THEME_FONT_SIZE);
        let drag_opacity = t.number(keys::LIST_VIEW_ITEM_DRAG_THEME_OPACITY);
        let accent = t.color(keys::ACCENT_FILL_COLOR_DEFAULT_BRUSH);
        let focus_outer = t.color(keys::FOCUS_STROKE_COLOR_OUTER);
        let focus_inner = t.color(keys::FOCUS_STROKE_COLOR_INNER);
        let symbols = t.symbol_font();
        let selected_bg = t.color(keys::TREE_VIEW_ITEM_BACKGROUND_SELECTED);
        let drop_bg = t.color(keys::TREE_VIEW_ITEM_BACKGROUND_POINTER_OVER);

        let key = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), "tree".into());
        let tree = window.use_keyed_state(key, cx, |_, cx| TreeState {
            focus: cx.focus_handle(),
            expanded: HashSet::new(),
            seen: HashSet::new(),
            selected: HashSet::new(),
            current: None,
            shape: Shape::default(),
            rows: Vec::new(),
            bounds: Vec::new(),
            dragging: None,
            over: None,
        });
        if !cx.has_active_drag() && tree.read(cx).dragging.is_some() {
            tree.update(cx, |s, _| {
                s.dragging = None;
                s.over = None;
            });
        }
        let mut flat = Flat::default();
        tree.update(cx, |s, _| {
            flatten(self.nodes, 0, None, s, &mut flat, true);
            s.shape = flat.shape.clone();
            s.rows = flat.rows.clone();
            s.bounds.resize(flat.rows.len(), Bounds::default());
        });
        let Flat { shape, rows, contents } = flat;
        let focus = tree.read(cx).focus.clone();
        let keyboard_focus = focus.is_focused(window) && window.last_input_was_keyboard();
        let (selected, current, over, dragging) = {
            let s = tree.read(cx);
            (s.selected.clone(), s.current.clone(), s.over, s.dragging.clone())
        };
        let drop_target = over.and_then(|(row, place)| resolve_drop(tree.read(cx), row, place).map(|_| (row, place)));

        let report = {
            let on_change = self.on_selection_change.clone();
            move |state: &HashSet<SharedString>, window: &mut Window, cx: &mut App| {
                if let Some(handler) = on_change.as_ref() {
                    let mut ids: Vec<SharedString> = state.iter().cloned().collect();
                    ids.sort();
                    handler(&ids, window, cx);
                }
            }
        };

        let count = rows.len();
        let mut children: Vec<AnyElement> = Vec::with_capacity(count);
        for (i, (row, content)) in rows.iter().cloned().zip(contents).enumerate() {
            let row_id = ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), format!("row-{}", row.id).into());
            let visual = VisualState::of(&row_id, window, cx);
            let state = visual.read(cx).common(false);
            let check = multi.then(|| check_state(&shape, &selected, &row.id));
            let is_selected = match self.mode {
                SelectionMode::Multiple => check == Some(Check::On),
                SelectionMode::None => false,
                _ => selected.contains(&row.id),
            };
            let look = row_look(state, is_selected && !multi, cx);
            let multi_bg = (multi && is_selected).then_some(selected_bg);
            let indent = row.depth as f32 * INDENT;

            let chevron = {
                let tree = tree.clone();
                let id = row.id.clone();
                div()
                    .id("chevron")
                    .flex_none()
                    .h_full()
                    .flex()
                    .items_center()
                    .pl(px(if multi { 0. } else { CHEVRON_PAD }))
                    .pr(px(CHEVRON_PAD))
                    .child(
                        div()
                            .size(px(GLYPH_BOX))
                            .flex()
                            .items_center()
                            .justify_center()
                            .font_family(symbols.clone())
                            .text_size(px(GLYPH_SIZE))
                            .when(!row.has_children, |d| d.invisible())
                            .child(if row.expanded { EXPANDED_GLYPH } else { COLLAPSED_GLYPH }),
                    )
                    .when(row.has_children, |d| {
                        d.on_mouse_down(gpui_kit::MouseButton::Left, move |_, window, cx| {
                            tree.update(cx, |s, _| {
                                if !s.expanded.remove(&id) {
                                    s.expanded.insert(id.clone());
                                }
                            });
                            window.refresh();
                            cx.stop_propagation();
                        })
                    })
            };
            let check_box = check.map(|c| {
                let tree = tree.clone();
                let id = row.id.clone();
                let report = report.clone();
                div().flex_none().ml(px(CHECK_MARGIN)).w(px(CHECK_WIDTH)).flex().items_center().child(
                    Checkbox::new(ElementId::NamedChild(std::sync::Arc::new(self.id.clone()), format!("check-{}", row.id).into()))
                        .checked(c == Check::On)
                        .indeterminate(c == Check::Partial)
                        .min_w(px(CHECK_WIDTH))
                        .w(px(CHECK_WIDTH))
                        .min_h(px(check_min_h))
                        .on_click(move |_, window, cx| {
                            let next = tree.update(cx, |s, _| {
                                let shape = s.shape.clone();
                                toggle_check(&shape, &mut s.selected, &id);
                                s.selected.clone()
                            });
                            report(&next, window, cx);
                        }),
                )
            });
            let indicator = look.indicator.map(|color| {
                let (w, h, r) = INDICATOR;
                div().absolute().left_0().top_0().bottom_0().flex().items_center().child(div().w(px(w)).h(px(h)).rounded(px(r)).bg(color))
            });
            let ring = (keyboard_focus && current.as_ref() == Some(&row.id)).then(|| {
                div().absolute().inset_0().rounded(radius).shadow(crate::button::focus_ring(focus_outer, focus_inner))
            });
            let line = drop_target.filter(|(r, p)| *r == i && *p != DropPlace::Into).map(|(_, place)| {
                let line = div().absolute().left(px(indent)).right_0().h(px(DROP_LINE)).bg(accent);
                match place {
                    DropPlace::Before => line.top(px(-DROP_LINE / 2.)),
                    _ => line.bottom(px(-DROP_LINE / 2.)),
                }
            });
            let drop_into = drop_target == Some((i, DropPlace::Into));
            let probe = {
                let tree = tree.clone();
                canvas(
                    move |bounds, _, cx| {
                        tree.update(cx, |s, _| {
                            if s.dragging.is_none()
                                && let Some(b) = s.bounds.get_mut(i)
                            {
                                *b = bounds;
                            }
                        })
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0()
            };

            let click_tree = tree.clone();
            let click_id = row.id.clone();
            let mode = self.mode;
            let on_invoke = self.on_item_invoked.clone();
            let report_click = report.clone();
            let presenter = div()
                .id(row_id)
                .relative()
                .flex_1()
                .pt(pt)
                .pb(pb)
                .rounded(radius)
                .bg(if drop_into { drop_bg } else { look.background })
                .text_color(look.foreground)
                .text_size(px(font_size))
                .line_height(px(content_min))
                .child(probe)
                .children(indicator)
                .child(
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .pl(px(indent))
                        .rounded(radius)
                        .when_some(multi_bg, |d, bg| d.bg(bg))
                        .children(check_box)
                        .child(chevron)
                        .child(div().flex_1().min_h(px(content_min)).flex().items_center().child(content)),
                )
                .children(line)
                .children(ring)
                .on_click(move |_, window, cx| {
                    click_tree.update(cx, |s, _| s.current = Some(click_id.clone()));
                    if mode == SelectionMode::Single {
                        let next = click_tree.update(cx, |s, _| {
                            let changed = !(s.selected.len() == 1 && s.selected.contains(&click_id));
                            s.selected = HashSet::from([click_id.clone()]);
                            changed.then(|| s.selected.clone())
                        });
                        if let Some(next) = next {
                            report_click(&next, window, cx);
                        }
                    }
                    if let Some(handler) = on_invoke.as_ref() {
                        handler(&click_id, window, cx);
                    }
                });
            let presenter = match self.on_move.is_some() {
                true => {
                    let label_width = tree.read(cx).bounds.get(i).map(|b| b.size.width).unwrap_or_default();
                    let text = row.id.clone();
                    let fg = look.foreground;
                    presenter.on_drag(TreeViewDrag { state: tree.clone(), id: row.id.clone() }, move |drag, _, _, cx| {
                        drag.state.update(cx, |s, _| s.dragging = Some(drag.id.clone()));
                        let text = text.clone();
                        let label: AnyElementBuilder = Rc::new(move || {
                            div().px(px(12.)).py(px(6.)).text_size(px(14.)).text_color(fg).child(text.clone()).into_any_element()
                        });
                        cx.new(|_| TreeDragPreview { label, opacity: drag_opacity, width: label_width })
                    })
                }
                false => presenter,
            };
            let presenter = track_pointer(presenter, &visual);
            let presenter = match dragging.as_ref() == Some(&row.id) {
                true => presenter.opacity(drag_opacity),
                false => presenter,
            };
            // TreeViewItemPresenterMargin sits outside MinHeight; the slot is sized
            // whole so fractional device pixels don't round the margins away
            let slot = div().flex().flex_col().min_h(px(min_h) + my * 2.).px(mx).py(my).child(presenter);
            children.push(slot.into_any_element());
        }

        let key_tree = tree.clone();
        let on_invoke = self.on_item_invoked.clone();
        let mode = self.mode;
        let report_key = report.clone();
        let mut root = div()
            .id(self.id.clone())
            .track_focus(&focus)
            .relative()
            .flex()
            .flex_col()
            .children(children)
            .on_key_down(move |event, window, cx| {
                let s = key_tree.read(cx);
                if s.rows.is_empty() {
                    return;
                }
                let at = s.current.as_ref().and_then(|c| s.rows.iter().position(|r| &r.id == c)).unwrap_or(0);
                let row = s.rows[at].clone();
                let last = s.rows.len() - 1;
                let next = match event.keystroke.key.as_str() {
                    "up" => Some(at.saturating_sub(1)),
                    "down" => Some((at + 1).min(last)),
                    "right" if row.has_children && !row.expanded => {
                        key_tree.update(cx, |s, _| s.expanded.insert(row.id.clone()));
                        None
                    }
                    "right" if row.has_children => Some((at + 1).min(last)),
                    "left" if row.has_children && row.expanded => {
                        key_tree.update(cx, |s, _| s.expanded.remove(&row.id));
                        None
                    }
                    "left" => row.parent.as_ref().and_then(|p| s.rows.iter().position(|r| &r.id == p)),
                    "enter" => {
                        if let Some(handler) = on_invoke.as_ref() {
                            handler(&row.id, window, cx);
                        }
                        None
                    }
                    "space" if mode == SelectionMode::Multiple => {
                        let next = key_tree.update(cx, |s, _| {
                            let shape = s.shape.clone();
                            toggle_check(&shape, &mut s.selected, &row.id);
                            s.selected.clone()
                        });
                        report_key(&next, window, cx);
                        None
                    }
                    _ => return,
                };
                if let Some(next) = next {
                    let id = key_tree.read(cx).rows[next].id.clone();
                    key_tree.update(cx, |s, _| s.current = Some(id.clone()));
                    if mode == SelectionMode::Single {
                        let next = key_tree.update(cx, |s, _| {
                            s.selected = HashSet::from([id]);
                            s.selected.clone()
                        });
                        report_key(&next, window, cx);
                    }
                }
                cx.stop_propagation();
                window.refresh();
            });
        if self.on_move.is_some() {
            let move_tree = tree.clone();
            let drop_tree = tree.clone();
            let on_move = self.on_move.clone();
            root = root
                .on_drag_move(move |event: &gpui_kit::DragMoveEvent<TreeViewDrag>, window, cx| {
                    let drag = event.drag(cx).clone();
                    if drag.state != move_tree {
                        return;
                    }
                    let pointer = event.event.position;
                    let s = move_tree.read(cx);
                    let next = s.bounds.iter().position(|b| b.contains(&pointer)).map(|row| {
                        let b = s.bounds[row];
                        (row, drop_place((pointer.y - b.origin.y).as_f32(), b.size.height.as_f32()))
                    });
                    if s.over != next {
                        move_tree.update(cx, |s, _| s.over = next);
                        window.refresh();
                    }
                })
                .on_drop(move |drag: &TreeViewDrag, window, cx| {
                    if drag.state != drop_tree {
                        return;
                    }
                    let target = {
                        let s = drop_tree.read(cx);
                        s.over.and_then(|(row, place)| resolve_drop(s, row, place))
                    };
                    drop_tree.update(cx, |s, _| {
                        s.dragging = None;
                        s.over = None;
                        if let Some(t) = &target
                            && let Some(p) = &t.parent
                        {
                            s.expanded.insert(p.clone());
                        }
                    });
                    if let (Some(target), Some(handler)) = (target, on_move.as_ref()) {
                        handler(&drag.id, target, window, cx);
                    }
                });
        }
        root.style().refine(&self.style);
        root
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shape() -> Shape {
        let s = |v: &str| SharedString::from(v.to_string());
        Shape {
            children: vec![
                (None, vec![s("a"), s("b")]),
                (Some(s("a")), vec![s("a1"), s("a2")]),
                (Some(s("b")), vec![s("c")]),
                (Some(s("c")), vec![s("c1")]),
            ],
        }
    }

    #[test]
    fn checking_a_node_checks_its_subtree_and_parents_follow() {
        let shape = shape();
        let mut sel = HashSet::new();
        toggle_check(&shape, &mut sel, &"a1".into());
        assert_eq!(check_state(&shape, &sel, &"a".into()), Check::Partial);
        toggle_check(&shape, &mut sel, &"a2".into());
        assert_eq!(check_state(&shape, &sel, &"a".into()), Check::On);
        toggle_check(&shape, &mut sel, &"b".into());
        assert_eq!(check_state(&shape, &sel, &"c1".into()), Check::On);
        toggle_check(&shape, &mut sel, &"a".into());
        assert_eq!(check_state(&shape, &sel, &"a1".into()), Check::Off);
    }

    #[test]
    fn drop_places_split_a_row_in_quarters() {
        assert_eq!(drop_place(2., 32.), DropPlace::Before);
        assert_eq!(drop_place(16., 32.), DropPlace::Into);
        assert_eq!(drop_place(30., 32.), DropPlace::After);
        assert!(shape().is_within(&"c1".into(), &"b".into()));
        assert!(!shape().is_within(&"a1".into(), &"b".into()));
    }
}
