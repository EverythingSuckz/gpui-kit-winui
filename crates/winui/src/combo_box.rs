use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::base::actions::{SelectDown, SelectUp};
use gpui_kit::base::input::InputState;
use gpui_kit::base::{self, Disableable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, BoxShadow, DispatchPhase, ElementId, Entity, FocusHandle, Focusable as _, HitboxBehavior, Hsla, InteractiveElement as _, IntoElement, ParentElement, Pixels,
    Refineable as _, RenderOnce, SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled, Window,
    ScrollEvent, ScrollSource, anchored, canvas, deferred, point, px,
};

use crate::visual::focus_rect;
use crate::templates::{CONTROL, Look, Override, Overrides, Template, styles};
use crate::tokens::keys;
use crate::visual::{Chrome, Ease, VisualState, motion_ms, track_pointer};
use crate::zoom::div;

type ChangeHandler = Rc<dyn Fn(&usize, &mut Window, &mut App)>;
type SubmitHandler = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

// FlyoutBase's margin to the window edge
const POPUP_MARGIN: f32 = 8.;
// SplitOpenThemeAnimation: the list opens out from the selected item
const OPEN_MS: u32 = 250;
const OPEN_EASE: Ease = Ease::Bezier([0., 0., 0., 1.]);
// ComboBox's chevron is an AnimatedIcon; its FallbackIconSource glyph
const CHEVRON: &str = "\u{e70d}";
const LINE: f32 = 19.;

/// A WinUI 3 combo box: gpui-base's select for keyboard and accessibility,
/// `DefaultComboBoxStyle` and `DefaultComboBoxItemStyle` for the look. The
/// application owns the selection; the open state is kept per element.
#[derive(IntoElement)]
pub struct ComboBox {
    id: ElementId,
    items: Vec<SharedString>,
    selected: Option<usize>,
    placeholder: Option<SharedString>,
    header: Option<SharedString>,
    disabled: bool,
    style_name: &'static str,
    item_style_name: &'static str,
    overrides: Overrides,
    on_change: Option<ChangeHandler>,
    editable: Option<Entity<InputState>>,
    on_submit: Option<SubmitHandler>,
    style: StyleRefinement,
}

/// gpui-component's name for [`ComboBox`].
pub type Select = ComboBox;

impl ComboBox {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            items: Vec::new(),
            selected: None,
            placeholder: None,
            header: None,
            disabled: false,
            style_name: styles::DEFAULT_COMBO_BOX_STYLE,
            item_style_name: styles::DEFAULT_COMBO_BOX_ITEM_STYLE,
            overrides: Overrides::default(),
            on_change: None,
            editable: None,
            on_submit: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn items<T: Into<SharedString>>(mut self, items: impl IntoIterator<Item = T>) -> Self {
        self.items = items.into_iter().map(Into::into).collect();
        self
    }

    pub fn selected_index(mut self, index: Option<usize>) -> Self {
        self.selected = index;
        self
    }

