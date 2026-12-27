use std::rc::Rc;
use std::sync::Arc;

use web_time::Instant;

use gpui_kit::base::{self};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Bounds, BoxShadow, Context, DispatchPhase, ElementId, Entity, FocusHandle, Hsla, InteractiveElement as _, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, ParentElement as _, Pixels, Point, RenderOnce, SharedString,
    StatefulInteractiveElement as _, Styled as _, TextRun, Window, anchored, canvas, deferred, point, px, size,
};

use crate::ActiveWinUiTheme as _;
use crate::app_bar_button::{self, keyboard_click};
use crate::command_bar::{AppBarCommand, Execute, FLYOUT_ROWS, overflow_rows};
use crate::flyout::{MARGIN, device_border};
use crate::tokens::keys;
use crate::visual::{CommonState, Ease, POPUP, VisualState, focus_rect, motion_ms, track_pointer};
use crate::{AppBarButton, AppBarSeparator};
use crate::zoom::div;

// OpeningOpacityStoryboard and ClosingOpacityStoryboard: ControlFasterAnimationDuration, linear
const FADE_MS: u32 = 83;
// the ExpansionStates transitions: ControlNormalAnimationDuration out, ControlFastAnimationDuration back,
// both ControlFastOutSlowInKeySpline
const EXPAND_MS: u32 = 250;
const COLLAPSE_MS: u32 = 167;
const EASE: Ease = Ease::Bezier([0., 0., 0., 1.]);
// the style's MaxWidth
const MAX_WIDTH: f32 = 440.;
// PrimaryItemsControl: Margin 3,3,0,3, Height 40, MinHeight 52 with labels
const ITEMS_MARGIN: f32 = 3.;
const ITEMS_HEIGHT: f32 = 40.;
const LABELLED_HEIGHT: f32 = 52.;
// the second column's MinWidth, without the More button
const NO_MORE_WIDTH: f32 = 3.;
// ContentRoot MinWidth, and IconAndLabelPanel's Width with labels
const BUTTON_WIDTH: f32 = 40.;
const LABELLED_WIDTH: f32 = 60.;
// IconAndLabelPanel Margin 0,9,0,0; ContentViewbox Height; TextLabel Margin 0,6,0,2 in CaptionTextBlockStyle
const ICON_TOP: f32 = 9.;
const ICON_SIZE: f32 = 16.;
const LABEL_TOP: f32 = 6.;
const LABEL_BOTTOM: f32 = 2.;
const LABEL_SIZE: f32 = 12.;
const LABEL_LINE: f32 = 16.;
// CommandBarFlyoutAppBarButtonInnerBorderMargin
const INSET: f32 = 2.;
// BrushTransition on the buttons' background
const BACKGROUND_MS: u32 = 83;
// CommandBarFlyoutEllipsisButtonStyle: Width 44, its glyph at 16px; inner margin 2,2,6,2
const MORE_WIDTH: f32 = 44.;
const MORE_GLYPH: &str = "\u{e712}";
const MORE_RIGHT: f32 = 6.;
// AppBarSeparator: a 1px rule with margin 2,8,2,8
const SEPARATOR_WIDTH: f32 = 5.;
const SEPARATOR_MARGIN: f32 = 8.;
// CommandBarFlyoutCommandBarOverflowPresenterStyle: MinWidth 136, MaxHeight 480, ItemsPresenter Margin 3
const OVERFLOW_MIN_WIDTH: f32 = 136.;
const OVERFLOW_MAX_HEIGHT: f32 = 480.;
const PRESENTER_MARGIN: f32 = 3.;
// FlyoutBase::OnRootVisualPointerMoved's hidingThreshold
const MOVE_AWAY: f32 = 80.;

/// `FlyoutShowMode`: whether the flyout takes over as it opens.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum FlyoutShowMode {
    /// Takes focus, opens expanded, and a press outside only closes it.
    #[default]
    Standard,
    /// Leaves focus alone, opens collapsed, and a press outside goes through.
    Transient,
    /// [`FlyoutShowMode::Transient`], also closing when the pointer moves 80px away.
    TransientWithDismissOnPointerMoveAway,
}

/// Where a [`CommandBarFlyout`] opens against its target. It takes the other
/// side when there's no room.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum CommandBarFlyoutPlacement {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
    TopEdgeAlignedLeft,
    BottomEdgeAlignedLeft,
    RightEdgeAlignedTop,
}

/// What a [`CommandBarFlyout`] is shown with: held by the view, like a text
/// box's state.
pub struct CommandBarFlyoutState {
    open: bool,
    // shown but not yet rendered
    fresh: bool,
    was_open: bool,
    mode: FlyoutShowMode,
    target: Bounds<Pixels>,
    // the gap to the target: none when opened at a point
    gap: f32,
    opened_at: Instant,
    closed_at: Option<Instant>,
    expanded: bool,
    // when the More button last changed it
    changed_at: Option<Instant>,
    up: Option<bool>,
    touch: bool,
    saved_focus: Option<FocusHandle>,
    primary_focus: Vec<FocusHandle>,
    row_focus: Vec<FocusHandle>,
    more_focus: FocusHandle,
}

