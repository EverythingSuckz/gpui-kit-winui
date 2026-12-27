use std::time::Duration;

use web_time::Instant;

use gpui_kit::base::Dialog;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, BoxShadow, Context, ElementId, Entity, EventEmitter, FocusHandle, FontWeight, Hsla, InteractiveElement as _,
    IntoElement, MouseButton, ParentElement, Pixels, RenderOnce, SharedString, Styled as _, Window, point, px,
};

use crate::templates::{CONTROL, Look, Template, styles};
use crate::tokens::keys;
use crate::visual::{Chrome, motion_ms};
use crate::{Button, ButtonVariants as _};
use crate::zoom::{Div, div};

// ContentDialogOpenCloseThemeTransition::s_OpacityChangeDuration, linear both ways;
// its 1.05 scale can't be done in gpui
const FADE_MS: u32 = 83;
// the template's Title: FontSize 20, MaxLines 2, and Segoe UI's line box at that size
const TITLE_SIZE: f32 = 20.;
const TITLE_LINE: f32 = 27.;
const TITLE_LINES: usize = 2;
// ControlContentThemeFontSize and its line box
const TEXT_SIZE: f32 = 14.;
const TEXT_LINE: f32 = 19.;

/// `ContentDialogButton`: which button is the default one.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum ContentDialogButton {
    #[default]
    None,
    Primary,
    Secondary,
    Close,
}

/// How a [`ContentDialog`] was closed. `None` covers the close button, Escape
/// and [`ContentDialogState::hide`].
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum ContentDialogResult {
    #[default]
    None,
    Primary,
    Secondary,
}

/// Emitted by [`ContentDialogState`] when its dialog closes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ContentDialogClosed {
    pub result: ContentDialogResult,
}

/// The open state of a [`ContentDialog`]; keep one per dialog.
pub struct ContentDialogState {
    open: bool,
    changed_at: Option<Instant>,
    focus_pending: bool,
    previous_focus: Option<FocusHandle>,
    trap: FocusHandle,
    container: FocusHandle,
    content: FocusHandle,
    buttons: [FocusHandle; 3],
}

impl EventEmitter<ContentDialogClosed> for ContentDialogState {}

impl ContentDialogState {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            open: false,
            changed_at: None,
            focus_pending: false,
            previous_focus: None,
            trap: cx.focus_handle(),
            container: cx.focus_handle(),
            content: cx.focus_handle(),
            buttons: [cx.focus_handle(), cx.focus_handle(), cx.focus_handle()],
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens the dialog (`ShowAsync`). The result arrives as [`ContentDialogClosed`].
    pub fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open {
            return;
        }
        self.open = true;
        self.changed_at = Some(Instant::now());
        self.focus_pending = true;
        self.previous_focus = window.focused(cx);
        self.container.focus(window, cx);
        cx.notify();
    }

    /// Closes the dialog with [`ContentDialogResult::None`] (`Hide`).
    pub fn hide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close(ContentDialogResult::None, window, cx);
    }

    fn close(&mut self, result: ContentDialogResult, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        self.open = false;
        self.changed_at = Some(Instant::now());
        self.focus_pending = false;
        match self.previous_focus.take() {
            Some(previous) => previous.focus(window, cx),
            None => window.blur(cx),
        }
        cx.emit(ContentDialogClosed { result });
        cx.notify();
    }
}

/// A WinUI 3 `ContentDialog`: a modal dialog over a smoke layer that covers the
/// window. Render it anywhere and open it through its [`ContentDialogState`];
/// its children are the dialog's content.
#[derive(IntoElement)]
pub struct ContentDialog {
    state: Entity<ContentDialogState>,
    title: Option<SharedString>,
    // primary, secondary, close
    texts: [Option<SharedString>; 3],
    enabled: [bool; 3],
    default_button: ContentDialogButton,
    full_size_desired: bool,
    children: Vec<AnyElement>,
}

