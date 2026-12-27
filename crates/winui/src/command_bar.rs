use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use web_time::Instant;

use gpui_kit::base::{self};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Anchor, AnyElement, App, Bounds, BoxShadow, ElementId, Entity, FocusHandle, Hsla, InteractiveElement as _, IntoElement, Keystroke,
    MouseButton, ParentElement, Pixels, Refineable as _, RenderOnce, SharedString, StatefulInteractiveElement as _, StyleRefinement,
    Styled, TextRun, Window, anchored, canvas, deferred, point, px,
};

use crate::ActiveWinUiTheme as _;
use crate::app_bar_button::{self, COMPACT_HEIGHT, MIN_HEIGHT, keyboard_click};
use crate::tokens::keys;
use crate::visual::{CommonState, Ease, ScalarTrack, VisualState, focus_rect, motion_ms, track_pointer};
use crate::{AppBarButton, AppBarSeparator, AppBarToggleButton};
use crate::zoom::div;

// ControlNormalAnimationDuration opens, ControlFastAnimationDuration closes, both ControlFastOutSlowInKeySpline.
const OPEN_MS: u32 = 250;
const CLOSE_MS: u32 = 167;
const EASE: Ease = Ease::Bezier([0., 0., 0., 1.]);
// EllipsisButton: AppBarExpandButtonThemeWidth, its inner border margin 2,6,6,6 and the 20px E712 glyph.
const MORE_WIDTH: f32 = 48.;
const MORE_GLYPH: &str = "\u{e712}";
// AppBarMoreButtonColumnMinWidth: what's left of the column without the button
const NO_MORE_WIDTH: f32 = 6.;
// the bar's Padding 4,0,0,0
const BAR_PADDING: f32 = 4.;
// CommandBarOverflowMinWidth, CommandBarOverflowTouchMinWidth, CommandBarOverflowMaxWidth
const OVERFLOW_MIN_WIDTH: f32 = 160.;
const OVERFLOW_TOUCH_MIN_WIDTH: f32 = 240.;
const OVERFLOW_MAX_WIDTH: f32 = 480.;
// CommandBarOverflowPresenterMargin 0,4,0,4
const PRESENTER_MARGIN: f32 = 4.;
// OverflowTextLabel
const ROW_TEXT: f32 = 14.;
const ROW_LINE: f32 = 19.;
// the overflow icon's Viewbox
const ROW_ICON: f32 = 16.;
// KeyboardAcceleratorTextLabel: CaptionTextBlockStyle, margin 24,0,12,0
const ACCEL_SIZE: f32 = 12.;
const ACCEL_LINE: f32 = 16.;
const ACCEL_MARGIN: [f32; 2] = [24., 12.];
// AppBarOverflowSeparatorMargin 0,4,0,4 around the 1px AppBarOverflowSeparatorHeight
const SEPARATOR_MARGIN: f32 = 4.;
const CHECK_GLYPH: &str = "\u{e73e}";
// AppBarButtonSecondarySubItemChevronFontSize
const CHEVRON_SIZE: f32 = 12.;

/// One of a [`CommandBar`]'s commands.
pub enum AppBarCommand {
    Button(AppBarButton),
    Toggle(AppBarToggleButton),
    Separator(AppBarSeparator),
}

impl From<AppBarButton> for AppBarCommand {
    fn from(button: AppBarButton) -> Self {
        Self::Button(button)
    }
}

impl From<AppBarToggleButton> for AppBarCommand {
    fn from(button: AppBarToggleButton) -> Self {
        Self::Toggle(button)
    }
}

impl From<AppBarSeparator> for AppBarCommand {
    fn from(separator: AppBarSeparator) -> Self {
        Self::Separator(separator)
    }
}

/// `CommandBar.DefaultLabelPosition`: where the primary commands' labels go.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum CommandBarDefaultLabelPosition {
    /// Under the icon, shown while the bar is open.
    #[default]
    Bottom,
    /// Beside the icon, always shown.
    Right,
    /// Never shown.
    Collapsed,
}

/// `CommandBar.OverflowButtonVisibility`.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub enum CommandBarOverflowButtonVisibility {
    /// Shown when there is something for it to reveal.
    #[default]
    Auto,
    Visible,
    Collapsed,
}

type OpenHandler = Rc<dyn Fn(&bool, &mut Window, &mut App)>;
pub(crate) type Execute = Rc<dyn Fn(&mut Window, &mut App)>;

/// A WinUI 3 CommandBar in its default Compact display mode: the primary
/// commands in a row, and a "more" button that opens the bar to show their
/// labels and the secondary commands' menu.
#[derive(IntoElement)]
pub struct CommandBar {
    id: ElementId,
    primary: Vec<AppBarCommand>,
    secondary: Vec<AppBarCommand>,
    label_position: CommandBarDefaultLabelPosition,
    overflow_button: CommandBarOverflowButtonVisibility,
    dynamic_overflow: bool,
    open: Option<bool>,
    sticky: bool,
    on_open_change: Option<OpenHandler>,
    style: StyleRefinement,
}

impl CommandBar {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            primary: Vec::new(),
            secondary: Vec::new(),
            label_position: CommandBarDefaultLabelPosition::Bottom,
            overflow_button: CommandBarOverflowButtonVisibility::Auto,
            dynamic_overflow: true,
            open: None,
            sticky: false,
            on_open_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn primary_command(mut self, command: impl Into<AppBarCommand>) -> Self {
        self.primary.push(command.into());
        self
    }

    /// A command in the "more" menu.
    pub fn secondary_command(mut self, command: impl Into<AppBarCommand>) -> Self {
        self.secondary.push(command.into());
        self
    }

    pub fn default_label_position(mut self, position: CommandBarDefaultLabelPosition) -> Self {
        self.label_position = position;
        self
    }

