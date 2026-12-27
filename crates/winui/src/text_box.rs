use std::sync::Arc;

use web_time::Instant;

use gpui_kit::base::input::{Input, InputEditorStyle, InputState, Textarea, TextareaState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Context, ElementId, Entity, EntityId, FocusHandle, Focusable as _, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement, Refineable as _, RenderOnce, SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled, Window, canvas, px,
};

use crate::ActiveWinUiTheme as _;
use crate::templates::{CONTROL, Look, Override, Overrides, Template, styles};
use crate::tokens::keys;
use crate::visual::{Chrome, CommonState, VisualState, motion_ms, track_pointer};
use crate::zoom::{Div, div, zooming};

const BORDER: &str = "BorderElement";
const CONTENT: &str = "ContentElement";
// DeleteButton: its glyph and Width
const DELETE_GLYPH: &str = "\u{e894}";
const DELETE_WIDTH: f32 = 30.;
// CTextBox::ArrangeOverride: the box must be wider than 5em to offer the button
const MIN_DELETE_EMS: f32 = 5.;

/// A WinUI 3 text box over gpui-base's single-line input. The application
/// owns the [`InputState`], as with gpui-component's `Input`:
///
/// ```ignore
/// let state = cx.new(|cx| TextBox::state(window, cx).placeholder("Name"));
/// TextBox::new(&state).header("Name")
/// ```
#[derive(IntoElement)]
pub struct TextBox {
    state: Field,
    trailing: Option<AnyElement>,
    square_bottom: bool,
    header: Option<SharedString>,
    disabled: bool,
    style_name: &'static str,
    overrides: Overrides,
    style: StyleRefinement,
}

impl TextBox {
    /// A new [`InputState`] in the theme's font. Prefer it to `InputState::new`:
    /// that lays out text set before the box first paints in the font current
    /// when it's made (outside drawing, gpui's `.SystemUIFont`, which the web
    /// build doesn't have, so it panics there).
    pub fn state(window: &mut Window, cx: &mut Context<InputState>) -> InputState {
        let mut state = InputState::new(window, cx);
        // layout replaces the font, size and wrap width on the first paint
        state.prewrap(gpui_kit::font(cx.winui().font_family.clone()), px(14.), px(4096.), cx);
        state
    }

    /// [`TextBox::state`] for a multi-line box. Fill it with `set_value`: a
    /// `default_value` comes too late, the (empty) text is already laid out.
    pub fn textarea_state(window: &mut Window, cx: &mut Context<TextareaState>) -> TextareaState {
        let mut state = TextareaState::new(window, cx);
        state.prewrap(gpui_kit::font(cx.winui().font_family.clone()), px(14.), px(4096.), cx);
        state
    }

    pub fn new(state: &Entity<InputState>) -> Self {
        Self::with_field(Field::Single(state.clone()))
    }

    /// A multi-line box over gpui-base's textarea, as WinUI's
    /// `TextBox AcceptsReturn="True"` (or a plain RichEditBox).
    pub fn multi_line(state: &Entity<TextareaState>) -> Self {
        Self::with_field(Field::Multi(state.clone()))
    }

    fn with_field(state: Field) -> Self {
        Self {
            state,
            trailing: None,
            square_bottom: false,
            header: None,
            disabled: false,
            style_name: styles::DEFAULT_TEXT_BOX_STYLE,
            overrides: Overrides::default(),
            style: StyleRefinement::default(),
        }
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

    pub fn template(mut self, style: &'static str) -> Self {
        self.style_name = style;
        self
    }

    /// Content after the text, inside the border (NumberBox's indicator).
    pub(crate) fn trailing(mut self, element: impl IntoElement) -> Self {
        self.trailing = Some(element.into_any_element());
        self
    }

    /// Square bottom corners, where an AutoSuggestBox's list hangs below.
    pub(crate) fn square_bottom(mut self, square: bool) -> Self {
        self.square_bottom = square;
        self
    }

    /// Overrides one property of a template part (`BorderElement`,
    /// `ContentElement`, `HeaderContentPresenter`, or [`CONTROL`]), in one
    /// state (`Normal`, `PointerOver`, `Focused`, `Disabled`) or all.
    pub fn override_part(mut self, state: Option<&str>, part: &str, prop: &str, value: Override) -> Self {
        self.overrides.set(state, part.to_string(), prop.to_string(), value);
        self
    }
}

impl Styled for TextBox {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for TextBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let template = Template::get(self.style_name).expect("unknown text box template");
        let id = ElementId::from(("winui-text-box", self.state.entity_id()));
        let visual = VisualState::of(&id, window, cx);
        let focus = self.state.focus_handle(cx);
        let multi = matches!(self.state, Field::Multi(_));
        let focused = focus.is_focused(window);
        let state = if self.disabled {
            "Disabled"
        } else if focused {
            "Focused"
        } else if visual.read(cx).is_hovered() {
            "PointerOver"
        } else {
            "Normal"
        };
        let overrides = (!self.overrides.is_empty()).then_some(&self.overrides);
        let look = Look::new(template, &[state], overrides, cx);