impl CommandBarFlyoutState {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            open: false,
            fresh: false,
            was_open: false,
            mode: FlyoutShowMode::Standard,
            target: Bounds::default(),
            gap: MARGIN,
            opened_at: Instant::now(),
            closed_at: None,
            expanded: false,
            changed_at: None,
            up: None,
            touch: false,
            saved_focus: None,
            primary_focus: Vec::new(),
            row_focus: Vec::new(),
            more_focus: cx.focus_handle().tab_stop(true),
        }
    }

    /// `ShowAt(target)`: opens against `target`, in window coordinates.
    pub fn show_at(&mut self, target: Bounds<Pixels>, mode: FlyoutShowMode, cx: &mut Context<Self>) {
        self.show(target, MARGIN, mode, cx);
    }

    /// `ShowAt` with a `Position`, as a context menu opens at the pointer.
    pub fn show_at_point(&mut self, position: Point<Pixels>, mode: FlyoutShowMode, cx: &mut Context<Self>) {
        self.show(Bounds::new(position, size(px(0.), px(0.))), 0., mode, cx);
    }

    fn show(&mut self, target: Bounds<Pixels>, gap: f32, mode: FlyoutShowMode, cx: &mut Context<Self>) {
        self.open = true;
        self.fresh = true;
        self.mode = mode;
        self.target = target;
        self.gap = gap;
        self.opened_at = Instant::now();
        self.closed_at = None;
        cx.notify();
    }

    pub fn hide(&mut self, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            self.closed_at = Some(Instant::now());
            cx.notify();
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    fn set_expanded(&mut self, expanded: bool, cx: &mut Context<Self>) {
        // opening the menu ends a transient show
        if expanded {
            self.mode = FlyoutShowMode::Standard;
        }
        if self.expanded != expanded {
            self.expanded = expanded;
            self.changed_at = Some(Instant::now());
            if expanded {
                self.up = None;
            }
        }
        cx.notify();
    }
}

fn hide(state: &Entity<CommandBarFlyoutState>, cx: &mut App) {
    state.update(cx, |s, cx| s.hide(cx));
}

fn expand(state: &Entity<CommandBarFlyoutState>, expanded: bool, cx: &mut App) {
    state.update(cx, |s, cx| s.set_expanded(expanded, cx));
}

/// A WinUI 3 CommandBarFlyout: a row of primary commands in a popup, with a
/// menu of secondary commands behind its "more" button. Render it anywhere and
/// show it through its [`CommandBarFlyoutState`].
#[derive(IntoElement)]
pub struct CommandBarFlyout {
    state: Entity<CommandBarFlyoutState>,
    primary: Vec<(AppBarCommand, Option<SharedString>)>,
    secondary: Vec<AppBarCommand>,
    placement: CommandBarFlyoutPlacement,
    always_expanded: bool,
}

impl CommandBarFlyout {
    pub fn new(state: &Entity<CommandBarFlyoutState>) -> Self {
        Self {
            state: state.clone(),
            primary: Vec::new(),
            secondary: Vec::new(),
            placement: CommandBarFlyoutPlacement::default(),
            always_expanded: false,
        }
    }

    pub fn primary_command(mut self, command: impl Into<AppBarCommand>) -> Self {
        self.primary.push((command.into(), None));
        self
    }

    /// A primary command with a `ToolTipService.ToolTip`.
    pub fn primary_command_with_tooltip(mut self, command: impl Into<AppBarCommand>, tooltip: impl Into<SharedString>) -> Self {
        self.primary.push((command.into(), Some(tooltip.into())));
        self
    }

    /// A command in the menu. Invoking it closes the flyout.
    pub fn secondary_command(mut self, command: impl Into<AppBarCommand>) -> Self {
        self.secondary.push(command.into());
        self
    }