    pub fn overflow_button_visibility(mut self, visibility: CommandBarOverflowButtonVisibility) -> Self {
        self.overflow_button = visibility;
        self
    }

    /// `IsDynamicOverflowEnabled` (on by default): primary commands that don't
    /// fit move into the "more" menu.
    pub fn dynamic_overflow(mut self, enabled: bool) -> Self {
        self.dynamic_overflow = enabled;
        self
    }

    /// `IsOpen`, held by the caller: keep it in step with [`CommandBar::on_open_change`].
    pub fn open(mut self, open: bool) -> Self {
        self.open = Some(open);
        self
    }

    /// `IsSticky`: clicks outside and Escape leave the bar open.
    pub fn sticky(mut self, sticky: bool) -> Self {
        self.sticky = sticky;
        self
    }

    /// Called when the user opens or closes the bar.
    pub fn on_open_change(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_open_change = Some(Rc::new(handler));
        self
    }
}

impl Styled for CommandBar {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

#[derive(Clone, Copy, PartialEq)]
enum InitialFocus {
    First,
    Last,
}

#[derive(Default)]
struct BarState {
    open: bool,
    // 0 closed, 1 open
    progress: Option<ScalarTrack>,
    // the shown content's own size
    size: (f32, f32),
    // where the bar's slot is, and how wide it was allowed to be
    slot: Bounds<Pixels>,
    // each primary command's last width, for dynamic overflow
    widths: Vec<f32>,
    // decided as it opens
    up: bool,
    touch: bool,
    was_open: bool,
    initial_focus: Option<InitialFocus>,
    saved_focus: Option<FocusHandle>,
    primary_focus: Vec<FocusHandle>,
    row_focus: Vec<FocusHandle>,
    more_focus: Option<FocusHandle>,
}

impl BarState {
    fn progress(&self, now: Instant) -> f32 {
        self.progress.as_ref().map_or(if self.open { 1. } else { 0. }, |t| t.value(now))
    }

