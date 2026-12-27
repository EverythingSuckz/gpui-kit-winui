//! SelectorBar: a row of items with one selected, marked by an accent pill under it.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, ClickEvent, ElementId, InteractiveElement as _, IntoElement, ParentElement, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled, Window, px,
};

use crate::ActiveWinUiTheme as _;
use crate::tokens::keys;
use crate::visual::{CommonState, Ease, ScalarTrack, VisualState, motion_ms, track_pointer};
use crate::zoom::div;

type ChangeHandler = Rc<dyn Fn(&usize, &mut Window, &mut App)>;

/// ComboBoxItemScaleAnimationDuration: the pill grows and fades in over this.
const PILL_MS: u32 = 167;
/// KeySpline "0,0,0,1" on the pill's storyboard.
const PILL_EASE: Ease = Ease::Bezier([0., 0., 0., 1.]);
/// ScaleX of the selected pill, on its 4px base width.
const PILL_GROWN: f32 = 4.;
/// Segoe UI's line box at 14px, as in button.rs.
const TEXT_LINE_HEIGHT: f32 = 19.;
/// A SymbolIcon's 20px box; SelectorBarItemIconScale shrinks the glyph about its centre, not the box.
const ICON_BOX: f32 = 20.;

/// One `SelectorBarItem`: text, an optional glyph, and whether it can be picked.
pub struct SelectorBarItem {
    text: SharedString,
    icon: Option<SharedString>,
    disabled: bool,
}