    pub fn placement(mut self, placement: CommandBarFlyoutPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// `AlwaysExpanded`: the menu always shows and there is no "more" button.
    pub fn always_expanded(mut self, always_expanded: bool) -> Self {
        self.always_expanded = always_expanded;
        self
    }
}

/// A primary command, as the flyout's button template draws it.
struct Item {
    id: ElementId,
    label: Option<SharedString>,
    icon: Option<SharedString>,
    content: Option<gpui_kit::AnyElement>,
    tooltip: Option<SharedString>,
    accessibility_label: Option<SharedString>,
    disabled: bool,
    /// `Some` for a toggle.
    checked: Option<bool>,
    flyout: Option<crate::AnyFlyout>,
    invoke: Option<Execute>,
}

enum Primary {
    Button(Box<Item>),
    Separator,
}

fn label_of(command: &AppBarCommand) -> Option<&SharedString> {
    match command {
        AppBarCommand::Button(b) => b.label.as_ref(),
        AppBarCommand::Toggle(t) => t.label.as_ref(),
        AppBarCommand::Separator(_) => None,
    }
    .filter(|label| !label.is_empty())
}

fn disabled(command: &AppBarCommand) -> bool {
    match command {
        AppBarCommand::Button(b) => b.disabled,
        AppBarCommand::Toggle(t) => t.disabled,
        AppBarCommand::Separator(_) => true,
    }
}

fn click_action(button: &AppBarButton) -> Option<Execute> {
    button.on_click.clone().map(|f| Rc::new(move |w: &mut Window, cx: &mut App| f(&keyboard_click(), w, cx)) as Execute)
}

/// How many lines `text` wraps to in a label.
fn label_lines(text: &str, window: &mut Window, cx: &App) -> usize {
    let font = gpui_kit::font(cx.winui().font_family.clone());
    let width_of = |text: &str| {
        let text = SharedString::from(text.to_string());
        let run = TextRun {
            len: text.len(),
            font: font.clone(),
            color: Hsla::default(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        window.text_system().shape_line(text, px(LABEL_SIZE), &[run], None).width.as_f32()
    };
    let mut lines = 1;
    let mut line = String::new();
    for word in text.split_whitespace() {
        let longer = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
        if !line.is_empty() && width_of(&longer) > LABELLED_WIDTH {
            lines += 1;
            line = word.to_string();
        } else {
            line = longer;
        }
    }
    lines
}

/// The top left of a `w` by `h` flyout placed against `target`.
fn place(placement: CommandBarFlyoutPlacement, target: Bounds<Pixels>, gap: f32, (w, h): (f32, f32), view: (f32, f32)) -> (f32, f32) {
    use CommandBarFlyoutPlacement::*;
    let (l, t) = (target.left().as_f32(), target.top().as_f32());
    let (r, b) = (target.right().as_f32(), target.bottom().as_f32());
    let above = t - gap - h;
    let below = b + gap;
    let before = l - gap - w;
    let after = r + gap;
    // the preferred side if it fits, else the other if that does
    let side = |first: f32, second: f32, length: f32, limit: f32| {
        let fits = |at: f32| at >= MARGIN && at + length <= limit - MARGIN;
        if !fits(first) && fits(second) { second } else { first }
    };
    let (x, y) = match placement {
        Top => ((l + r - w) / 2., side(above, below, h, view.1)),
        Bottom => ((l + r - w) / 2., side(below, above, h, view.1)),
        TopEdgeAlignedLeft => (l, side(above, below, h, view.1)),
        BottomEdgeAlignedLeft => (l, side(below, above, h, view.1)),
        Left => (side(before, after, w, view.0), (t + b - h) / 2.),
        Right => (side(after, before, w, view.0), (t + b - h) / 2.),
        RightEdgeAlignedTop => (side(after, before, w, view.0), t),
    };
    let clamp = |at: f32, length: f32, limit: f32| at.min(limit - MARGIN - length).max(MARGIN);
    (clamp(x, w, view.0), clamp(y, h, view.1))
}

/// Brushes of the `CommonStates` and checked states of the button templates.
fn button_colours(checked: bool, state: CommonState, cx: &App) -> (Hsla, Hsla) {
    use CommonState::*;
    let t = cx.winui();
    let (bg, fg) = if checked {
        match state {
            Normal => {
                (keys::COMMAND_BAR_FLYOUT_APP_BAR_BUTTON_BACKGROUND_CHECKED, keys::COMMAND_BAR_FLYOUT_APP_BAR_BUTTON_FOREGROUND_CHECKED)
            }
            PointerOver => (
                keys::COMMAND_BAR_FLYOUT_APP_BAR_BUTTON_BACKGROUND_CHECKED_POINTER_OVER,
                keys::COMMAND_BAR_FLYOUT_APP_BAR_BUTTON_FOREGROUND_CHECKED_POINTER_OVER,
            ),
            Pressed => (
                keys::COMMAND_BAR_FLYOUT_APP_BAR_BUTTON_BACKGROUND_CHECKED_PRESSED,
                keys::COMMAND_BAR_FLYOUT_APP_BAR_BUTTON_FOREGROUND_CHECKED_PRESSED,
            ),
            // CheckedDisabled sets no background
            Disabled => (keys::COMMAND_BAR_FLYOUT_APP_BAR_BUTTON_BACKGROUND, keys::COMMAND_BAR_FLYOUT_APP_BAR_BUTTON_FOREGROUND_DISABLED),
        }
    } else {
        match state {
            Normal => (keys::COMMAND_BAR_FLYOUT_APP_BAR_BUTTON_BACKGROUND, keys::COMMAND_BAR_FLYOUT_APP_BAR_BUTTON_FOREGROUND),
            PointerOver => (
                keys::COMMAND_BAR_FLYOUT_APP_BAR_BUTTON_BACKGROUND_POINTER_OVER,
                keys::COMMAND_BAR_FLYOUT_APP_BAR_BUTTON_FOREGROUND_POINTER_OVER,
            ),
            Pressed => {
                (keys::COMMAND_BAR_FLYOUT_APP_BAR_BUTTON_BACKGROUND_PRESSED, keys::COMMAND_BAR_FLYOUT_APP_BAR_BUTTON_FOREGROUND_PRESSED)
            }
            Disabled => {
                (keys::COMMAND_BAR_FLYOUT_APP_BAR_BUTTON_BACKGROUND_DISABLED, keys::COMMAND_BAR_FLYOUT_APP_BAR_BUTTON_FOREGROUND_DISABLED)
            }
        }
    };
    (t.color(bg), t.color(fg))
}

fn primary_button(
    owner: &ElementId,
    item: Item,
    labelled: bool,
    focus: FocusHandle,
    state: &Entity<CommandBarFlyoutState>,
    window: &mut Window,
    cx: &mut App,
) -> gpui_kit::AnyElement {
    let id = ElementId::NamedChild(Arc::new(owner.clone()), format!("winui-primary-{}", item.id).into());
    let visual = VisualState::of(&id, window, cx);
    let (bg, fg) = button_colours(item.checked == Some(true), visual.read(cx).common(item.disabled), cx);
    let ms = motion_ms(BACKGROUND_MS, cx);
    let now = Instant::now();
    let (bg, animating) = visual.update(cx, |v, _| (v.color("background", bg, ms, now), v.animating(now)));
    if animating {
        window.request_animation_frame();
    }
    let t = cx.winui();
    let radius = t.radius(keys::CONTROL_CORNER_RADIUS);
    let symbol = t.symbol_font();
    let font = t.font_family.clone();
    let focused = focus.is_focused(window) && window.last_input_was_keyboard();
    let inner = || div().absolute().top(px(INSET)).bottom(px(INSET)).left(px(INSET)).right(px(INSET)).rounded(radius);

    let icon = item
        .icon
        .map(|glyph| div().font_family(symbol).text_size(px(ICON_SIZE)).line_height(px(ICON_SIZE)).child(glyph).into_any_element());
    let icon_box = div().flex_none().h(px(ICON_SIZE)).flex().items_center().justify_center().children(icon).children(item.content);
    let width = if labelled { LABELLED_WIDTH } else { BUTTON_WIDTH };
    let column = div()
        .relative()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .map(|d| if labelled { d.pt(px(ICON_TOP)) } else { d.justify_center() })
        .child(icon_box.w_full())
        .when(labelled, |d| {
            d.child(
                div()
                    .w_full()
                    .mt(px(LABEL_TOP))
                    .mb(px(LABEL_BOTTOM))
                    .text_center()
                    .text_size(px(LABEL_SIZE))
                    .line_height(px(LABEL_LINE))
                    .children(item.label.clone()),
            )
        });
    let layers = [
        Some(inner().bg(bg).into_any_element()),
        // FocusVisualMargin -3 on the inner border
        focused.then(|| inner().child(focus_rect([px(3.); 4], radius, cx)).into_any_element()),
        Some(column.into_any_element()),
    ];
    let layers = layers.into_iter().flatten();

    let flyout = item.flyout.map(|flyout| (flyout, crate::flyout::state(&id, window, cx)));
    let toggle_flyout = flyout.as_ref().map(|(_, s)| s.clone());
    let (invoke, bar) = (item.invoke, state.clone());
    let run = move |window: &mut Window, cx: &mut App| {
        match toggle_flyout.as_ref() {
            Some(flyout) => {
                // its flyout is outside the row: a transient press there would close both
                bar.update(cx, |s, cx| {
                    s.mode = FlyoutShowMode::Standard;
                    cx.notify();
                });
                crate::flyout::toggle(flyout, window, cx);
            }
            // CommandBar::OnCommandExecution closes the menu, not the flyout
            None => expand(&bar, false, cx),
        }
        if let Some(invoke) = invoke.as_ref() {
            invoke(window, cx);
        }
    };
    let name = item.accessibility_label.or(item.label);
    let tooltip = item.tooltip;
    let button = match item.checked {
        Some(checked) => {
            let toggle = base::Toggle::new(id.clone())
                .pressed(checked)
                .disabled(item.disabled)
                .track_focus(&focus)
                .when_some(name, |t, name| t.accessibility_label(name))
                .on_change(move |_, _, w, cx| run(w, cx))
                .relative()
                .flex_none()
                .flex()
                .w(px(width))
                .text_color(fg)
                .font_family(font);
            let mut toggle = track_pointer(toggle, &visual);
            if let Some(tooltip) = tooltip {
                toggle = toggle.tooltip(crate::tool_tip(tooltip));
            }
            toggle.extend(layers);
            toggle.into_any_element()
        }
        None => {
            let button = base::Button::new(id.clone())
                .disabled(item.disabled)
                .track_focus(&focus)
                .when_some(name, |b, name| b.accessibility_label(name))
                .on_click(move |_, w, cx| run(w, cx))
                .relative()
                .flex_none()
                .flex()
                .w(px(width))
                .text_color(fg)
                .font_family(font);
            let mut button = track_pointer(button, &visual);
            if let Some(tooltip) = tooltip {
                button = button.tooltip(crate::tool_tip(tooltip));
            }
            button.extend(layers);
            button.into_any_element()
        }
    };
    match flyout {
        Some((flyout, s)) => crate::flyout::host(button, &id, flyout, s, window, cx),
        None => button,
    }
}

/// Elapsed time as a 0..1 share of `ms`.
fn progress(since: Instant, ms: u32, now: Instant) -> f32 {
    if ms == 0 { 1. } else { (now.saturating_duration_since(since).as_secs_f32() * 1000. / ms as f32).min(1.) }
}

impl RenderOnce for CommandBarFlyout {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { state, primary, mut secondary, placement, always_expanded } = self;
        let id = ElementId::from(("winui-command-bar-flyout", state.entity_id()));
        let now = Instant::now();
        let close_ms = motion_ms(FADE_MS, cx);
        let (open, closed_at, was_open) = {
            let s = state.read(cx);
            (s.open, s.closed_at, s.was_open)
        };
        let visible = open || closed_at.is_some_and(|at| progress(at, close_ms, now) < 1.);
        if !visible && !was_open {
            app_bar_button::listen(&id, Vec::new(), window, cx);
            return div().absolute();
        }

        let labelled = primary.iter().any(|(c, _)| label_of(c).is_some());
        let item_width = |c: &AppBarCommand| match c {
            AppBarCommand::Separator(_) => SEPARATOR_WIDTH,
            _ if labelled => LABELLED_WIDTH,
            _ => BUTTON_WIDTH,
        };
        let [bl, bt, br, bb] = device_border(cx.winui().edges(keys::COMMAND_BAR_FLYOUT_BORDER_THEME_THICKNESS), window);
        // the items' left margin and the border
        let chrome = (bl + br).as_f32() + ITEMS_MARGIN;

        // IsDynamicOverflowEnabled: what doesn't fit in MaxWidth moves to the menu
        let total: f32 = primary.iter().map(|(c, _)| item_width(c)).sum();
        let tail = if secondary.is_empty() || always_expanded { NO_MORE_WIDTH } else { MORE_WIDTH };
        let mut primary = primary;
        if chrome + total + tail > MAX_WIDTH {
            let mut used = chrome + MORE_WIDTH;
            let keep = primary
                .iter()
                .take_while(|(c, _)| {
                    used += item_width(c);
                    used <= MAX_WIDTH
                })
                .count();
            let mut moved: Vec<AppBarCommand> = primary.split_off(keep).into_iter().map(|(c, _)| c).collect();
            moved.retain(|c| !matches!(c, AppBarCommand::Separator(_)));
            if !moved.is_empty() && !secondary.is_empty() {
                moved.push(AppBarSeparator::new().into());
            }
            moved.append(&mut secondary);
            secondary = moved;
        }
        let has_primary = !primary.is_empty();
        let has_secondary = !secondary.is_empty();
        let pinned = always_expanded || !has_primary;
        let has_more = has_secondary && !pinned;

        let (primary_focus, row_focus, more_focus) = state.update(cx, |s, cx| {
            for (handles, len) in [(&mut s.primary_focus, primary.len()), (&mut s.row_focus, secondary.len())] {
                handles.truncate(len);
                while handles.len() < len {
                    handles.push(cx.focus_handle().tab_stop(true));
                }
            }
            (s.primary_focus.clone(), s.row_focus.clone(), s.more_focus.clone())
        });
        let enabled_primary: Vec<FocusHandle> =
            primary.iter().zip(&primary_focus).filter(|((c, _), _)| !disabled(c)).map(|(_, f)| f.clone()).collect();
        let enabled_rows: Vec<FocusHandle> =
            secondary.iter().zip(&row_focus).filter(|(c, _)| !disabled(c)).map(|(_, f)| f.clone()).collect();
        let focus_within = more_focus.is_focused(window) || primary_focus.iter().chain(&row_focus).any(|f| f.is_focused(window));

        // what happens as it opens and closes
        if open && state.read(cx).fresh {
            let previous = (!focus_within).then(|| window.focused(cx)).flatten();
            let touch = window.last_input_was_touch();
            let standard = state.update(cx, |s, _| {
                if pinned {
                    s.mode = FlyoutShowMode::Standard;
                }
                let standard = s.mode == FlyoutShowMode::Standard;
                s.fresh = false;
                s.was_open = true;
                s.expanded = has_secondary && (standard || pinned);
                s.changed_at = None;
                s.up = None;
                s.touch = touch;
                s.saved_focus = previous.or(s.saved_focus.take());
                standard
            });
            if standard && let Some(first) = enabled_primary.first().or(enabled_rows.first()) {
                window.focus(first, cx);
            }
        } else if !open && was_open {
            let saved = state.update(cx, |s, _| {
                s.was_open = false;
                s.saved_focus.take()
            });
            if focus_within && let Some(saved) = saved {
                window.focus(&saved, cx);
            }
        }
        if !visible {
            app_bar_button::listen(&id, Vec::new(), window, cx);
            return div().absolute();
        }

        let (mode, target, gap, opened_at, expanded, changed_at, touch) = {
            let s = state.read(cx);
            (s.mode, s.target, s.gap, s.opened_at, s.expanded, s.changed_at, s.touch)
        };

        // the accelerators of loaded commands; Escape when the focus is elsewhere
        let mut accelerators: Vec<(gpui_kit::Keystroke, Execute)> = Vec::new();
        if open {
            if !focus_within {
                let state = state.clone();
                if let Ok(escape) = gpui_kit::Keystroke::parse("escape") {
                    accelerators.push((escape, Rc::new(move |_, cx| hide(&state, cx))));
                }
            }
            for (command, secondary) in primary.iter().map(|(c, _)| (c, false)).chain(secondary.iter().map(|c| (c, true))) {
                let (keystroke, action) = match command {
                    AppBarCommand::Button(b) if !b.disabled => (b.accelerator.as_ref(), click_action(b)),
                    AppBarCommand::Toggle(t) if !t.disabled => (t.accelerator.as_ref(), t.toggle_action()),
                    _ => continue,
                };
                if let (Some(keystroke), Some(action)) = (keystroke.and_then(|a| a.keystroke.clone()), action) {
                    let state = state.clone();
                    accelerators.push((
                        keystroke,
                        Rc::new(move |w, cx| {
                            if secondary {
                                hide(&state, cx);
                            } else {
                                expand(&state, false, cx);
                            }
                            action(w, cx);
                        }),
                    ));
                }
            }
        }
        app_bar_button::listen(&id, accelerators, window, cx);
        // KeyboardAcceleratorPlacementMode is Hidden
        for command in secondary.iter_mut() {
            match command {
                AppBarCommand::Button(b) => b.accelerator = None,
                AppBarCommand::Toggle(t) => t.accelerator = None,
                AppBarCommand::Separator(_) => {}
            }
        }

        // the primary commands' own size
        let mut lines = 1;
        if labelled {
            for (command, _) in &primary {
                if let Some(label) = label_of(command) {
                    lines = lines.max(label_lines(label, window, cx));
                }
            }
        }
        let content_h = if labelled {
            LABELLED_HEIGHT.max(ICON_TOP + ICON_SIZE + LABEL_TOP + LABEL_LINE * lines as f32 + LABEL_BOTTOM)
        } else {
            ITEMS_HEIGHT
        };
        let (primary_w, primary_h) = if has_primary {
            let items: f32 = primary.iter().map(|(c, _)| item_width(c)).sum();
            let tail = if has_more { MORE_WIDTH } else { NO_MORE_WIDTH };
            ((chrome + items + tail).min(MAX_WIDTH), content_h + 2. * ITEMS_MARGIN + (bt + bb).as_f32())
        } else {
            (0., 0.)
        };

        // the expansion transition
        let expand_ms = motion_ms(if expanded { EXPAND_MS } else { COLLAPSE_MS }, cx);
        let step = changed_at.map_or(1., |at| progress(at, expand_ms, now));
        let eased = EASE.apply(step);
        let moving = step < 1.;
        let showing_menu = has_secondary && (expanded || moving);

        let execute: Execute = {
            let state = state.clone();
            Rc::new(move |_, cx| hide(&state, cx))
        };
        let menu = showing_menu.then(|| overflow_rows(&id, secondary, &row_focus, execute, &FLYOUT_ROWS, touch, window, cx));
        let expanded_w = menu.as_ref().map_or(primary_w, |menu| {
            let presenter = menu.width + 2. * PRESENTER_MARGIN + (bl + br).as_f32();
            presenter.max(OVERFLOW_MIN_WIDTH).max(primary_w).min(MAX_WIDTH)
        });
        let collapsed_w = if has_primary { primary_w } else { expanded_w };
        // the clip starts half way between the two widths
        let half_w = (collapsed_w + expanded_w) / 2.;
        let shown_w = match (expanded, moving) {
            (true, _) => half_w + (expanded_w - half_w) * eased,
            (false, true) => expanded_w - (expanded_w - half_w) * eased,
            (false, false) => collapsed_w,
        };

        let viewport = window.viewport_size();
        let view = (viewport.width.as_f32(), viewport.height.as_f32());
        let size_at_open = (if has_primary { primary_w } else { expanded_w }, primary_h);
        let (x, y) = place(placement, target, gap, size_at_open, view);

        // the menu: its border on the side it joins the row is the row's
        let up = match state.read(cx).up {
            Some(up) => up,
            None => {
                let height = menu.as_ref().map_or(0., |m| m.height + 2. * PRESENTER_MARGIN + 1.);
                let up = height > 0. && y + primary_h + height > view.1 && y - height >= 0.;
                if menu.is_some() {
                    state.update(cx, |s, _| s.up = Some(up));
                }
                up
            }
        };
        let t = cx.winui();
        let radius = t.radius(keys::OVERLAY_CORNER_RADIUS);
        // DesktopAcrylic: gpui can't blur, so its flat fallback
        let background = t.color(keys::ACRYLIC_BACKGROUND_FILL_COLOR_DEFAULT_BRUSH);
        let border = t.color(keys::COMMAND_BAR_FLYOUT_BORDER_BRUSH);
        let foreground = t.color(keys::COMMAND_BAR_FLYOUT_FOREGROUND);
        let font = t.font_family.clone();
        let symbol = t.symbol_font();
        let shadow_alpha = if t.is_dark() { 0.26 } else { 0.14 };
        let menu_edges = if has_primary {
            let key =
                if up { keys::COMMAND_BAR_FLYOUT_BORDER_UP_THEME_THICKNESS } else { keys::COMMAND_BAR_FLYOUT_BORDER_DOWN_THEME_THICKNESS };
            device_border(t.edges(key), window)
        } else {
            [bl, bt, br, bb]
        };

        // ExpandDown/UpAnimationStartPosition: half the menu shows from the first frame
        let (menu_h, shown_h) = menu.as_ref().map_or((0., 0.), |m| {
            let [_, top, _, bottom] = menu_edges;
            let full = (m.height + 2. * PRESENTER_MARGIN + (top + bottom).as_f32()).min(OVERFLOW_MAX_HEIGHT);
            let share = if expanded { 0.5 + 0.5 * eased } else { 1. - 0.5 * eased };
            (full, if expanded || moving { full * share } else { 0. })
        });
        let joined = has_primary && showing_menu;

        let surface = || div().absolute().bg(background).border_color(border);
        let items: Vec<gpui_kit::AnyElement> = primary
            .into_iter()
            .zip(&primary_focus)
            .map(|((command, tooltip), focus)| {
                let item = match command {
                    AppBarCommand::Separator(_) => Primary::Separator,
                    AppBarCommand::Button(b) => {
                        let invoke = click_action(&b);
                        Primary::Button(Box::new(Item {
                            id: b.id,
                            label: b.label,
                            icon: b.icon,
                            content: b.content,
                            tooltip,
                            accessibility_label: b.accessibility_label,
                            disabled: b.disabled,
                            checked: None,
                            flyout: b.flyout,
                            invoke,
                        }))
                    }
                    AppBarCommand::Toggle(toggle) => {
                        let invoke = toggle.toggle_action();
                        Primary::Button(Box::new(Item {
                            checked: Some(toggle.checked && !toggle.indeterminate),
                            id: toggle.id,
                            label: toggle.label,
                            icon: toggle.icon,
                            content: toggle.content,
                            tooltip,
                            accessibility_label: toggle.accessibility_label,
                            disabled: toggle.disabled,
                            flyout: None,
                            invoke,
                        }))
                    }
                };
                match item {
                    Primary::Button(item) => primary_button(&id, *item, labelled, focus.clone(), &state, window, cx),
                    Primary::Separator => div()
                        .flex_none()
                        .w(px(SEPARATOR_WIDTH))
                        .py(px(SEPARATOR_MARGIN))
                        .flex()
                        .justify_center()
                        .child(div().w(px(1.)).h_full().rounded(px(0.5)).bg(cx.winui().color(keys::DIVIDER_STROKE_COLOR_DEFAULT)))
                        .into_any_element(),
                }
            })
            .collect();

        let more = has_more.then(|| {
            let more_id = ElementId::NamedChild(Arc::new(id.clone()), "winui-more".into());
            let visual = VisualState::of(&more_id, window, cx);
            let (bg, fg) = button_colours(false, visual.read(cx).common(false), cx);
            let radius = cx.winui().radius(keys::CONTROL_CORNER_RADIUS);
            let focused = more_focus.is_focused(window) && window.last_input_was_keyboard();
            let inner = || div().absolute().top(px(INSET)).bottom(px(INSET)).left(px(INSET)).right(px(MORE_RIGHT)).rounded(radius);
            let toggle = state.clone();
            let button = base::Button::new(more_id)
                .track_focus(&more_focus)
                .accessibility_label("More options")
                .on_click(move |_, _, cx| {
                    let expanded = toggle.read(cx).expanded;
                    expand(&toggle, !expanded, cx);
                })
                .absolute()
                .top(px(ITEMS_MARGIN))
                .bottom(px(ITEMS_MARGIN))
                .right_0()
                .w(px(MORE_WIDTH))
                .text_color(fg)
                .child(inner().bg(bg))
                .child(
                    inner()
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_family(symbol)
                        .text_size(px(ICON_SIZE))
                        .line_height(px(ICON_SIZE))
                        .child(MORE_GLYPH),
                )
                .when(focused, |b| b.child(inner().child(focus_rect([px(0.); 4], radius, cx))));
            track_pointer(button, &visual).tooltip(crate::tool_tip(if expanded { "See less" } else { "See more" }))
        });

        let row = has_primary.then(|| {
            surface()
                .occlude()
                .top_0()
                .left_0()
                .w(px(shown_w))
                .h(px(primary_h))
                .overflow_hidden()
                .map(|d| match (joined, up) {
                    (false, _) => d.rounded(radius),
                    (true, false) => d.rounded_t(radius),
                    (true, true) => d.rounded_b(radius),
                })
                .border_l(bl)
                .border_t(bt)
                .border_r(br)
                .border_b(bb)
                .child(div().absolute().left(px(ITEMS_MARGIN)).top(px(ITEMS_MARGIN)).h(px(content_h)).flex().children(items))
                .children(more)
        });

        let menu = menu.map(|menu| {
            let [l, top, r, bottom] = menu_edges;
            let presenter = surface()
                .left_0()
                .w(px(expanded_w))
                .h(px(menu_h))
                .map(|d| if up { d.bottom_0() } else { d.top_0() })
                .map(|d| match (has_primary, up) {
                    (false, _) => d.rounded(radius),
                    (true, false) => d.rounded_b(radius),
                    (true, true) => d.rounded_t(radius),
                })
                .border_l(l)
                .border_t(top)
                .border_r(r)
                .border_b(bottom)
                .child(
                    div()
                        .id(ElementId::NamedChild(Arc::new(id.clone()), "winui-menu".into()))
                        .size_full()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .p(px(PRESENTER_MARGIN))
                        .children(menu.rows),
                );
            div()
                .occlude()
                .absolute()
                .left_0()
                .top(px(if up { -shown_h } else { primary_h }))
                .w(px(shown_w))
                .h(px(shown_h))
                .overflow_hidden()
                .child(presenter)
        });

        // the drop shadow is taken away while the menu slides
        let shadow = (!moving).then(|| {
            div()
                .absolute()
                .left_0()
                .top(px(if up { -shown_h } else { 0. }))
                .w(px(shown_w))
                .h(px(primary_h + shown_h))
                .rounded(radius)
                .shadow(vec![BoxShadow {
                    color: Hsla { h: 0., s: 0., l: 0., a: shadow_alpha },
                    offset: point(px(0.), px(8.)),
                    blur_radius: px(16.),
                    spread_radius: px(0.),
                    inset: false,
                }])
        });

        let fade = match closed_at {
            Some(at) if !open => 1. - progress(at, close_ms, now),
            _ => progress(opened_at, motion_ms(FADE_MS, cx), now),
        };
        if moving || !open || fade < 1. {
            window.request_animation_frame();
        }

        // Transient: the press goes on to what's under; WithDismissOnPointerMoveAway
        // also watches the pointer
        let watch = (open && mode != FlyoutShowMode::Standard).then(|| {
            let state = state.clone();
            let bounds = Bounds::new(point(px(x), px(y)), size(px(shown_w), px(primary_h)));
            canvas(
                |_, _, _| {},
                move |_, _, window, _| {
                    let press = state.clone();
                    window.on_mouse_event(move |e: &MouseDownEvent, phase, _, cx| {
                        if phase == DispatchPhase::Capture && !bounds.contains(&e.position) {
                            hide(&press, cx);
                        }
                    });
                    if mode == FlyoutShowMode::TransientWithDismissOnPointerMoveAway {
                        let state = state.clone();
                        window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                            let p = e.position;
                            let dx = (bounds.left() - p.x).max(p.x - bounds.right()).max(px(0.)).as_f32();
                            let dy = (bounds.top() - p.y).max(p.y - bounds.bottom()).max(px(0.)).as_f32();
                            if phase == DispatchPhase::Capture && dx * dx + dy * dy > MOVE_AWAY * MOVE_AWAY {
                                hide(&state, cx);
                            }
                        });
                    }
                },
            )
            .absolute()
            .size_0()
        });

        if open {
            let state = state.clone();
            let owner = ElementId::from(("winui-command-bar-flyout", state.entity_id()));
            crate::visual::on_deactivate(&owner, window, cx, move |_, cx| hide(&state, cx));
        }
        // Standard: a press outside closes it and goes no further
        let dismiss = (open && mode == FlyoutShowMode::Standard).then(|| {
            let press = |state: &Entity<CommandBarFlyoutState>| {
                let state = state.clone();
                move |_: &MouseDownEvent, _: &mut Window, cx: &mut App| {
                    cx.stop_propagation();
                    hide(&state, cx);
                }
            };
            let layer = div()
                .w(viewport.width)
                .h(viewport.height)
                .occlude()
                .on_mouse_down(MouseButton::Left, press(&state))
                .on_mouse_down(MouseButton::Right, press(&state));
            deferred(anchored().position(point(px(0.), px(0.))).child(layer)).with_priority(POPUP)
        });

        let keys_state = state.clone();
        let row_items = enabled_rows;
        let bar_items: Vec<FocusHandle> = enabled_primary.into_iter().chain(has_more.then(|| more_focus.clone())).collect();
        let on_key = move |e: &gpui_kit::KeyDownEvent, window: &mut Window, cx: &mut App| {
            if e.keystroke.modifiers.alt {
                return;
            }
            let row = row_items.iter().position(|f| f.is_focused(window));
            let item = bar_items.iter().position(|f| f.is_focused(window));
            let expanded = keys_state.read(cx).expanded;
            let key = e.keystroke.key.as_str();
            let target = match key {
                "escape" => {
                    hide(&keys_state, cx);
                    None
                }
                // Down and Up go round every command, the row's first
                "down" | "up" => {
                    let all: Vec<&FocusHandle> = bar_items.iter().chain(&row_items).collect();
                    let at = all.iter().position(|f| f.is_focused(window));
                    let len = all.len();
                    let next = match (at, key) {
                        _ if len == 0 => None,
                        (Some(i), "down") => Some((i + 1) % len),
                        (Some(i), _) => Some((i + len - 1) % len),
                        (None, "down") => Some(0),
                        (None, _) => Some(len - 1),
                    };
                    if next.is_some_and(|i| i >= bar_items.len()) && !expanded {
                        expand(&keys_state, true, cx);
                    }
                    next.map(|i| all[i].clone())
                }
                // Left and Right stay on the row, without going round
                "left" | "right" => item.and_then(|i| {
                    let next = if key == "right" { Some(i + 1) } else { i.checked_sub(1) };
                    next.and_then(|i| bar_items.get(i)).cloned()
                }),
                // Tab goes between the row and the menu
                "tab" => {
                    if row.is_some() {
                        bar_items.first().cloned()
                    } else {
                        if !row_items.is_empty() && !expanded {
                            expand(&keys_state, true, cx);
                        }
                        row_items.first().cloned()
                    }
                }
                _ => return,
            };
            if let Some(target) = target {
                window.focus(&target, cx);
            }
            cx.stop_propagation();
            window.refresh();
        };

        let popup = div()
            .relative()
            .w(px(shown_w))
            .h(px(primary_h))
            .opacity(fade)
            .font_family(font)
            .text_color(foreground)
            .on_key_down(on_key)
            .children(shadow)
            .children(row)
            .children(menu)
            .children(watch);
        div().absolute().children(dismiss).child(deferred(anchored().position(point(px(x), px(y))).child(popup)).with_priority(POPUP))
    }
}