    fn set_open(&mut self, open: bool, cx: &App) {
        if self.open == open {
            return;
        }
        let now = Instant::now();
        let from = self.progress(now);
        let (to, ms) = if open { (1., OPEN_MS) } else { (0., CLOSE_MS) };
        self.open = open;
        self.progress = Some(ScalarTrack {
            from,
            to,
            start: now,
            duration: Duration::from_millis(motion_ms(ms, cx) as u64),
            ease: EASE,
        });
    }
}

/// Opens or closes the bar for a user's action.
#[derive(Clone)]
struct OpenControl {
    state: Entity<BarState>,
    handler: Option<OpenHandler>,
}

impl OpenControl {
    fn set(&self, open: bool, window: &mut Window, cx: &mut App) {
        if self.state.read(cx).open == open {
            return;
        }
        self.state.update(cx, |s, cx| {
            s.set_open(open, cx);
            cx.notify();
        });
        if let Some(handler) = self.handler.as_ref() {
            handler(&open, window, cx);
        }
    }
}

fn text_width(text: &SharedString, size: f32, window: &mut Window, cx: &App) -> f32 {
    let run = TextRun {
        len: text.len(),
        font: gpui_kit::font(cx.winui().font_family.clone()),
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    window.text_system().shape_line(text.clone(), px(size), &[run], None).width.as_f32()
}

/// What CommandBar's and CommandBarFlyout's `Overflow*` states don't share.
pub(crate) struct RowStyle {
    /// Left of the label beside one column of icons or checks, and beside both.
    label_left: [f32; 2],
    /// Left of the icon on its own, and beside a check.
    icon_left: [f32; 2],
    padding: [f32; 2],
    touch_padding: [f32; 2],
    /// The inner border's margin: at the sides, and above and below.
    inset: [f32; 2],
    /// The check's left, width and size.
    check: [f32; 3],
    /// A checked row has a border and fills of its own.
    checked_fill: bool,
    chevron: &'static str,
    /// The chevron's left and right margins.
    chevron_margin: [f32; 2],
}

pub(crate) const COMMAND_BAR_ROWS: RowStyle = RowStyle {
    label_left: [38., 76.],
    icon_left: [12., 38.],
    // OverflowTextLabel: a 19px line, padding 0,5,0,8 (0,9,0,12 for touch)
    padding: [5., 8.],
    touch_padding: [9., 12.],
    // AppBarButtonInnerBorderOverflowMargin 4,0,4,0
    inset: [4., 0.],
    check: [12., 14., 16.],
    checked_fill: true,
    // AppBarButtonOverflowFlyoutGlyph
    chevron: "\u{e974}",
    chevron_margin: [0., 16.],
};

/// CommandBarFlyout_themeresources.xaml's AppBarButton and AppBarToggleButton.
pub(crate) const FLYOUT_ROWS: RowStyle = RowStyle {
    label_left: [39., 67.],
    icon_left: [12., 39.],
    padding: [6., 7.],
    touch_padding: [9., 11.],
    inset: [2., 2.],
    check: [15., 12., 12.],
    checked_fill: false,
    chevron: "\u{e76c}",
    chevron_margin: [12., 12.],
};

/// The commands of an overflow menu, drawn in the `Overflow*` states of their
/// templates, without the presenter around them.
pub(crate) struct OverflowRows {
    pub(crate) rows: Vec<AnyElement>,
    /// The widest row.
    pub(crate) width: f32,
    /// All rows, without CommandBarOverflowPresenterMargin.
    pub(crate) height: f32,
}

/// Lays out `commands` as overflow rows. `focus` holds one handle per command;
/// `execute` runs as a command is invoked, to close the menu.
#[allow(clippy::too_many_arguments)]
pub(crate) fn overflow_rows(
    owner: &ElementId,
    commands: Vec<AppBarCommand>,
    focus: &[FocusHandle],
    execute: Execute,
    style: &'static RowStyle,
    touch: bool,
    window: &mut Window,
    cx: &mut App,
) -> OverflowRows {
    let any_icons = commands.iter().any(|c| match c {
        AppBarCommand::Button(b) => b.icon.is_some() || b.content.is_some(),
        AppBarCommand::Toggle(t) => t.icon.is_some() || t.content.is_some(),
        AppBarCommand::Separator(_) => false,
    });
    let any_toggles = commands.iter().any(|c| matches!(c, AppBarCommand::Toggle(_)));
    // KeyboardAcceleratorTextMinWidth: the widest accelerator text
    let mut accel_width: f32 = 0.;
    for command in &commands {
        let text = match command {
            AppBarCommand::Button(b) => b.accelerator.as_ref().map(|a| a.text.clone()),
            AppBarCommand::Toggle(t) => t.accelerator.as_ref().map(|a| a.text.clone()),
            AppBarCommand::Separator(_) => None,
        };
        if let Some(text) = text {
            accel_width = accel_width.max(text_width(&text, ACCEL_SIZE, window, cx).ceil());
        }
    }
    // the margins of each Overflow* state
    let icon_left = style.icon_left[usize::from(any_toggles)];
    let label_left = match (any_toggles, any_icons) {
        (false, false) => 12.,
        (false, true) | (true, false) => style.label_left[0],
        (true, true) => style.label_left[1],
    };
    let padding = if touch { style.touch_padding } else { style.padding };
    let row_height = padding[0] + ROW_LINE + padding[1];

    let mut width: f32 = 0.;
    let mut height = 0.;
    let mut rows = Vec::new();
    for (i, command) in commands.into_iter().enumerate() {
        let spec = match command {
            AppBarCommand::Separator(_) => {
                let colour = cx.winui().color(keys::APP_BAR_SEPARATOR_FOREGROUND);
                rows.push(
                    div()
                        .flex_none()
                        .py(px(SEPARATOR_MARGIN))
                        .child(div().h(px(1.)).rounded(px(0.5)).bg(colour))
                        .into_any_element(),
                );
                height += 2. * SEPARATOR_MARGIN + 1.;
                continue;
            }
            AppBarCommand::Button(button) => RowSpec {
                id: button.id,
                label: button.label,
                icon: button.icon,
                content: button.content,
                checked: None,
                disabled: button.disabled,
                accessibility_label: button.accessibility_label,
                accelerator: button.accelerator.map(|a| a.text),
                flyout: button.flyout,
                invoke: button
                    .on_click
                    .map(|on_click| Rc::new(move |w: &mut Window, cx: &mut App| on_click(&keyboard_click(), w, cx)) as Execute),
            },
            AppBarCommand::Toggle(toggle) => {
                let invoke = toggle.toggle_action();
                RowSpec {
                    checked: Some(toggle.checked && !toggle.indeterminate),
                    id: toggle.id,
                    label: toggle.label,
                    icon: toggle.icon,
                    content: toggle.content,
                    disabled: toggle.disabled,
                    accessibility_label: toggle.accessibility_label,
                    accelerator: toggle.accelerator.map(|a| a.text),
                    flyout: None,
                    invoke,
                }
            }
        };
        let label_width = spec.label.as_ref().map_or(0., |l| text_width(l, ROW_TEXT, window, cx).ceil());
        let mut row_width = label_left + label_width + 12.;
        if accel_width > 0. {
            row_width += ACCEL_MARGIN[0] + accel_width + ACCEL_MARGIN[1];
        }
        if spec.flyout.is_some() {
            row_width += style.chevron_margin[0] + CHEVRON_SIZE + style.chevron_margin[1];
        }
        width = width.max(row_width);
        height += row_height;
        let layout = RowLayout {
            style,
            icon_left,
            label_left,
            padding,
            accel_width,
        };
        rows.push(overflow_row(owner, spec, layout, focus[i].clone(), execute.clone(), window, cx));
    }
    OverflowRows { rows, width, height }
}

struct RowSpec {
    id: ElementId,
    label: Option<SharedString>,
    icon: Option<SharedString>,
    content: Option<AnyElement>,
    /// `Some` for a toggle.
    checked: Option<bool>,
    disabled: bool,
    accessibility_label: Option<SharedString>,
    accelerator: Option<SharedString>,
    flyout: Option<crate::AnyFlyout>,
    invoke: Option<Execute>,
}

#[derive(Clone, Copy)]
struct RowLayout {
    style: &'static RowStyle,
    icon_left: f32,
    label_left: f32,
    padding: [f32; 2],
    accel_width: f32,
}

struct RowPaint {
    bg: Hsla,
    border: Option<Hsla>,
    fg: Hsla,
    check: Hsla,
    accelerator: Hsla,
    chevron: Hsla,
}

fn row_paint(checked: Option<bool>, state: CommonState, cx: &App) -> RowPaint {
    use CommonState::*;
    let t = cx.winui();
    let accelerator = t.color(match state {
        Normal => keys::APP_BAR_BUTTON_KEYBOARD_ACCELERATOR_TEXT_FOREGROUND,
        PointerOver => keys::APP_BAR_BUTTON_KEYBOARD_ACCELERATOR_TEXT_FOREGROUND_POINTER_OVER,
        Pressed => keys::APP_BAR_BUTTON_KEYBOARD_ACCELERATOR_TEXT_FOREGROUND_PRESSED,
        Disabled => keys::APP_BAR_BUTTON_KEYBOARD_ACCELERATOR_TEXT_FOREGROUND_DISABLED,
    });
    let base = app_bar_button::states(false, false, state, t);
    let mut paint = RowPaint {
        bg: base.bg,
        border: None,
        fg: base.fg,
        check: base.fg,
        accelerator,
        chevron: base.chevron,
    };
    // AppBarToggleButton's OverflowChecked* states keep the plain fills
    if checked == Some(true) {
        let (bg, fg, border) = match state {
            Normal => (
                None,
                keys::APP_BAR_TOGGLE_BUTTON_FOREGROUND,
                Some(keys::APP_BAR_TOGGLE_BUTTON_BORDER_BRUSH_CHECKED),
            ),
            PointerOver => (
                Some(keys::APP_BAR_TOGGLE_BUTTON_BACKGROUND_HIGH_LIGHT_OVERLAY_CHECKED_POINTER_OVER),
                keys::APP_BAR_TOGGLE_BUTTON_OVERFLOW_LABEL_FOREGROUND_CHECKED_POINTER_OVER,
                None,
            ),
            Pressed => (
                Some(keys::APP_BAR_TOGGLE_BUTTON_BACKGROUND_HIGH_LIGHT_OVERLAY_CHECKED_PRESSED),
                keys::APP_BAR_TOGGLE_BUTTON_OVERFLOW_LABEL_FOREGROUND_CHECKED_PRESSED,
                Some(keys::APP_BAR_TOGGLE_BUTTON_BORDER_BRUSH_CHECKED_PRESSED),
            ),
            Disabled => return paint,
        };
        if let Some(bg) = bg {
            paint.bg = t.color(bg);
        }
        paint.fg = t.color(fg);
        paint.check = paint.fg;
        paint.border = border.map(|key| t.color(key));
    }
    paint
}

fn overflow_row(
    owner: &ElementId,
    spec: RowSpec,
    layout: RowLayout,
    focus: FocusHandle,
    execute: Execute,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let id = ElementId::NamedChild(Arc::new(owner.clone()), format!("winui-overflow-{}", spec.id).into());
    let visual = VisualState::of(&id, window, cx);
    let paint = row_paint(spec.checked.filter(|_| layout.style.checked_fill), visual.read(cx).common(spec.disabled), cx);
    let t = cx.winui();
    let radius = t.radius(keys::CONTROL_CORNER_RADIUS);
    let symbol = t.symbol_font();
    let check_colour = paint.check;
    let glyph = |glyph: SharedString, size: f32| {
        div()
            .font_family(symbol.clone())
            .text_size(px(size))
            .line_height(px(size))
            .child(glyph)
    };
    let height = layout.padding[0] + ROW_LINE + layout.padding[1];
    let slot = |left: f32, width: f32| {
        div()
            .absolute()
            .left(px(left))
            .top_0()
            .h(px(height))
            .w(px(width))
            .flex()
            .items_center()
            .justify_center()
    };
    let focused = focus.is_focused(window) && window.last_input_was_keyboard();
    let [inset_x, inset_y] = layout.style.inset;
    let inner = || {
        div()
            .absolute()
            .left(px(inset_x))
            .right(px(inset_x))
            .top(px(inset_y))
            .bottom(px(inset_y))
            .rounded(radius)
    };

    let mut children = vec![inner().bg(paint.bg).into_any_element()];
    if let Some(border) = paint.border {
        children.push(inner().border_1().border_color(border).into_any_element());
    }
    if focused {
        children.push(inner().child(focus_rect([px(3.); 4], radius, cx)).into_any_element());
    }
    if spec.checked == Some(true) {
        let [left, width, size] = layout.style.check;
        children.push(
            slot(left, width)
                .text_color(check_colour)
                .child(glyph(CHECK_GLYPH.into(), size))
                .into_any_element(),
        );
    }
    let icon = spec.icon.map(|icon| glyph(icon, ROW_ICON).into_any_element()).or(spec.content);
    if let Some(icon) = icon {
        children.push(slot(layout.icon_left, ROW_ICON).child(icon).into_any_element());
    }
    let label = div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .pt(px(layout.padding[0]))
        .pb(px(layout.padding[1]))
        .text_size(px(ROW_TEXT))
        .line_height(px(ROW_LINE))
        .children(spec.label.clone());
    let accelerator = (layout.accel_width > 0.).then(|| {
        div()
            .flex_none()
            .ml(px(ACCEL_MARGIN[0]))
            .mr(px(ACCEL_MARGIN[1]))
            .w(px(layout.accel_width))
            .whitespace_nowrap()
            .text_size(px(ACCEL_SIZE))
            .line_height(px(ACCEL_LINE))
            .text_color(paint.accelerator)
            .children(spec.accelerator)
    });
    let chevron = spec.flyout.is_some().then(|| {
        glyph(layout.style.chevron.into(), CHEVRON_SIZE)
            .flex_none()
            .ml(px(layout.style.chevron_margin[0]))
            .mr(px(layout.style.chevron_margin[1]))
            .text_color(paint.chevron)
    });
    children.push(
        div()
            .relative()
            .w_full()
            .flex()
            .items_center()
            .pl(px(layout.label_left))
            .child(label)
            // the label's 12px right margin
            .child(div().flex_none().w(px(12.)))
            .children(accelerator)
            .children(chevron)
            .into_any_element(),
    );

    let flyout = spec.flyout.map(|flyout| (flyout, crate::flyout::state(&id, window, cx)));
    let toggle_flyout = flyout.as_ref().map(|(_, state)| state.clone());
    let invoke = spec.invoke;
    // a command with a flyout opens it and leaves the menu open
    let run = move |window: &mut Window, cx: &mut App| {
        match toggle_flyout.as_ref() {
            Some(state) => crate::flyout::toggle(state, window, cx),
            None => execute(window, cx),
        }
        if let Some(invoke) = invoke.as_ref() {
            invoke(window, cx);
        }
    };
    let name = spec.accessibility_label.or(spec.label);
    let fg = paint.fg;
    let font = cx.winui().font_family.clone();
    let row = match spec.checked {
        Some(checked) => {
            let row = base::Toggle::new(id.clone())
                .pressed(checked)
                .disabled(spec.disabled)
                .track_focus(&focus)
                .when_some(name, |t, name| t.accessibility_label(name))
                .on_change(move |_, _, w, cx| run(w, cx))
                .relative()
                .flex_none()
                .flex()
                .text_color(fg)
                .font_family(font);
            let mut row = track_pointer(row, &visual);
            row.extend(children);
            row.into_any_element()
        }
        None => {
            let row = base::Button::new(id.clone())
                .disabled(spec.disabled)
                .track_focus(&focus)
                .when_some(name, |b, name| b.accessibility_label(name))
                .on_click(move |_, w, cx| run(w, cx))
                .relative()
                .flex_none()
                .flex()
                .text_color(fg)
                .font_family(font);
            let mut row = track_pointer(row, &visual);
            row.extend(children);
            row.into_any_element()
        }
    };
    match flyout {
        Some((flyout, state)) => crate::flyout::host(row, &id, flyout, state, window, cx),
        None => row,
    }
}

/// The accelerators of the bar's commands, which work whether or not they show.
fn accelerators(commands: &[AppBarCommand], open: &OpenControl) -> Vec<(Keystroke, Execute)> {
    let mut list = Vec::new();
    for command in commands {
        let (keystroke, action) = match command {
            AppBarCommand::Button(b) if !b.disabled => {
                let on_click = b
                    .on_click
                    .clone()
                    .map(|f| Rc::new(move |w: &mut Window, cx: &mut App| f(&keyboard_click(), w, cx)) as Execute);
                (b.accelerator.as_ref().and_then(|a| a.keystroke.clone()), on_click)
            }
            AppBarCommand::Toggle(t) if !t.disabled => (t.accelerator.as_ref().and_then(|a| a.keystroke.clone()), t.toggle_action()),
            _ => continue,
        };
        if let (Some(keystroke), Some(action)) = (keystroke, action) {
            let open = open.clone();
            // CommandBar::OnCommandExecution: an invoked command closes the bar
            let run: Execute = Rc::new(move |w, cx| {
                open.set(false, w, cx);
                action(w, cx);
            });
            list.push((keystroke, run));
        }
    }
    list
}

fn disabled(command: &AppBarCommand) -> bool {
    match command {
        AppBarCommand::Button(b) => b.disabled,
        AppBarCommand::Toggle(t) => t.disabled,
        AppBarCommand::Separator(_) => true,
    }
}

fn ensure_handles(handles: &mut Vec<FocusHandle>, len: usize, cx: &mut gpui_kit::Context<BarState>) {
    handles.truncate(len);
    while handles.len() < len {
        handles.push(cx.focus_handle().tab_stop(true));
    }
}

/// Records an element's bounds, redrawing when they change.
fn probe(state: &Entity<BarState>, record: impl Fn(&mut BarState, Bounds<Pixels>) -> bool + 'static) -> impl IntoElement {
    let state = state.clone();
    canvas(
        move |bounds: Bounds<Pixels>, window, cx| {
            if state.update(cx, |s, _| record(s, bounds)) {
                window.request_animation_frame();
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .inset_0()
}

impl RenderOnce for CommandBar {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = Arc::new(self.id.clone());
        let child = |name: &'static str| ElementId::NamedChild(key.clone(), name.into());
        let state = window.use_keyed_state(child("winui-command-bar"), cx, |_, _| BarState::default());
        if let Some(open) = self.open
            && open != state.read(cx).open
        {
            state.update(cx, |s, cx| s.set_open(open, cx));
        }
        let control = OpenControl {
            state: state.clone(),
            handler: self.on_open_change.take(),
        };

        let mut all_accelerators = accelerators(&self.primary, &control);
        all_accelerators.extend(accelerators(&self.secondary, &control));
        app_bar_button::listen(&self.id, all_accelerators, window, cx);
        // the bar runs them, so the buttons don't listen a second time
        for command in self.primary.iter_mut() {
            match command {
                AppBarCommand::Button(b) => {
                    if let Some(a) = b.accelerator.as_mut() {
                        a.keystroke = None;
                    }
                }
                AppBarCommand::Toggle(t) => {
                    if let Some(a) = t.accelerator.as_mut() {
                        a.keystroke = None;
                    }
                }
                AppBarCommand::Separator(_) => {}
            }
        }

        // dynamic overflow: keep the leading commands that fit
        let position = self.label_position;
        let has_bottom_label =
            position == CommandBarDefaultLabelPosition::Bottom && self.primary.iter().any(|c| !matches!(c, AppBarCommand::Separator(_)));
        let count = self.primary.len();
        state.update(cx, |s, _| s.widths.resize(count, 0.));
        let (widths, slot) = {
            let s = state.read(cx);
            (s.widths.clone(), s.slot)
        };
        let wants_more = match self.overflow_button {
            CommandBarOverflowButtonVisibility::Visible => true,
            CommandBarOverflowButtonVisibility::Collapsed => false,
            CommandBarOverflowButtonVisibility::Auto => !self.secondary.is_empty() || has_bottom_label,
        };
        let natural = BAR_PADDING + widths.iter().sum::<f32>() + if wants_more { MORE_WIDTH } else { NO_MORE_WIDTH };
        let available = slot.size.width.as_f32();
        let overflowing = self.dynamic_overflow && available > 0. && natural > available + 0.5;
        let mut keep = count;
        if overflowing {
            let mut used = BAR_PADDING + MORE_WIDTH;
            keep = 0;
            while keep < count && used + widths[keep] <= available + 0.5 {
                used += widths[keep];
                keep += 1;
            }
        }
        let mut moved = self.primary.split_off(keep);
        // separators don't move into the menu
        moved.retain(|c| !matches!(c, AppBarCommand::Separator(_)));
        let primary = self.primary;
        let mut secondary = moved;
        if !secondary.is_empty() && !self.secondary.is_empty() {
            secondary.push(AppBarSeparator::new().into());
        }
        secondary.extend(self.secondary);
        let has_more = match self.overflow_button {
            CommandBarOverflowButtonVisibility::Visible => true,
            CommandBarOverflowButtonVisibility::Collapsed => false,
            CommandBarOverflowButtonVisibility::Auto => !secondary.is_empty() || has_bottom_label,
        };

        let enabled_primary: HashSet<usize> = primary.iter().enumerate().filter(|(_, c)| !disabled(c)).map(|(i, _)| i).collect();
        let enabled_rows: Vec<usize> = secondary.iter().enumerate().filter(|(_, c)| !disabled(c)).map(|(i, _)| i).collect();
        let (primary_focus, row_focus, more_focus) = state.update(cx, |s, cx| {
            ensure_handles(&mut s.primary_focus, primary.len(), cx);
            ensure_handles(&mut s.row_focus, secondary.len(), cx);
            let more = s.more_focus.get_or_insert_with(|| cx.focus_handle().tab_stop(true)).clone();
            (s.primary_focus.clone(), s.row_focus.clone(), more)
        });

        let now = Instant::now();
        let viewport = window.viewport_size();
        let (open, progress, (width, content_h)) = {
            let s = state.read(cx);
            (s.open, s.progress(now), s.size)
        };
        let animating = state.read(cx).progress.as_ref().is_some_and(|t| t.t(now) < 1.);
        if animating {
            window.request_animation_frame();
        }
        // labels stay until the close transition ends
        let expanded = open || animating;
        // the open bar is as tall as its labels need
        let open_h = if !has_bottom_label {
            COMPACT_HEIGHT
        } else {
            content_h.max(MIN_HEIGHT)
        };
        let delta = open_h - COMPACT_HEIGHT;
        let height = COMPACT_HEIGHT + delta * progress;

        // what happens as it opens and closes
        if open != state.read(cx).was_open {
            let touch = window.last_input_was_touch();
            if open {
                let saved = window.focused(cx);
                let below = viewport.height.as_f32() - slot.top().as_f32();
                let initial = state.read(cx).initial_focus;
                state.update(cx, |s, _| {
                    s.was_open = true;
                    s.touch = touch;
                    s.saved_focus = saved;
                    s.initial_focus = None;
                    let overflow = if secondary.is_empty() {
                        0.
                    } else {
                        overflow_estimate(&secondary, touch)
                    };
                    s.up = open_h + overflow > below && slot.top().as_f32() > below - COMPACT_HEIGHT;
                });
                let target = match initial {
                    Some(InitialFocus::First) => enabled_rows.first(),
                    Some(InitialFocus::Last) => enabled_rows.last(),
                    None => None,
                };
                if let Some(&i) = target {
                    window.focus(&row_focus[i], cx);
                }
            } else {
                let had_focus = row_focus.iter().any(|f| f.is_focused(window));
                let saved = state.update(cx, |s, _| {
                    s.was_open = false;
                    s.saved_focus.take()
                });
                if had_focus {
                    window.focus(saved.as_ref().unwrap_or(&more_focus), cx);
                }
            }
        }
        let (up, touch) = {
            let s = state.read(cx);
            (s.up, s.touch)
        };

        let execute: Execute = {
            let control = control.clone();
            Rc::new(move |w, cx| control.set(false, w, cx))
        };

        let commands: Vec<AnyElement> = primary
            .into_iter()
            .enumerate()
            .map(|(i, command)| {
                let focus = primary_focus[i].clone();
                // a compact separator doesn't stretch with the 64px compact buttons
                let short = !expanded && matches!(command, AppBarCommand::Separator(_));
                let element = match command {
                    AppBarCommand::Button(mut button) => {
                        button.label_position = position;
                        button.focus = Some(focus);
                        // a button with a flyout leaves the bar as it is
                        if button.flyout.is_none() {
                            let inner = button.on_click.take();
                            let execute = execute.clone();
                            button.on_click = Some(Rc::new(move |e, w, cx| {
                                execute(w, cx);
                                if let Some(inner) = inner.as_ref() {
                                    inner(e, w, cx);
                                }
                            }));
                        }
                        button.compact(!expanded).into_any_element()
                    }
                    AppBarCommand::Toggle(mut button) => {
                        button.label_position = position;
                        button.focus = Some(focus);
                        let inner = button.on_click.take();
                        let execute = execute.clone();
                        button.on_click = Some(Rc::new(move |checked, w, cx| {
                            execute(w, cx);
                            if let Some(inner) = inner.as_ref() {
                                inner(checked, w, cx);
                            }
                        }));
                        button.compact(!expanded).into_any_element()
                    }
                    // a row of bottom-labelled buttons stretches it when open
                    AppBarCommand::Separator(separator) => separator.compact(true).into_any_element(),
                };
                div()
                    .relative()
                    .flex_none()
                    .flex()
                    .when(short, |d| d.h(px(COMPACT_HEIGHT)))
                    .child(probe(&state, move |s, bounds| {
                        let width = bounds.size.width.as_f32();
                        match s.widths.get_mut(i) {
                            Some(w) if *w != width => {
                                *w = width;
                                true
                            }
                            _ => false,
                        }
                    }))
                    .child(element)
                    .into_any_element()
            })
            .collect();

        let more = has_more.then(|| {
            let more_id = child("winui-command-bar-more");
            let visual = VisualState::of(&more_id, window, cx);
            let paint = app_bar_button::states(false, false, visual.read(cx).common(false), cx.winui());
            let t = cx.winui();
            let radius = t.radius(keys::CONTROL_CORNER_RADIUS);
            let symbol = t.symbol_font();
            let focused = more_focus.is_focused(window) && window.last_input_was_keyboard();
            let inner = || {
                div()
                    .absolute()
                    .left(px(2.))
                    .top(px(6.))
                    .right(px(6.))
                    .bottom(px(6.))
                    .rounded(radius)
            };
            let toggle = control.clone();
            let has_rows = !secondary.is_empty();
            let button = base::Button::new(more_id)
                .track_focus(&more_focus)
                .accessibility_label("More options")
                .on_click(move |_, w, cx| {
                    let open = !toggle.state.read(cx).open;
                    if open && has_rows {
                        toggle.state.update(cx, |s, _| s.initial_focus = Some(InitialFocus::First));
                    }
                    toggle.set(open, w, cx);
                })
                .relative()
                .flex_none()
                .w(px(MORE_WIDTH))
                .min_h(px(COMPACT_HEIGHT))
                // top aligned in a closed bar, stretched in an open one
                .when(!expanded, |b| b.h(px(COMPACT_HEIGHT)))
                .text_color(paint.fg)
                .child(inner().bg(paint.bg))
                .when(focused, |b| b.child(inner().child(focus_rect([px(3.); 4], radius, cx))))
                .child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .top_0()
                        .h(px(COMPACT_HEIGHT))
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_family(symbol)
                        .text_size(px(20.))
                        .line_height(px(20.))
                        .child(MORE_GLYPH),
                );
            track_pointer(button, &visual).tooltip(crate::tool_tip(if open { "See less" } else { "See more" }))
        });

        // buttons stretch to the tallest, as in the template's horizontal StackPanel;
        // positioned, so it takes its own width rather than the bar's
        let content = div()
            .absolute()
            .top_0()
            .when(overflowing, |d| d.right_0())
            .when(!overflowing, |d| d.left_0())
            .flex()
            .pl(px(BAR_PADDING))
            .child(probe(&state, |s, bounds| {
                let size = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
                let changed = s.size != size;
                s.size = size;
                changed
            }))
            .children(commands)
            .children(more)
            .when(!has_more, |d| {
                d.child(div().flex_none().w(px(NO_MORE_WIDTH)).min_h(px(COMPACT_HEIGHT)))
            });

        // until the commands are measured, the content sets the width
        let slot_width = if widths.iter().any(|w| *w > 0.) { natural } else { width };
        let t = cx.winui();
        let radius = t.radius(keys::CONTROL_CORNER_RADIUS);
        let background = t.color(if open {
            keys::COMMAND_BAR_BACKGROUND_OPEN
        } else {
            keys::COMMAND_BAR_BACKGROUND
        });
        let border = open.then(|| {
            let [l, top, r, b] = crate::flyout::device_border(t.edges(keys::COMMAND_BAR_BORDER_THICKNESS_OPEN), window);
            div()
                .absolute()
                .inset_0()
                .rounded(radius)
                .border_color(t.color(keys::COMMAND_BAR_BORDER_BRUSH_OPEN))
                .border_l(l)
                .border_t(top)
                .border_r(r)
                .border_b(b)
        });
        let mut bar = div()
            .absolute()
            .left_0()
            // opening upwards, the bar grows out of its top
            .top(px(if up { -delta * progress } else { 0. }))
            .w_full()
            .h(px(height))
            .overflow_hidden()
            .rounded(radius)
            .bg(background)
            .child(content)
            .children(border);
        bar.style().refine(&self.style);

        let overflow = (expanded && !secondary.is_empty()).then(|| {
            let rows = overflow_rows(&self.id, secondary, &row_focus, execute.clone(), &COMMAND_BAR_ROWS, touch, window, cx);
            let t = cx.winui();
            let [bl, bt, br, bb] = crate::flyout::device_border(t.edges(keys::COMMAND_BAR_OVERFLOW_PRESENTER_BORDER_THICKNESS), window);
            let full = viewport.width.as_f32() <= OVERFLOW_MAX_WIDTH;
            let [bl, bt, br, bb] = if full {
                let line = bt;
                if up {
                    [px(0.), line, px(0.), px(0.)]
                } else {
                    [px(0.), px(0.), px(0.), bb]
                }
            } else {
                [bl, bt, br, bb]
            };
            let min = if touch { OVERFLOW_TOUCH_MIN_WIDTH } else { OVERFLOW_MIN_WIDTH };
            let popup_w = if full {
                viewport.width.as_f32()
            } else {
                (rows.width + (bl + br).as_f32()).clamp(min, OVERFLOW_MAX_WIDTH)
            };
            // at most half the window, then it scrolls
            let natural_h = rows.height + 2. * PRESENTER_MARGIN + (bt + bb).as_f32();
            let popup_h = natural_h.min(viewport.height.as_f32() * 0.5);
            // aligned with the bar's right edge, or its left one, or the window's
            let bar_w = slot.size.width.as_f32().min(slot_width);
            let right_edge = slot.left().as_f32() + bar_w;
            let x = if full {
                -slot.left().as_f32()
            } else if bar_w >= popup_w || right_edge >= popup_w {
                bar_w - popup_w
            } else if slot.left().as_f32() + popup_w <= viewport.width.as_f32() {
                0.
            } else {
                -slot.left().as_f32()
            };
            // the menu slides out from the bar's edge
            let shown = popup_h * progress;
            let y = if up { -delta * progress - shown } else { height };
            let t = cx.winui();
            let presenter_radius = if full { px(0.) } else { t.radius(keys::OVERLAY_CORNER_RADIUS) };
            let surface = div()
                .absolute()
                .left_0()
                .w_full()
                .h(px(popup_h))
                .map(|d| if up { d.top_0() } else { d.bottom_0() })
                .rounded(presenter_radius)
                .bg(t.color(keys::COMMAND_BAR_OVERFLOW_PRESENTER_BACKGROUND))
                .border_color(t.color(keys::COMMAND_BAR_OVERFLOW_PRESENTER_BORDER_BRUSH))
                .border_l(bl)
                .border_t(bt)
                .border_r(br)
                .border_b(bb)
                .child(
                    div()
                        .id(child("winui-command-bar-overflow"))
                        .size_full()
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .py(px(PRESENTER_MARGIN))
                        .children(rows.rows),
                );
            let shadow = BoxShadow {
                color: Hsla {
                    h: 0.,
                    s: 0.,
                    l: 0.,
                    a: if t.is_dark() { 0.26 } else { 0.14 },
                },
                offset: point(px(0.), px(8.)),
                blur_radius: px(16.),
                spread_radius: px(0.),
                inset: false,
            };
            let clip = div()
                .occlude()
                .relative()
                .w(px(popup_w))
                .h(px(shown))
                .overflow_hidden()
                .rounded(presenter_radius)
                .shadow(vec![shadow])
                .child(surface);
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .child(deferred(anchored().anchor(Anchor::TopLeft).snap_to_window().child(clip)).with_priority(crate::visual::POPUP))
        });

        // ApplicationBarService::OnWindowActivated
        if open && !self.sticky {
            let control = control.clone();
            crate::visual::on_deactivate(&self.id, window, cx, move |w, cx| control.set(false, w, cx));
        }
        // AppBar's light-dismiss layer: a press outside closes the bar and goes no further
        let dismiss = (open && !self.sticky).then(|| {
            let press = |control: &OpenControl| {
                let control = control.clone();
                move |_: &gpui_kit::MouseDownEvent, w: &mut Window, cx: &mut App| {
                    cx.stop_propagation();
                    control.set(false, w, cx);
                }
            };
            let layer = div()
                .w(viewport.width)
                .h(viewport.height)
                .occlude()
                .on_mouse_down(MouseButton::Left, press(&control))
                .on_mouse_down(MouseButton::Right, press(&control));
            deferred(anchored().position(point(px(0.), px(0.))).child(layer)).with_priority(1)
        });

        let keys_control = control.clone();
        let sticky = self.sticky;
        let bar_items: Vec<FocusHandle> = primary_focus
            .iter()
            .enumerate()
            .filter(|(i, _)| enabled_primary.contains(i))
            .map(|(_, f)| f.clone())
            .chain(has_more.then(|| more_focus.clone()))
            .collect();
        let row_items: Vec<FocusHandle> = enabled_rows.iter().map(|&i| row_focus[i].clone()).collect();
        let on_key = move |e: &gpui_kit::KeyDownEvent, window: &mut Window, cx: &mut App| {
            if e.keystroke.modifiers.alt {
                return;
            }
            let is_open = keys_control.state.read(cx).open;
            let row = row_items.iter().position(|f| f.is_focused(window));
            let item = bar_items.iter().position(|f| f.is_focused(window));
            let on_more = has_more && more_focus.is_focused(window);
            let key = e.keystroke.key.as_str();
            let target = match (key, row, item) {
                ("escape", ..) if is_open => {
                    if !sticky {
                        keys_control.set(false, window, cx);
                    }
                    has_more.then(|| more_focus.clone())
                }
                ("up" | "down", Some(i), _) => {
                    let next = if key == "down" {
                        row_items.get(i + 1)
                    } else {
                        i.checked_sub(1).and_then(|i| row_items.get(i))
                    };
                    next.cloned().or_else(|| has_more.then(|| more_focus.clone()))
                }
                ("up" | "down", None, _) if on_more => {
                    if is_open {
                        if key == "down" { row_items.first() } else { row_items.last() }.cloned()
                    } else {
                        let initial = if key == "down" { InitialFocus::First } else { InitialFocus::Last };
                        keys_control.state.update(cx, |s, _| s.initial_focus = Some(initial));
                        keys_control.set(true, window, cx);
                        None
                    }
                }
                // focus stays in the menu
                ("left" | "right", Some(_), _) => None,
                ("left" | "right", None, Some(i)) => {
                    let next = if key == "right" {
                        bar_items.get(i + 1)
                    } else {
                        i.checked_sub(1).and_then(|i| bar_items.get(i))
                    };
                    next.cloned()
                }
                _ => return,
            };
            if let Some(target) = target {
                window.focus(&target, cx);
            }
            cx.stop_propagation();
            window.refresh();
        };

        // CommandBar keeps its compact height in layout and opens over what's
        // around it, out of any clipping parent
        div()
            .relative()
            .flex_shrink(1.)
            .min_w_0()
            .max_w_full()
            .w(px(slot_width))
            .h(px(COMPACT_HEIGHT))
            .on_key_down(on_key)
            .child(probe(&state, |s, bounds| {
                let changed = s.slot != bounds;
                s.slot = bounds;
                changed
            }))
            .children(dismiss)
            .map(|d| {
                if expanded {
                    d.child(deferred(bar).with_priority(1))
                } else {
                    d.child(bar)
                }
            })
            .children(overflow)
    }
}

/// The overflow menu's height, to choose between opening down and up.
fn overflow_estimate(commands: &[AppBarCommand], touch: bool) -> f32 {
    let padding = if touch { COMMAND_BAR_ROWS.touch_padding } else { COMMAND_BAR_ROWS.padding };
    let rows: f32 = commands
        .iter()
        .map(|c| match c {
            AppBarCommand::Separator(_) => 2. * SEPARATOR_MARGIN + 1.,
            _ => padding[0] + ROW_LINE + padding[1],
        })
        .sum();
    rows + 2. * PRESENTER_MARGIN + 2.
}