impl SelectorBarItem {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self { text: text.into(), icon: None, disabled: false }
    }

    /// `Icon`: a Segoe Fluent Icons glyph before the text.
    pub fn icon(mut self, glyph: impl Into<SharedString>) -> Self {
        self.icon = Some(glyph.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// A WinUI 3 SelectorBar. The selection is held by the caller.
#[derive(IntoElement)]
pub struct SelectorBar {
    id: ElementId,
    items: Vec<SelectorBarItem>,
    selected: Option<usize>,
    on_change: Option<ChangeHandler>,
}

impl SelectorBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { id: id.into(), items: Vec::new(), selected: None, on_change: None }
    }

    pub fn item(mut self, item: SelectorBarItem) -> Self {
        self.items.push(item);
        self
    }

    pub fn items(mut self, items: impl IntoIterator<Item = SelectorBarItem>) -> Self {
        self.items.extend(items);
        self
    }

    pub fn selected_index(mut self, index: Option<usize>) -> Self {
        self.selected = index;
        self
    }

    /// `SelectionChanged`: the index of the item picked. Picking the selected item does nothing.
    pub fn on_change(mut self, handler: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

/// The foreground for an item in `common` state, per SelectorBarItem's visual states.
fn foreground_key(common: CommonState, selected: bool) -> &'static str {
    match (common, selected) {
        (CommonState::Disabled, _) => keys::SELECTOR_BAR_ITEM_FOREGROUND_DISABLED,
        (CommonState::Pressed, false) => keys::SELECTOR_BAR_ITEM_FOREGROUND_PRESSED,
        (CommonState::Pressed | CommonState::PointerOver, _) => keys::SELECTOR_BAR_ITEM_FOREGROUND_POINTER_OVER,
        (CommonState::Normal, true) => keys::SELECTOR_BAR_ITEM_FOREGROUND_SELECTED,
        (CommonState::Normal, false) => keys::SELECTOR_BAR_ITEM_FOREGROUND,
    }
}

/// Sets the scalar `key` to `value` at once, so the next selection animates from there.
fn snap(v: &mut VisualState, key: &'static str, value: f32, now: Instant) -> f32 {
    v.set_scalar(key, ScalarTrack { from: value, to: value, start: now, duration: Duration::ZERO, ease: Ease::Linear });
    value
}

impl RenderOnce for SelectorBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.winui();
        let [bar_l, bar_t, bar_r, bar_b] = t.edges(keys::SELECTOR_BAR_PADDING);
        let [pad_l, pad_t, pad_r, pad_b] = t.edges(keys::SELECTOR_BAR_ITEM_PADDING);
        let [icon_l, _, icon_r, _] = t.edges(keys::SELECTOR_BAR_ITEM_ICON_VISUAL_MARGIN);
        let spacing = t.number(keys::SELECTOR_BAR_ITEM_SPACING);
        let icon_scale = t.number(keys::SELECTOR_BAR_ITEM_ICON_SCALE);
        let pill_w = t.number(keys::SELECTOR_BAR_ITEM_PILL_WIDTH);
        let pill_h = t.number(keys::SELECTOR_BAR_ITEM_PILL_HEIGHT);
        let font = t.font_family.clone();
        let font_size = t.number(keys::CONTROL_CONTENT_THEME_FONT_SIZE);
        let symbol = t.symbol_font();

        let now = Instant::now();
        let pill_ms = motion_ms(PILL_MS, cx);
        let selected_index = self.selected;
        let on_change = self.on_change;
        let mut items = Vec::with_capacity(self.items.len());

        for (i, item) in self.items.into_iter().enumerate() {
            let selected = selected_index == Some(i);
            let id = ElementId::NamedChild(Arc::new(self.id.clone()), format!("item-{i}").into());
            let visual = VisualState::of(&id, window, cx);
            let common = visual.read(cx).common(item.disabled);

            let t = cx.winui();
            let fg_target = t.color(foreground_key(common, selected));
            let pill_target =
                t.color(if item.disabled { keys::SELECTOR_BAR_ITEM_DISABLED_PILL_FILL } else { keys::SELECTOR_BAR_ITEM_PILL_FILL });
            let (fg, pill_scale, pill_opacity, animating) = visual.update(cx, |v, _| {
                let fg = v.color("foreground", fg_target, 0, now);
                let (scale, opacity) = if selected {
                    (
                        v.scalar_to("pill-scale", PILL_GROWN, pill_ms, PILL_EASE, now),
                        v.scalar_to("pill-opacity", 1., pill_ms, PILL_EASE, now),
                    )
                } else {
                    (snap(v, "pill-scale", 1., now), snap(v, "pill-opacity", 0., now))
                };
                (fg, scale, opacity, v.animating(now))
            });
            if animating {
                window.request_animation_frame();
            }

            let icon = item.icon.map(|glyph| {
                div()
                    .ml(icon_l)
                    .mr(icon_r)
                    .w(px(ICON_BOX))
                    .h(px(ICON_BOX))
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_family(symbol.clone())
                    .text_size(px(ICON_BOX * icon_scale))
                    .line_height(px(ICON_BOX))
                    .text_color(fg)
                    .child(glyph)
            });
            let content =
                div().flex().flex_row().items_center().gap(px(spacing)).pl(pad_l).pt(pad_t).pr(pad_r).pb(pad_b).children(icon).child(
                    div()
                        .font_family(font.clone())
                        .text_size(px(font_size))
                        .line_height(px(TEXT_LINE_HEIGHT))
                        .text_color(fg)
                        .child(item.text),
                );
            // Width 4 with Stretch centres the pill, and ComboBoxItemPill scales it about its centre
            let pill_row = div().h(px(pill_h)).w_full().flex().justify_center().child(
                div()
                    .flex_none()
                    .w(px(pill_w * pill_scale))
                    .h(px(pill_h))
                    .rounded(px(1.))
                    .bg(pill_target)
                    .opacity(pill_opacity)
                    ,
            );
            let element = div().id(id).relative().flex().flex_col().child(content).child(pill_row);
            let element = track_pointer(element, &visual).when(!item.disabled, |d| {
                let on_change = on_change.clone();
                d.on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    if !selected && let Some(on_change) = on_change.as_ref() {
                        on_change(&i, window, cx);
                    }
                })
            });
            items.push(element.into_any_element());
        }

        div().id(self.id).flex().flex_row().pl(bar_l).pt(bar_t).pr(bar_r).pb(bar_b).children(items)
    }
}