        let fill = look.color(BORDER, "Background");
        let stroke = look.stroke(BORDER, "BorderBrush");
        let widths = look.edges(BORDER, "BorderThickness");
        let radius = look.px(BORDER, "CornerRadius");
        let inner_fill = look.text(CONTROL, "BackgroundSizing").as_deref() == Some("InnerBorderEdge");
        let [pad_l, pad_t, pad_r, pad_b] = look.edges(CONTROL, "Padding");
        // ContentElement sits inside the control's own border thickness, so the
        // focused border's thicker bottom doesn't move the text
        let [border_l, border_t, border_r, border_b] = look.edges(CONTROL, "BorderThickness");
        let fg = look.color(CONTENT, "Foreground");
        let placeholder = look.theme.color(crate::tokens::keys::TEXT_CONTROL_PLACEHOLDER_FOREGROUND);
        let selection = look.color(CONTROL, "SelectionHighlightColor");
        let header_fg = look.color("HeaderContentPresenter", "Foreground");
        let [_, header_top, _, header_bottom] = look.edges("HeaderContentPresenter", "Margin");
        let min_w = look.px(CONTROL, "MinWidth");
        let min_h = look.px(CONTROL, "MinHeight");
        let font_size = look.px(CONTROL, "FontSize");
        let font = look.theme.font_family.clone();
        let disabled = self.disabled;
        let square_bottom = self.square_bottom;