    /// Text shown while nothing is selected.
    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = Some(placeholder.into());
        self
    }

    /// Text above the box.
    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Called with the chosen index when the user picks an item.
    pub fn on_change(mut self, handler: impl Fn(&usize, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    /// `IsEditable`: the box is a text field over `input`, with the chevron
    /// as a button at its right. Picking an item writes its text into `input`.
    pub fn editable(mut self, input: &Entity<InputState>) -> Self {
        self.editable = Some(input.clone());
        self
    }

    /// `TextSubmitted`: Enter in an editable box, with the typed text.
    pub fn on_text_submitted(mut self, handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static) -> Self {
        self.on_submit = Some(Rc::new(handler));
        self
    }

    pub fn template(mut self, style: &'static str) -> Self {
        self.style_name = style;
        self
    }

    pub fn item_template(mut self, style: &'static str) -> Self {
        self.item_style_name = style;
        self
    }

    /// Overrides one property of a template part (`Background`,
    /// `ContentPresenter`, `DropDownGlyph`, `PopupBorder`, ..., or
    /// [`CONTROL`]), in one state or all.
    pub fn override_part(mut self, state: Option<&str>, part: &str, prop: &str, value: Override) -> Self {
        self.overrides.set(state, part.to_string(), prop.to_string(), value);
        self
    }
}

impl Disableable for ComboBox {
    fn disabled(self, disabled: bool) -> Self {
        ComboBox::disabled(self, disabled)
    }
}

impl Styled for ComboBox {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

struct ComboState {
    open: bool,
    opened_at: Instant,
    highlighted: usize,
    keyboard: bool,
    width: Pixels,
    top: f32,
    height: f32,
    scroll: f32,
    focus: FocusHandle,
    content: FocusHandle,
}

impl ComboState {
    fn measure(&mut self, bounds: gpui_kit::Bounds<Pixels>) {
        self.width = bounds.size.width;
        self.top = bounds.origin.y.as_f32();
        self.height = bounds.size.height.as_f32();
    }

    fn set_open(&mut self, open: bool, selected: Option<usize>) {
        if open && !self.open {
            self.opened_at = Instant::now();
            self.highlighted = selected.unwrap_or(0);
            self.keyboard = false;
            self.scroll = 0.;
        }
        self.open = open;
    }
}

impl RenderOnce for ComboBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let template = Template::get(self.style_name).expect("unknown combo box template");
        let item_template = Template::get(self.item_style_name).expect("unknown combo box item template");
        let key = ElementId::NamedChild(Arc::new(self.id.clone()), "winui-combo".into());
        let combo = window.use_keyed_state(key, cx, |_, cx| ComboState {
            open: false,
            opened_at: Instant::now(),
            highlighted: 0,
            keyboard: false,
            width: px(0.),
            top: 0.,
            height: 0.,
            scroll: 0.,
            focus: cx.focus_handle(),
            content: cx.focus_handle(),
        });
        let visual = VisualState::of(&self.id, window, cx);
        let common = visual.read(cx).common(self.disabled);
        let overrides = (!self.overrides.is_empty()).then_some(&self.overrides);
        let focus = combo.read(cx).focus.clone();
        // FocusStates: Focused only for keyboard focus; a click gives PointerFocused
        let keyboard_focus = focus.is_focused(window) && window.last_input_was_keyboard();
        let mut states = vec![common.name()];
        if keyboard_focus {
            states.push("Focused");
        }
        let look = Look::new(template, &states, overrides, cx);
        let theme = look.theme.clone();

        let fill = look.color("Background", "Background");
        let stroke = look.stroke("Background", "BorderBrush");
        let widths = look.edges("Background", "BorderThickness");
        let radius = look.px("Background", "CornerRadius");
        let min_w = look.px("Background", "MinWidth");
        let min_h = px(theme.number(keys::COMBO_BOX_MIN_HEIGHT));
        let [pad_l, pad_t, pad_r, pad_b] = look.edges(CONTROL, "Padding");
        let fg = look.color("ContentPresenter", "Foreground");
        let glyph_fg = look.color("DropDownGlyph", "Foreground");
        let [_, _, glyph_right, _] = look.edges("DropDownGlyph", "Margin");
        let header_fg = look.color("HeaderContentPresenter", "Foreground");
        let [_, header_top, _, header_bottom] = look.edges("HeaderContentPresenter", "Margin");
        let placeholder_fg = theme.color(keys::COMBO_BOX_PLACE_HOLDER_FOREGROUND);
        let font_size = look.px(CONTROL, "FontSize");
        let font = theme.font_family.clone();
        let symbols = theme.symbol_font();
        let highlight = Chrome {
            fill: look.color("HighlightBackground", "Background"),
            stroke: look.stroke("HighlightBackground", "BorderBrush"),
            widths: look.edges("HighlightBackground", "BorderThickness"),
            radius: look.px("HighlightBackground", "CornerRadius"),
            inner_fill: false,
        };
        let [hl_l, hl_t, hl_r, hl_b] = look.edges("HighlightBackground", "Margin");
        let highlight_a = look.opacity("HighlightBackground");
        let pill_a = look.opacity("Pill");
        let [pill_margin_l, ..] = look.edges("Pill", "Margin");

        let now = Instant::now();
        let pressed = common.name() == "Pressed";
        // the AnimatedIcon nudges the chevron down while pressed; done by hand
        let chevron_ms = motion_ms(83, cx);
        let (nudge, mut animating) = visual.update(cx, |v, _| {
            let nudge = v.scalar_to("chevron", if pressed { 2. } else { 0. }, chevron_ms, Ease::Linear, now);
            (nudge, v.animating(now))
        });

        let c = combo.read(cx);
        let (open, opened_at, highlighted, keyboard, width) = (c.open, c.opened_at, c.highlighted, c.keyboard, c.width);
        let (box_top, box_h, scroll) = (c.top, c.height, c.scroll);
        let content = c.content.clone();
        let selected = self.selected.filter(|i| *i < self.items.len());
        let text = selected.map(|i| self.items[i].clone());

        let item_pad = item_template_padding(item_template, cx);
        let [item_margin_l, item_margin_t, item_margin_r, item_margin_b] =
            Look::new(item_template, &[], None, cx).edges("LayoutRoot", "Margin");
        let item_h = f32::from(item_pad[1] + item_pad[3]) + LINE;
        let row_h = item_h + f32::from(item_margin_t + item_margin_b);
        let [_, list_t, _, list_b] = theme.edges(keys::COMBO_BOX_DROPDOWN_CONTENT_MARGIN);
        let [popup_bl, popup_bt, popup_br, popup_bb] = theme.edges(keys::COMBO_BOX_DROPDOWN_BORDER_THICKNESS);
        let full_h = f32::from(popup_bt + list_t + list_b + popup_bb) + row_h * self.items.len() as f32;
        let anchor = selected.unwrap_or(0) as f32;
        let row_top = f32::from(popup_bt + list_t) + row_h * anchor;
        // line the selected item's text up with the box's
        let centred = f32::from(widths[1] + pad_t) - (row_top + f32::from(item_margin_t + item_pad[1]));
        // WinUI shifts a list that doesn't fit and scrolls only past the screen; here the window is the limit. An editable box opens below or above, never over its text
        let window_h = window.viewport_size().height.as_f32();
        let (lo, hi) = (POPUP_MARGIN - box_top, window_h - POPUP_MARGIN - box_top);
        let (view_top, view_h, base) = if self.editable.is_some() {
            let (below, above) = (hi - box_h, -lo);
            let view_h = full_h.min(below.max(above)).max(row_h);
            let view_top = if full_h <= below || below >= above { box_h } else { -view_h };
            (view_top, view_h, (view_h - row_h - row_top).min(0.))
        } else {
            let view_h = full_h.min(hi - lo).max(row_h);
            let view_top = centred.min(hi - view_h).max(lo);
            (view_top, view_h, centred - view_top)
        };
        let scroll_range = (view_h - full_h - base).min(0.)..=(-base).max(0.);
        let content_top = (base + scroll.clamp(*scroll_range.start(), *scroll_range.end())).clamp(view_h - full_h, 0.);
        let popup_top = view_top;

        let reveal_ms = motion_ms(OPEN_MS, cx);
        let t = if reveal_ms == 0 {
            1.
        } else {
            (now.saturating_duration_since(opened_at).as_secs_f32() / Duration::from_millis(reveal_ms as u64).as_secs_f32())
                .min(1.)
        };
        if open && t < 1. {
            animating = true;
        }
        if animating {
            window.request_animation_frame();
        }
        let eased = OPEN_EASE.apply(t);
        let clip_top = row_top * (1. - eased);
        let clip_h = row_h + (full_h - row_h) * eased;

        let popup = open.then(|| {
            let shadow_a = if theme.is_dark() { 0.26 } else { 0.14 };
            // the popup is at least the box's width and grows to fit its widest item
            let font = gpui_kit::font(theme.font_family.clone());
            let widest = self
                .items
                .iter()
                .map(|label| {
                    let run = gpui_kit::TextRun {
                        len: label.len(),
                        font: font.clone(),
                        color: Hsla::default(),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    window.text_system().shape_line(label.clone(), px(14.), &[run], None).width
                })
                .fold(px(0.), Pixels::max);
            let popup_w = width.max(min_w).max(
                widest + item_pad[0] + item_pad[2] + item_margin_l + item_margin_r + popup_bl + popup_br + px(1.),
            );
            crate::visual::on_deactivate(&self.id, window, cx, {
                let combo = combo.clone();
                move |_, cx| {
                    combo.update(cx, |c, cx| {
                        c.open = false;
                        cx.notify();
                    })
                }
            });
            let items = self.items.iter().enumerate().map(|(i, label)| {
                let id = ElementId::NamedChild(Arc::new(self.id.clone()), format!("item-{i}").into());
                let item_visual = VisualState::of(&id, window, cx);
                let common = item_visual.read(cx).common(false);
                let state = match (Some(i) == selected, common.name()) {
                    (false, name) => name.to_string(),
                    (true, "Normal") => "Selected".to_string(),
                    (true, name) => format!("Selected{name}"),
                };
                let look = Look::new(item_template, &[&state], None, cx);
                let (pill_ms, pill_ease) = look.timing("PillTransform", "ScaleY");
                let pill_target = look.number("PillTransform", "ScaleY").unwrap_or(1.);
                let pill_a = look.opacity("Pill");
                let item_radius = look.px(CONTROL, "CornerRadius");
                let item_bg = look.color("LayoutRoot", "Background");
                let item_fg = look.color("ContentPresenter", "Foreground");
                let pill_ms = motion_ms(pill_ms, cx);
                let pill_scale = item_visual.update(cx, |v, _| v.scalar_to("pill", pill_target, pill_ms, pill_ease, now));
                if item_visual.read(cx).animating(now) {
                    window.request_animation_frame();
                }
                let pill_h = theme.number(keys::COMBO_BOX_ITEM_PILL_HEIGHT) * pill_scale;
                let pill_w = px(theme.number(keys::COMBO_BOX_ITEM_PILL_WIDTH));
                let pick = {
                    let combo = combo.clone();
                    let on_change = self.on_change.clone();
                    let focus = focus.clone();
                    let editable = self.editable.clone();
                    let label = label.clone();
                    move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut App| {
                        combo.update(cx, |c, cx| {
                            c.open = false;
                            cx.notify();
                        });
                        focus.focus(window, cx);
                        if let Some(input) = editable.as_ref() {
                            let label = label.clone();
                            input.update(cx, |s, cx| s.set_value(label, window, cx));
                        }
                        if let Some(on_change) = on_change.as_ref() {
                            on_change(&i, window, cx);
                        }
                    }
                };
                let hover = combo.clone();
                let row = div()
                    .id(id)
                    .relative()
                    .flex()
                    .items_center()
                    .h(px(item_h))
                    .ml(item_margin_l)
                    .mt(item_margin_t)
                    .mr(item_margin_r)
                    .mb(item_margin_b)
                    .pl(item_pad[0])
                    .pr(item_pad[2])
                    .rounded(item_radius)
                    .bg(item_bg)
                    .text_color(item_fg)
                    .when(keyboard && i == highlighted, |d| d.child(focus_rect([px(3.); 4], item_radius + px(3.), cx)))
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .top(px((item_h - pill_h) / 2.))
                            .w(pill_w)
                            .h(px(pill_h))
                            .rounded(pill_w / 2.)
                            .bg(theme.color(keys::COMBO_BOX_ITEM_PILL_FILL_BRUSH))
                            .opacity(pill_a),
                    )
                    .child(label.clone())
                    .on_mouse_move(move |_, _, cx| {
                        hover.update(cx, |c, cx| {
                            if c.highlighted != i || c.keyboard {
                                c.highlighted = i;
                                c.keyboard = false;
                                cx.notify();
                            }
                        });
                    })
                    .on_click(pick);
                track_pointer(row, &item_visual)
            });
            let close = combo.clone();
            let wheel = combo.clone();
            let up = combo.clone();
            let down = combo.clone();
            let count = self.items.len();
            // a column, so item margins don't collapse (row_h counts both)
            let list = div()
                .id("winui-combo-popup")
                .track_focus(&content)
                .flex()
                .flex_col()
                .absolute()
                .left_0()
                .top(px(-clip_top))
                .w_full()
                .h(px(full_h))
                .pl(popup_bl)
                .pt(popup_bt + list_t)
                .pr(popup_br)
                .pb(popup_bb + list_b)
                .rounded(theme.radius(keys::OVERLAY_CORNER_RADIUS))
                .bg(theme.color(keys::COMBO_BOX_DROP_DOWN_BACKGROUND))
                .border_color(theme.color(keys::COMBO_BOX_DROP_DOWN_BORDER_BRUSH))
                .border_l(popup_bl)
                .border_t(popup_bt)
                .border_r(popup_br)
                .border_b(popup_bb)
                .on_action(move |_: &SelectUp, _, cx| {
                    up.update(cx, |c, cx| {
                        c.highlighted = c.highlighted.saturating_sub(1);
                        c.keyboard = true;
                        cx.notify();
                    })
                })
                .on_action(move |_: &SelectDown, _, cx| {
                    down.update(cx, |c, cx| {
                        c.highlighted = (c.highlighted + 1).min(count.saturating_sub(1));
                        c.keyboard = true;
                        cx.notify();
                    })
                })
                .children(items);
            let clip = div()
                .absolute()
                .left_0()
                .top(px(clip_top))
                .w_full()
                .h(px(clip_h))
                .overflow_hidden()
                .rounded(theme.radius(keys::OVERLAY_CORNER_RADIUS))
                .shadow(vec![BoxShadow {
                    color: Hsla { h: 0., s: 0., l: 0., a: shadow_a },
                    offset: point(px(0.), px(8.)),
                    blur_radius: px(16.),
                    spread_radius: px(0.),
                    inset: false,
                }])
                .child(list);
            div().absolute().left_0().top(px(popup_top)).child(
                deferred(
                    anchored().snap_to_window_with_margin(px(POPUP_MARGIN)).child(
                        div()
                            .id("winui-combo-surface")
                            .occlude()
                            .relative()
                            .w(popup_w)
                            .h(px(view_h))
                            .when(view_h < full_h, |d| d.overflow_hidden())
                            .on_mouse_down_out(move |_, _, cx| {
                                close.update(cx, |c, cx| {
                                    c.open = false;
                                    cx.notify();
                                })
                            })
                            .on_scroll(move |e: &ScrollEvent, window, cx| {
                                let dy = e.delta.pixel_delta(px(row_h)).y.as_f32();
                                wheel.update(cx, |c, cx| {
                                    c.scroll = (c.scroll.clamp(*scroll_range.start(), *scroll_range.end()) + dy)
                                        .clamp(*scroll_range.start(), *scroll_range.end());
                                    cx.notify();
                                });
                                cx.stop_propagation();
                                window.refresh();
                            })
                            .child(div().absolute().left_0().top(px(content_top)).w_full().h(px(full_h)).child(clip)),
                    ),
                )
                .with_priority(crate::visual::POPUP),
            )
        });

        // ComboBox::OnPointerWheelChanged: a focused, closed box steps its
        // selection and keeps the wheel from the page
        let wheel = {
            let combo = combo.clone();
            let on_change = self.on_change.clone();
            let editable = self.editable.clone();
            let focus = focus.clone();
            let items = self.items.clone();
            let disabled = self.disabled;
            canvas(
                |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
                move |_, hitbox, window, _| {
                    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
                        if phase != DispatchPhase::Capture || disabled || event.source == ScrollSource::Touch || !hitbox.is_hovered(window) {
                            return;
                        }
                        let focused = match editable.as_ref() {
                            Some(input) => input.focus_handle(cx).is_focused(window),
                            None => focus.contains_focused(window, cx),
                        };
                        if !focused || combo.read(cx).open {
                            return;
                        }
                        cx.stop_propagation();
                        let dy = event.delta.pixel_delta(px(1.)).y.as_f32();
                        if event.delta.precise() || dy == 0. || items.is_empty() {
                            return;
                        }
                        let next = match (selected, dy < 0.) {
                            (Some(i), true) => (i + 1).min(items.len() - 1),
                            (Some(i), false) => i.saturating_sub(1),
                            (None, _) => 0,
                        };
                        if Some(next) == selected {
                            return;
                        }
                        if let Some(input) = editable.as_ref() {
                            let label = items[next].clone();
                            input.update(cx, |s, cx| s.set_value(label, window, cx));
                        }
                        if let Some(on_change) = on_change.as_ref() {
                            on_change(&next, window, cx);
                        }
                    });
                },
            )
            .absolute()
            .inset_0()
        };

        let chrome = Chrome { fill, stroke, widths, radius, inner_fill: true };
        let measure = combo.clone();
        let toggle = combo.clone();
        let content_on_click = content.clone();
        let (content_editable, symbols_editable) = (content.clone(), symbols.clone());
        let selected_for_click = selected;
        let trigger = div()
            .id("winui-combo-trigger")
            .relative()
            .flex()
            .items_center()
            .min_w(min_w)
            .min_h(min_h)
            .pl(pad_l + widths[0])
            .pt(pad_t + widths[1])
            .pb(pad_b + widths[3])
            .pr(pad_r + widths[2])
            .rounded(radius)
            .child(
                div()
                    .absolute()
                    .left(hl_l)
                    .top(hl_t)
                    .right(hl_r)
                    .bottom(hl_b)
                    .opacity(highlight_a)
                    .children(highlight.layers()),
            )
            .children(chrome.layers())
            .child(
                div()
                    .absolute()
                    .left(pill_margin_l)
                    .top(px((f32::from(min_h) - theme.number(keys::COMBO_BOX_ITEM_PILL_HEIGHT)) / 2.))
                    .w(px(theme.number(keys::COMBO_BOX_ITEM_PILL_WIDTH)))
                    .h(px(theme.number(keys::COMBO_BOX_ITEM_PILL_HEIGHT)))
                    .rounded(px(theme.number(keys::COMBO_BOX_ITEM_PILL_WIDTH) / 2.))
                    .bg(theme.color(keys::COMBO_BOX_ITEM_PILL_FILL_BRUSH))
                    .opacity(pill_a)
                    ,
            )
            .child(
                canvas(
                    move |bounds, _, cx| {
                        measure.update(cx, |c, _| c.measure(bounds));
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_color(if text.is_some() { fg } else { placeholder_fg })
                    .child(text.or(self.placeholder.clone()).unwrap_or_default()),
            )
            .child(
                div()
                    .relative()
                    .w(px(38.) - glyph_right)
                    .mr(glyph_right - pad_r)
                    .flex()
                    .justify_end()
                    .top(px(nudge))
                    .font_family(symbols)
                    .text_size(px(12.))
                    .text_color(glyph_fg)
                    .child(CHEVRON),
            )
            .when(!self.disabled, |d| {
                d.on_click(move |_, window, cx| {
                    let opening = !toggle.read(cx).open;
                    toggle.update(cx, |c, cx| {
                        c.set_open(opening, selected_for_click);
                        cx.notify();
                    });
                    if opening {
                        content_on_click.focus(window, cx);
                    }
                })
            });
        let trigger = match self.editable.clone() {
            None => track_pointer(trigger, &visual).child(wheel).into_any_element(),
            Some(input) => {
                let focused = input.focus_handle(cx).is_focused(window);
                let glyph_fg = if focused { theme.color(keys::COMBO_BOX_EDITABLE_DROP_DOWN_GLYPH_FOREGROUND) } else { glyph_fg };
                let toggle = combo.clone();
                let measure = combo.clone();
                let submit_input = input.clone();
                let on_submit = self.on_submit.clone();
                let overlay = div()
                    .id("winui-combo-overlay")
                    .absolute()
                    .top(px(4.))
                    .bottom(px(4.))
                    .right(px(4.))
                    .w(px(30.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(theme.radius(keys::COMBO_BOX_DROP_DOWN_BUTTON_BACKGROUND_CORNER_RADIUS))
                    .hover(|d| d.bg(theme.color(keys::COMBO_BOX_DROP_DOWN_BACKGROUND_POINTER_OVER)))
                    .active(|d| d.bg(theme.color(keys::COMBO_BOX_DROP_DOWN_BACKGROUND_POINTER_PRESSED)))
                    .font_family(symbols_editable)
                    .text_size(px(12.))
                    .text_color(glyph_fg)
                    .child(CHEVRON)
                    .when(!self.disabled, |d| {
                        d.on_click(move |_, window, cx| {
                            let opening = !toggle.read(cx).open;
                            toggle.update(cx, |c, cx| {
                                c.set_open(opening, selected_for_click);
                                cx.notify();
                            });
                            if opening {
                                content_editable.focus(window, cx);
                            }
                        })
                    });
                div()
                    .relative()
                    .child(
                        crate::TextBox::new(&input)
                            .template(styles::COMBO_BOX_TEXT_BOX_STYLE)
                            .override_part(None, CONTROL, "Padding", Override::Resource(keys::COMBO_BOX_EDITABLE_TEXT_PADDING.into()))
                            // EditableText's Foreground binds PlaceholderForeground, which the
                            // default style leaves unset, so Normal inherits the box's Foreground
                            .override_part(
                                Some("Normal"),
                                "ContentElement",
                                "Foreground",
                                Override::Resource(keys::COMBO_BOX_FOREGROUND.into()),
                            )
                            .disabled(self.disabled),
                    )
                    .child(
                        canvas(move |bounds, _, cx| measure.update(cx, |c, _| c.measure(bounds)), |_, _, _, _| {})
                            .absolute()
                            .inset_0(),
                    )
                    .child(overlay)
                    .child(wheel)
                    .capture_key_down(move |event, window, cx| {
                        if event.keystroke.key == "enter" {
                            let text = submit_input.read(cx).value();
                            if let Some(on_submit) = on_submit.as_ref() {
                                on_submit(&text, window, cx);
                            }
                        }
                    })
                    .into_any_element()
            }
        };

        let on_open = combo.clone();
        let on_confirm = combo.clone();
        let on_change = self.on_change.clone();
        let refocus = focus.clone();
        let select = base::Select::new(self.id.clone())
            .open(open)
            .disabled(self.disabled)
            .focus_handle(&focus)
            .content_focus_handle(&content)
            .when_some(self.header.clone().or(self.placeholder.clone()), |s, label| s.accessibility_label(label))
            .when_some(selected.map(|i| self.items[i].clone()), |s, value| s.accessibility_value(value))
            .on_open_change(move |open, _, cx| {
                on_open.update(cx, |c, cx| {
                    c.set_open(open, selected);
                    cx.notify();
                })
            })
            .on_confirm(move |window, cx| {
                let index = on_confirm.update(cx, |c, cx| {
                    c.open = false;
                    cx.notify();
                    c.highlighted
                });
                // the select focuses its content after confirming; send focus home after that
                let refocus = refocus.clone();
                window.defer(cx, move |window, cx| refocus.focus(window, cx));
                if let Some(on_change) = on_change.as_ref() {
                    on_change(&index, window, cx);
                }
            })
            .relative()
            .flex()
            .flex_col()
            .font_family(font)
            .text_size(font_size)
            .line_height(px(LINE))
            .when_some(self.header, |s, header| {
                s.child(div().pt(header_top).pb(header_bottom).line_height(px(20.)).text_color(header_fg).child(header))
            })
            .child(div().relative().child(trigger).children(popup));
        let mut select = select;
        select.style().refine(&self.style);
        select
    }
}

fn item_template_padding(template: &'static Template, cx: &App) -> [Pixels; 4] {
    Look::new(template, &[], None, cx).edges(CONTROL, "Padding")
}
