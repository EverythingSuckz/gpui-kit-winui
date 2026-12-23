//! TableView, driven through gpui's headless window.

use std::rc::Rc;

use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, SharedString, Styled as _, TestAppContext,
    VisualTestContext, Window, div, point, px,
};
use gpui_kit_winui::{SortDirection, TableView, TableViewColumn, TableViewState};

#[derive(Clone)]
struct File {
    id: usize,
    parent: Option<usize>,
    name: SharedString,
}

struct Files {
    items: Rc<[File]>,
    table: Entity<TableViewState>,
    selected: Option<SharedString>,
    nested: bool,
}

const HEADER: f32 = 41.;
const ROW: f32 = 41.;

impl Render for Files {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (this, selected) = (cx.entity().downgrade(), cx.entity().downgrade());
        let mut table = TableView::new("files", self.items.clone(), |f: &File| f.id.to_string().into())
            .state(&self.table)
            .column(TableViewColumn::text("Name", |f: &File| f.name.clone()).width(px(200.)).on_commit(move |f, text, _, cx| {
                let (id, name) = (f.id, text.to_string());
                !name.is_empty()
                    && this
                        .update(cx, |t, cx| {
                            Rc::make_mut(&mut t.items).iter_mut().find(|f| f.id == id).unwrap().name = name.into();
                            cx.notify();
                        })
                        .is_ok()
            }))
            .column(TableViewColumn::text("ID", |f: &File| f.id.to_string().into()).width(px(100.)))
            .on_selection_change(move |key, _, cx| {
                let key = key.cloned();
                selected.update(cx, |t, _| t.selected = key).unwrap();
            })
            .w(px(400.))
            .h(px(300.));
        if self.nested {
            table = table.parent_by(|f: &File| f.parent.map(|id| id.to_string().into()));
        }
        div().size_full().flex().flex_col().items_start().child(table)
    }
}

fn open(nested: bool, cx: &mut TestAppContext) -> (Entity<Files>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        gpui_kit_winui::init(cx);
        cx.set_reduce_motion(true);
    });
    let file = |id, parent, name: &str| File { id, parent, name: name.to_string().into() };
    let items: Rc<[File]> = [file(1, None, "music"), file(2, Some(1), "song"), file(3, None, "docs")].into();
    let (files, cx) = cx.add_window_view(|_, cx| Files { items, table: cx.new(TableViewState::new), selected: None, nested });
    cx.update(|window, _| window.activate_window());
    settle(cx);
    (files, cx)
}

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

fn click(x: f32, y: f32, cx: &mut VisualTestContext) {
    cx.simulate_click(point(px(x), px(y)), Default::default());
    settle(cx);
}

fn press(keys: &str, cx: &mut VisualTestContext) {
    cx.simulate_keystrokes(keys);
    settle(cx);
}

fn selected(files: &Entity<Files>, cx: &mut VisualTestContext) -> Option<String> {
    files.read_with(cx, |f, _| f.selected.as_ref().map(|key| key.to_string()))
}

#[gpui_kit::test]
fn a_header_sorts_and_the_selection_stays_with_its_item(cx: &mut TestAppContext) {
    let (files, cx) = open(false, cx);
    click(50., HEADER + ROW / 2., cx);
    assert_eq!(selected(&files, cx).as_deref(), Some("1"));
    click(50., HEADER / 2., cx);
    let sort = files.read_with(cx, |f, cx| f.table.read(cx).sort().map(|(c, d)| (c.to_string(), d)));
    assert_eq!(sort, Some(("Name".into(), SortDirection::Ascending)));
    assert_eq!(selected(&files, cx).as_deref(), Some("1"));
    // docs, music, song
    click(50., HEADER + ROW / 2., cx);
    assert_eq!(selected(&files, cx).as_deref(), Some("3"));
    press("end", cx);
    assert_eq!(selected(&files, cx).as_deref(), Some("2"));
    press("up", cx);
    assert_eq!(selected(&files, cx).as_deref(), Some("1"));
}

#[gpui_kit::test]
fn arrows_open_and_close_nested_rows(cx: &mut TestAppContext) {
    let (files, cx) = open(true, cx);
    click(250., HEADER + ROW / 2., cx);
    press("down", cx);
    assert_eq!(selected(&files, cx).as_deref(), Some("3"));
    press("up right down", cx);
    assert_eq!(selected(&files, cx).as_deref(), Some("2"));
    press("left left down", cx);
    assert_eq!(selected(&files, cx).as_deref(), Some("3"));
}

#[gpui_kit::test]
fn an_edit_stays_open_until_its_text_is_taken(cx: &mut TestAppContext) {
    let (files, cx) = open(false, cx);
    let editing = |files: &Entity<Files>, cx: &mut VisualTestContext| files.read_with(cx, |f, cx| f.table.read(cx).is_editing());
    click(50., HEADER + ROW / 2., cx);
    press("f2", cx);
    assert!(editing(&files, cx));
    press("backspace enter", cx);
    assert!(editing(&files, cx), "an empty name is refused");
    cx.simulate_input("films");
    press("enter", cx);
    assert!(!editing(&files, cx));
    assert_eq!(files.read_with(cx, |f, _| f.items[0].name.to_string()), "films");
    press("f2 backspace escape", cx);
    assert!(!editing(&files, cx));
    assert_eq!(files.read_with(cx, |f, _| f.items[0].name.to_string()), "films");
    // a click elsewhere commits
    press("f2", cx);
    cx.simulate_input("shows");
    click(250., HEADER + ROW * 1.5, cx);
    assert!(!editing(&files, cx));
    assert_eq!(files.read_with(cx, |f, _| f.items[0].name.to_string()), "shows");
}