impl ContentDialog {
    pub fn new(state: &Entity<ContentDialogState>) -> Self {
        Self {
            state: state.clone(),
            title: None,
            texts: [None, None, None],
            enabled: [true; 3],
            default_button: ContentDialogButton::None,
            full_size_desired: false,
            children: Vec::new(),
        }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn primary_button_text(mut self, text: impl Into<SharedString>) -> Self {
        self.texts[0] = Some(text.into());
        self
    }

    pub fn secondary_button_text(mut self, text: impl Into<SharedString>) -> Self {
        self.texts[1] = Some(text.into());
        self
    }

    pub fn close_button_text(mut self, text: impl Into<SharedString>) -> Self {
        self.texts[2] = Some(text.into());
        self
    }

    /// The button drawn accented, which Enter presses.
    pub fn default_button(mut self, button: ContentDialogButton) -> Self {
        self.default_button = button;
        self
    }

    pub fn is_primary_button_enabled(mut self, enabled: bool) -> Self {
        self.enabled[0] = enabled;
        self
    }

    pub fn is_secondary_button_enabled(mut self, enabled: bool) -> Self {
        self.enabled[1] = enabled;
        self
    }

    /// Stretches the dialog to `ContentDialogMaxHeight`, or the window's height.
    pub fn full_size_desired(mut self, full: bool) -> Self {
        self.full_size_desired = full;
        self
    }
}

impl ParentElement for ContentDialog {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

fn result_of(index: usize) -> ContentDialogResult {
    match index {
        0 => ContentDialogResult::Primary,
        1 => ContentDialogResult::Secondary,
        _ => ContentDialogResult::None,
    }
}

// a press on blank space leaves focus where it is, instead of focusing the tracked
// parent; a focusable child runs first and still takes it
fn keep_focus() -> Div {
    div().flex().flex_col().on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
}

// SetInitialFocusElement: the content's first focusable element, else the
// default button, else the first button
fn focus_initial(state: &Entity<ContentDialogState>, default: Option<usize>, present: [bool; 3], window: &mut Window, cx: &mut App) {
    let s = state.read(cx);
    if !s.open {
        return;
    }
    let (content, buttons, container) = (s.content.clone(), s.buttons.clone(), s.container.clone());
    content.focus(window, cx);
    window.focus_next(cx);
    if content.contains_focused(window, cx) {
        return;
    }
    for i in default.into_iter().chain(0..3).filter(|i| present[*i]) {
        buttons[i].focus(window, cx);
        window.focus_next(cx);
        // a disabled button isn't a tab stop, so focus lands elsewhere
        if buttons[i].contains_focused(window, cx) {
            return;
        }
    }
    container.focus(window, cx);
}

impl RenderOnce for ContentDialog {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let s = self.state.read(cx);
        let (open, changed_at, focus_pending) = (s.open, s.changed_at, s.focus_pending);
        let (trap, container, content_focus, buttons) = (s.trap.clone(), s.container.clone(), s.content.clone(), s.buttons.clone());

        let fade_ms = motion_ms(FADE_MS, cx);
        let elapsed = changed_at.map(|at| at.elapsed());
        let t = match elapsed {
            Some(e) if fade_ms > 0 => (e.as_secs_f32() / Duration::from_millis(fade_ms.into()).as_secs_f32()).min(1.),
            _ => 1.,
        };
        if !open && (changed_at.is_none() || t >= 1.) {
            // absolute, so a closed dialog takes no room (or gap) where it's placed
            return div().absolute().into_any_element();
        }
        if t < 1. {
            window.request_animation_frame();
        }
        let opacity = if open { t } else { 1. - t };