        // CTextBox::CanInvokeDeleteButton; a box with content of its own after the text brings its own button
        let clears = match &self.state {
            Field::Single(state) if self.trailing.is_none() && self.style_name == styles::DEFAULT_TEXT_BOX_STYLE => Some(state.clone()),
            _ => None,
        };
        let key = ElementId::NamedChild(Arc::new(id.clone()), "delete".into());
        let has_room = window.use_keyed_state(key.clone(), cx, |_, _| true);
        let delete = clears
            .as_ref()
            .filter(|state| focused && !disabled && *has_room.read(cx) && !state.read(cx).value().is_empty())
            .map(|state| {
                delete_button(key, state.clone(), window, cx)
                    .ml(pad_r + border_r)
                    .mr(-(pad_r + border_r))
                    .mt(-(pad_t + border_t))
                    .mb(-(pad_b + border_b))
            });
        let room = clears.is_some().then(|| {
            canvas(
                move |bounds, window, cx| {
                    let fits = bounds.size.width > font_size * MIN_DELETE_EMS;
                    if *has_room.read(cx) != fits {
                        has_room.update(cx, |room, _| *room = fits);
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        });

        let now = Instant::now();
        let ms = motion_ms(template.transition(BORDER, "Background").unwrap_or(0), cx);
        let (fill, animating) = visual.update(cx, |v, _| (v.color("fill", fill, ms, now), v.animating(now)));
        if animating {
            window.request_animation_frame();
        }

        let editor_style = InputEditorStyle {
            foreground: fg,
            muted_foreground: placeholder,
            // only painted behind inline completions; transparent reads as unset
            background: if fill.a > 0. { fill } else { look.theme.color(crate::tokens::keys::SOLID_BACKGROUND_FILL_COLOR_BASE) },
            border: stroke.color,
            selection,
            caret: fg,
            ..InputEditorStyle::default()
        };
        let editor = match &self.state {
            Field::Single(state) => {
                state.update(cx, |state, cx| {
                    state.set_disabled(disabled, cx);
                    state.set_editor_style(editor_style);
                });
                Input::new(state).into_any_element()
            }
            Field::Multi(state) => {
                state.update(cx, |state, cx| {
                    state.set_disabled(disabled, cx);
                    state.set_editor_style(editor_style);
                });
                Textarea::new(state).into_any_element()
            }
        };

        let editor = if zooming() && !focused {
            let (value, hint) = match &self.state {
                Field::Single(state) => (state.read(cx).value(), state.read(cx).presentation().placeholder().clone()),
                Field::Multi(state) => (state.read(cx).value(), state.read(cx).presentation().placeholder().clone()),
            };
            stand_in(editor, value, (hint, placeholder), multi).into_any_element()
        } else {
            editor
        };

        let chrome = Chrome { fill, stroke, widths, radius, inner_fill };
        let focus_on_press = focus.clone();
        let field = div()
            .id(id)
            .relative()
            .flex()
            .when(multi, |d| d.flex_1().items_start())
            .when(!multi, |d| d.items_center())
            .min_w(min_w)
            .min_h(min_h)
            .pl(pad_l + border_l)
            .pt(pad_t + border_t)
            .pr(pad_r + border_r)
            .pb(pad_b + border_b)
            .rounded(radius)
            .when(square_bottom, |d| d.rounded_b(px(0.)))
            .cursor_text()
            .children(chrome.layers().into_iter().map(|l| if square_bottom { l.rounded_b(px(0.)) } else { l }))
            .children(room)
            .child(div().relative().flex_1().min_w_0().child(editor))
            .children(delete)
            .children(self.trailing)
            .when(!disabled, |d| {
                d.on_mouse_down(MouseButton::Left, move |_, window, cx| focus_on_press.focus(window, cx))
            });
        let field = track_pointer(field, &visual);

        let mut root = div()
            .flex()
            .flex_col()
            .font_family(font)
            .text_size(font_size)
            .line_height(px(19.))
            .text_color(fg)
            .when_some(self.header, |d, header| {
                d.child(div().pt(header_top).pb(header_bottom).line_height(px(20.)).text_color(header_fg).child(header))
            })
            .child(field);
        root.style().refine(&self.style);
        root
    }
}

/// Shows the text in an `editor`, or its placeholder, while its page zooms: the
/// editor can't draw itself larger or smaller.
pub(crate) fn stand_in(editor: AnyElement, value: SharedString, (hint, color): (SharedString, gpui_kit::Hsla), wraps: bool) -> Div {
    let empty = value.is_empty();
    div().relative().child(div().invisible().child(editor)).child(
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            // the editor wraps its text this far before the end
            .when(wraps, |d| d.right(px(10.)))
            .when(!wraps, |d| d.whitespace_nowrap())
            .when(empty, |d| d.text_color(color))
            .child(if empty { hint } else { value }),
    )
}

/// The cross that empties the box, as typing would.
fn delete_button(id: ElementId, input: Entity<InputState>, window: &mut Window, cx: &mut App) -> gpui_kit::Stateful<Div> {
    let visual = VisualState::of(&id, window, cx);
    let t = cx.winui();
    let (bg, border, fg) = match visual.read(cx).common(false) {
        CommonState::Pressed => (
            keys::TEXT_CONTROL_BUTTON_BACKGROUND_PRESSED,
            keys::TEXT_CONTROL_BUTTON_BORDER_BRUSH_PRESSED,
            keys::TEXT_CONTROL_BUTTON_FOREGROUND_PRESSED,
        ),
        CommonState::PointerOver => (
            keys::TEXT_CONTROL_BUTTON_BACKGROUND_POINTER_OVER,
            keys::TEXT_CONTROL_BUTTON_BORDER_BRUSH_POINTER_OVER,
            keys::TEXT_CONTROL_BUTTON_FOREGROUND_POINTER_OVER,
        ),
        _ => (keys::TEXT_CONTROL_BUTTON_BACKGROUND, keys::TEXT_CONTROL_BUTTON_BORDER_BRUSH, keys::TEXT_CONTROL_BUTTON_FOREGROUND),
    };
    let [left, top, right, bottom] = t.edges(keys::TEXT_BOX_INNER_BUTTON_MARGIN);
    let glyph = px(t.number(keys::TEXT_BOX_ICON_FONT_SIZE));
    let button = div()
        .id(id)
        .relative()
        .flex_none()
        .self_stretch()
        .flex()
        .w(px(DELETE_WIDTH))
        .pl(left)
        .pt(top)
        .pr(right)
        .pb(bottom)
        .cursor_default()
        .child(
            div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .rounded(t.radius(keys::CONTROL_CORNER_RADIUS))
                .bg(t.color(bg))
                .border_1()
                .border_color(t.color(border))
                .font_family(t.symbol_font())
                .text_size(glyph)
                .line_height(glyph)
                .text_color(t.color(fg))
                .child(DELETE_GLYPH),
        )
        .on_click(move |_, window, cx| {
            input.update(cx, |state, cx| {
                state.replace_all("", window, cx);
                state.focus(window, cx);
            });
        });
    track_pointer(button, &visual)
}

enum Field {
    Single(Entity<InputState>),
    Multi(Entity<TextareaState>),
}

impl Field {
    fn entity_id(&self) -> EntityId {
        match self {
            Field::Single(s) => s.entity_id(),
            Field::Multi(s) => s.entity_id(),
        }
    }

    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self {
            Field::Single(s) => s.focus_handle(cx),
            Field::Multi(s) => s.focus_handle(cx),
        }
    }
}
