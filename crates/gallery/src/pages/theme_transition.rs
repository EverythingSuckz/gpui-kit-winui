//! WinUI Gallery's Theme Transitions page.
use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, SharedString, px, rgb};
use gpui_kit_winui::shapes::Ellipse;
use gpui_kit_winui::tokens::keys;
use gpui_kit_winui::{
    ActiveWinUiTheme as _, Button, ChildrenTransitions, ContentTransition, EntranceThemeTransition, ListView, Popup,
    PopupThemeTransition, RepositionThemeTransition,
};

use crate::{Gallery, body, family, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
pub(crate) struct State {
    // the keys of the first sample's rectangles, and the next one
    rectangles: Vec<usize>,
    next_rectangle: usize,
    middle: bool,
    refreshes: usize,
    rows: Vec<(usize, SharedString)>,
    next_row: usize,
    popup: bool,
}

impl State {
    pub(crate) fn new() -> Self {
        Self {
            rectangles: (0..5).collect(),
            next_rectangle: 5,
            middle: true,
            refreshes: 0,
            rows: (0..10).map(|i| (i, format!("Item {i}").into())).collect(),
            next_row: 10,
            popup: false,
        }
    }

    fn add_rectangles(&mut self, count: usize) {
        self.rectangles.extend(self.next_rectangle..self.next_rectangle + count);
        self.next_rectangle += count;
    }

    fn add_row(&mut self) {
        self.rows.push((self.next_row, format!("New Item {}", self.next_row).into()));
        self.next_row += 1;
    }

    fn delete_row(&mut self) {
        if !self.rows.is_empty() {
            self.rows.remove(0);
        }
    }
}

impl Gallery {
    pub(crate) fn theme_transition_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let button = |id: &'static str, label: &'static str, change: fn(&mut State)| {
            let this = this.clone();
            Button::new(id).label(label).on_click(move |_, _, cx: &mut App| {
                this.update(cx, |g, cx| {
                    change(&mut g.theme_transition);
                    cx.notify();
                })
                .ok();
            })
        };
        let options = |buttons: Vec<Button>| Some(div().flex().flex_col().gap(px(8.)).children(buttons).into_any_element());
        let state = &self.theme_transition;

        let mut rectangles = ChildrenTransitions::new("EntranceStackPanel")
            .w_full()
            .flex()
            .flex_wrap()
            .min_h(px(60.))
            .entrance(EntranceThemeTransition { staggering: true, ..Default::default() });
        for key in &state.rectangles {
            rectangles = rectangles.child(*key, div().size(px(50.)).m(px(5.)).bg(rgb(0xadd8e6)));
        }
        let entrance = self.example(
            "theme-entrance",
            sample(include_str!("../../samples/EntrancethemetransitionAddingItemsYour.txt"), &[]),
            rectangles,
            None,
            options(vec![
                button("EntranceAddOne", "Add one", |s| s.add_rectangles(1)),
                button("EntranceAddFive", "Add five", |s| s.add_rectangles(5)),
                button("EntranceClearButton", "Clear all", |s| s.rectangles.clear()),
            ]),
            cx,
        );

        let square = |color| div().size(px(75.)).m(px(5.)).bg(rgb(color));
        let mut squares = ChildrenTransitions::new("RepositionPanel")
            .flex()
            .reposition(RepositionThemeTransition::default())
            .child("left", square(0xff0000));
        if state.middle {
            squares = squares.child("middle", square(0x008000));
        }
        let reposition = self.example(
            "theme-reposition",
            sample(include_str!("../../samples/RepositionthemetransitionReactLayoutChanges.txt"), &[]),
            squares.child("right", square(0x0000ff)),
            None,
            options(vec![button("RepositionButton", "Reposition", |s| s.middle = !s.middle)]),
            cx,
        );

        let updated = state.refreshes > 0;
        let list = ContentTransition::new("ContentTransition", state.refreshes, move || {
            let name = if updated { "Updated content" } else { "Item" };
            ListView::new("ContentList").items((0..5).map(|i| format!("{name} {i}")))
        });
        let refresh = self.example(
            "theme-content",
            sample(include_str!("../../samples/ContentthemetransitionAnimateContentRefreshes.txt"), &[]),
            div().w_full().child(list),
            None,
            options(vec![button("ContentRefreshButton", "Refresh data", |s| s.refreshes += 1)]),
            cx,
        );

        let rows: Rc<[(usize, SharedString)]> = state.rows.clone().into();
        let keys = state.rows.iter().map(|(key, _)| *key).collect::<Vec<_>>();
        let list = ListView::new("AddRemoveListView").w_full().keyed_items(keys, move |i| rows[i].1.clone());
        let add_delete = self.example(
            "theme-add-delete",
            sample(include_str!("../../samples/AdddeletethemetransitionAnimateAddingRemoving.txt"), &[]),
            // the buttons keep the card's place when the list is empty
            div().w_full().flex_1().child(list),
            None,
            options(vec![
                button("AddButton", "Add", State::add_row),
                button("DeleteButton", "Delete", State::delete_row),
                button("AddDeleteButton", "Add and Del", |s| {
                    s.delete_row();
                    s.add_row();
                }),
            ]),
            cx,
        );

        let t = cx.winui();
        let circle = Ellipse::new(px(200.), px(200.))
            .fill(t.color(keys::FLYOUT_BACKGROUND_THEME_BRUSH))
            .stroke(t.color(keys::SYSTEM_CONTROL_FOREGROUND_CHROME_GRAY_BRUSH))
            .stroke_thickness(px(2.));
        let content = div().relative().w(px(248.)).h(px(200.)).child(div().absolute().left(px(24.)).top_0().child(circle)).child(
            div()
                .absolute()
                .inset_0()
                .px(px(24.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .child(body("This is a popup using PopupThemeTransition").w(px(176.)).m(px(12.)).text_center().font_family(family("Segoe UI")))
                .child(button("ClosePopupButton", "Close Popup", |s| s.popup = false)),
        );
        let example = div()
            .relative()
            .font_family(family("Consolas"))
            .child(button("ShowPopupButton", "Show Popup", |s| s.popup = true))
            .child(
                Popup::new("ExamplePopup")
                    .open(self.theme_transition.popup)
                    .horizontal_offset(px(-75.))
                    .vertical_offset(px(-75.))
                    .transition(PopupThemeTransition::default())
                    .child(content),
            );
        let popup = self.example(
            "theme-popup",
            sample(include_str!("../../samples/PopupthemetransitionAnimateOpeningClosing.txt"), &[]),
            example,
            None,
            None,
            cx,
        );
        vec![entrance, reposition, refresh, add_delete, popup]
    }
}