        let present = [0, 1, 2].map(|i| self.texts[i].as_ref().is_some_and(|text| !text.is_empty()));
        let default = match self.default_button {
            ContentDialogButton::None => None,
            ContentDialogButton::Primary => Some(0),
            ContentDialogButton::Secondary => Some(1),
            ContentDialogButton::Close => Some(2),
        }
        .filter(|i| present[*i]);
        if focus_pending {
            self.state.update(cx, |s, _| s.focus_pending = false);
            // the tab order exists only once this frame is drawn
            let state = self.state.clone();
            window.on_next_frame(move |window, cx| focus_initial(&state, default, present, window, cx));
        }

        // DefaultButtonStates: while a command button has focus, the accent shows only if it's the default
        let in_commands = buttons.iter().any(|b| b.contains_focused(window, cx));
        let accented = default.filter(|i| !in_commands || buttons[*i].contains_focused(window, cx));

        let template = Template::get(styles::DEFAULT_CONTENT_DIALOG_STYLE).expect("content dialog template");
        let look = Look::new(template, &[], None, cx);
        let t = look.theme.clone();
        let smoke = look.color("SmokeLayerBackground", "Fill");
        let widths = look.edges(CONTROL, "BorderThickness");
        let [bl, bt, br, bb] = widths;
        let radius = look.px(CONTROL, "CornerRadius");
        let inner_radius = (radius - bt).max(px(0.));
        let chrome = Chrome {
            fill: look.color(CONTROL, "Background"),
            stroke: look.stroke(CONTROL, "BorderBrush"),
            widths,
            radius,
            inner_fill: true,
        };
        let foreground = look.color(CONTROL, "Foreground");
        let part = |prop| look.px("BackgroundElement", prop);
        let (min_w, max_w, min_h, max_h) = (part("MinWidth"), part("MaxWidth"), part("MinHeight"), part("MaxHeight"));

        let [pl, pt, pr, pb] = t.edges(keys::CONTENT_DIALOG_PADDING);
        let [sl, st, sr, sb] = t.edges(keys::CONTENT_DIALOG_SEPARATOR_THICKNESS);
        let [ml, mt, mr, mb] = t.edges(keys::CONTENT_DIALOG_TITLE_MARGIN);
        let title = self.title.clone().map(|title| {
            div()
                .ml(ml)
                .mt(mt)
                .mr(mr)
                .mb(mb)
                .text_size(px(TITLE_SIZE))
                .line_height(px(TITLE_LINE))
                .font_weight(FontWeight::SEMIBOLD)
                .line_clamp(TITLE_LINES)
                .child(title)
        });
        let body = div()
            .relative()
            .flex()
            .flex_col()
            .flex_auto()
            .min_h_0()
            .overflow_hidden()
            .pl(pl)
            .pt(pt)
            .pr(pr)
            .pb(pb)
            .rounded_tl(inner_radius)
            .rounded_tr(inner_radius)
            .bg(t.color(keys::CONTENT_DIALOG_TOP_OVERLAY))
            .border_color(t.color(keys::CONTENT_DIALOG_SEPARATOR_BORDER_BRUSH))
            .border_l(sl)
            .border_t(st)
            .border_r(sr)
            .border_b(sb)
            .children(title)
            .child(div().track_focus(&content_focus).flex().flex_col().child(keep_focus().children(self.children)));

        let id = self.state.entity_id();
        let button = |i: usize| -> Div {
            // no min_w_0: a column takes its label's width when that exceeds its share
            let column = div().flex_1().flex().flex_col().whitespace_nowrap().track_focus(&buttons[i]);
            let text = self.texts[i].clone().unwrap_or_default();
            let state = self.state.clone();
            let name: ElementId = (["winui-dialog-primary", "winui-dialog-secondary", "winui-dialog-close"][i], id).into();
            column.child(
                keep_focus().child(
                    Button::new(name)
                        .label(text)
                        .disabled(!self.enabled[i])
                        .when(accented == Some(i), |b| b.accent())
                        .on_click(move |_, window, cx| state.update(cx, |s, cx| s.close(result_of(i), window, cx))),
                ),
            )
        };
        let spacing = px(t.number(keys::CONTENT_DIALOG_BUTTON_SPACING));
        // ButtonsVisibilityStates: a lone button takes the right half
        let columns: Vec<AnyElement> = match present.iter().filter(|p| **p).count() {
            0 => Vec::new(),
            1 => {
                let only = present.iter().position(|p| *p).unwrap_or(0);
                vec![div().flex_1().into_any_element(), button(only).into_any_element()]
            }
            2 => (0..3).filter(|i| present[*i]).map(|i| button(i).into_any_element()).collect(),
            // XAML's star columns settle in order: of three, the first gets a third, then the second its
            // label, and the last what's left
            _ => {
                let mut rest = div().flex().flex_basis(spacing).gap(spacing).child(button(1));
                rest.style().flex_grow = Some(2.);
                rest.style().flex_shrink = Some(1.);
                vec![button(0).into_any_element(), rest.child(button(2).min_w_0()).into_any_element()]
            }
        };
        let commands = (!columns.is_empty())
            .then(|| div().relative().flex().flex_none().gap(spacing).pl(pl).pt(pt).pr(pr).pb(pb).children(columns));

        let viewport = window.viewport_size().height;
        let max_h: Pixels = max_h.min(viewport);
        // ElevationEffect at ContentDialog's 128 depth, as Fluent's dialog shadow;
        // gpui's blur is a sigma, half the CSS radius
        let shadow_alpha = if t.is_dark() { [0.37, 0.37] } else { [0.1876, 0.1474] };
        let shadow = |y: f32, blur: f32, a: f32| BoxShadow {
            color: Hsla { h: 0., s: 0., l: 0., a },
            offset: point(px(0.), px(y)),
            blur_radius: px(blur),
            spread_radius: px(0.),
            inset: false,
        };

        // keys bubble here from whatever has focus inside
        let key_state = self.state.clone();
        let command_focus = buttons.clone();
        let default_enabled = default.filter(|i| self.enabled[*i]);
        let popup = div()
            .track_focus(&container)
            .relative()
            .flex()
            .flex_col()
            .min_w(min_w)
            .max_w(max_w)
            .min_h(min_h.min(max_h))
            .max_h(max_h)
            .when(self.full_size_desired, |d| d.h(max_h))
            .pl(bl)
            .pt(bt)
            .pr(br)
            .pb(bb)
            .rounded(radius)
            .shadow(vec![shadow(32., 32., shadow_alpha[0]), shadow(2., 10.5, shadow_alpha[1])])
            .text_color(foreground)
            .font_family(t.font_family.clone())
            .text_size(px(TEXT_SIZE))
            .line_height(px(TEXT_LINE))
            .opacity(opacity)
            .when(open, |d| d.occlude())
            .on_key_down(move |e, window, cx| {
                if e.keystroke.modifiers.modified() {
                    return;
                }
                let result = match e.keystroke.key.as_str() {
                    "escape" => ContentDialogResult::None,
                    // a focused command button clicks itself
                    "enter" if !command_focus.iter().any(|b| b.contains_focused(window, cx)) => match default_enabled {
                        Some(i) => result_of(i),
                        None => return,
                    },
                    _ => return,
                };
                cx.stop_propagation();
                key_state.update(cx, |s, cx| s.close(result, window, cx));
            })
            .children(chrome.layers())
            .child(keep_focus().flex_auto().min_h_0().child(body).children(commands));

        // the smoke layer stops being hit-testable as soon as the dialog closes
        let backdrop = div().size_full().bg(smoke).opacity(opacity).when(open, |d| d.occlude());
        let dialog = Dialog::new(cx)
            .focus_handle(trap)
            .close_on_escape(false)
            .close_on_backdrop_press(false)
            .backdrop(backdrop)
            .popup(popup)
            .when_some(self.title, |d, title| d.accessibility_label(title));
        div().id(("winui-content-dialog", id)).absolute().child(dialog).into_any_element()
    }
}
