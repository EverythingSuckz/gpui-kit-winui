use std::sync::Arc;
use web_time::Instant;

use gpui_kit::base::input::{Copy, Cut, Input, InputEditorStyle, InputState, Paste};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Bounds, Context, ElementId, Entity, Focusable as _, Hsla, InteractiveElement as _, IntoElement, MouseButton,
    ParentElement, Pixels, Refineable as _, RenderOnce, SharedString, StyleRefinement, Styled,
    TextRun, Window, canvas, font, point, px, size,
};

use crate::ActiveWinUiTheme as _;
use crate::templates::{CONTROL, Look, Override, Overrides, Template, styles};
use crate::text_box::TextBox;
use crate::tokens::keys;
use crate::visual::{Chrome, CommonState, VisualState, motion_ms, track_pointer};
use crate::text_box::stand_in;
use crate::zoom::{Pen, div, zooming};

// here because lib.rs re-exports this module whole

const BORDER: &str = "BorderElement";
const CONTENT: &str = "ContentElement";
const PLACEHOLDER: &str = "PlaceholderTextContentPresenter";
const HEADER: &str = "HeaderContentPresenter";

// CPasswordBox::Initialize: BlackCircle
const PASSWORD_CHAR: char = '\u{25cf}';
// the web's stand-in for Segoe UI has no such glyph: circles in its place, with
// Segoe UI's metrics in ems (advance, left bearing, diameter, centre below the line's middle)
const DRAW_CHAR: bool = cfg!(target_family = "wasm");
const DRAWN: [f32; 4] = [0.604, 0.087, 0.43, 0.132];
// what gpui-base's masked input lays out; caret and selection follow its advances
const BASE_MASK_CHAR: char = '\u{2022}';
// the RevealButton's GlyphElement
const REVEAL_GLYPH: &str = "\u{f78d}";
// CPasswordBox::ArrangeOverride: the box must be wider than 5em to offer the button
const MIN_REVEAL_EMS: f32 = 5.;

/// `PasswordRevealMode`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PasswordRevealMode {
    /// The reveal button shows the password while it is held down.
    #[default]
    Peek,
    Hidden,
    Visible,
}

/// A WinUI 3 password box over gpui-base's masked input. The application owns
/// the [`InputState`]; its value is the password, and its `InputEvent::Change`
/// is `PasswordChanged`.
///
/// ```ignore
/// let state = cx.new(|cx| PasswordBox::state(window, cx).placeholder("Password"));
/// PasswordBox::new(&state).header("Password").password_char('#')
/// ```
#[derive(IntoElement)]
pub struct PasswordBox {
    state: Entity<InputState>,
    header: Option<SharedString>,
    password_char: char,
    reveal_mode: PasswordRevealMode,
    max_length: usize,
    disabled: bool,
    overrides: Overrides,
    style: StyleRefinement,
}

impl PasswordBox {
    /// A masked [`InputState`] in the theme's font (see [`TextBox::state`]).
    pub fn state(window: &mut Window, cx: &mut Context<InputState>) -> InputState {
        TextBox::state(window, cx).masked(true)
    }

    pub fn new(state: &Entity<InputState>) -> Self {
        Self {
            state: state.clone(),
            header: None,
            password_char: PASSWORD_CHAR,
            reveal_mode: PasswordRevealMode::Peek,
            max_length: 0,
            disabled: false,
            overrides: Overrides::default(),
            style: StyleRefinement::default(),
        }
    }

    /// Text above the box.
    pub fn header(mut self, header: impl Into<SharedString>) -> Self {
        self.header = Some(header.into());
        self
    }

    pub fn password_char(mut self, c: char) -> Self {
        self.password_char = c;
        self
    }

    pub fn password_reveal_mode(mut self, mode: PasswordRevealMode) -> Self {
        self.reveal_mode = mode;
        self
    }

    /// The most characters (UTF-16 units) that can be entered; 0 is no limit.
    pub fn max_length(mut self, max_length: usize) -> Self {
        self.max_length = max_length;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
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

impl Styled for PasswordBox {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

struct Reveal {
    /// Only text typed into an empty box since it got focus may be revealed.
    can_show: bool,
    was_focused: bool,
    was_empty: bool,
    has_room: bool,
    /// Alt+F8 is down.
    accelerator: bool,
    max_length: usize,
    /// What the input was last set to.
    masked: Option<bool>,
}

/// What MaxLength lets through of `pasted`.
fn clip_to(pasted: &str, room: usize) -> String {
    let mut used = 0;
    pasted
        .chars()
        .take_while(|c| {
            used += c.len_utf16();
            used <= room
        })
        .collect()
}

fn run(text: &str, family: SharedString, color: Hsla) -> TextRun {
    TextRun { len: text.len(), font: font(family), color, background_color: None, underline: None, strikethrough: None }
}

fn advance(c: char, size: Pixels, family: &SharedString, window: &mut Window) -> f32 {
    let text = c.to_string();
    let runs = [run(&text, family.clone(), Hsla::default())];
    window.text_system().shape_line(text.into(), size, &runs, None).width.as_f32()
}

impl RenderOnce for PasswordBox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let template = Template::get(styles::DEFAULT_PASSWORD_BOX_STYLE).expect("password box template");
        let id = ElementId::from(("winui-password-box", self.state.entity_id()));
        let visual = VisualState::of(&id, window, cx);
        let focus = self.state.focus_handle(cx);
        let focused = focus.is_focused(window);
        let disabled = self.disabled;
        let state_name = if disabled {
            "Disabled"
        } else if focused {
            "Focused"
        } else if visual.read(cx).is_hovered() {
            "PointerOver"
        } else {
            "Normal"
        };
        let overrides = (!self.overrides.is_empty()).then_some(&self.overrides);
        let look = Look::new(template, &[state_name], overrides, cx);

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
        let placeholder = look.color(PLACEHOLDER, "Foreground");
        let selection = look.color(CONTROL, "SelectionHighlightColor");
        let header_fg = look.color(HEADER, "Foreground");
        let [_, header_top, _, header_bottom] = look.edges(HEADER, "Margin");
        let min_w = look.px(BORDER, "MinWidth");
        let min_h = look.px(BORDER, "MinHeight");
        let font_size = look.px(CONTROL, "FontSize");
        let family = look.theme.font_family.clone();

        let key = ElementId::NamedChild(Arc::new(id.clone()), "reveal".into());
        let empty = self.state.read(cx).value().is_empty();
        let reveal = window.use_keyed_state(key.clone(), cx, |_, _| Reveal {
            can_show: false,
            was_focused: false,
            was_empty: empty,
            has_room: true,
            accelerator: false,
            max_length: 0,
            masked: None,
        });
        let button = VisualState::of(&key, window, cx);
        let (invocable, accelerator, max_changed) = reveal.update(cx, |r, _| {
            if focused && !r.was_focused {
                r.can_show = false;
            }
            if r.was_empty && !empty {
                r.can_show = true;
            }
            if empty {
                r.can_show = false;
            }
            r.accelerator &= focused;
            r.was_focused = focused;
            r.was_empty = empty;
            let max_changed = std::mem::replace(&mut r.max_length, self.max_length) != self.max_length;
            (focused && r.can_show && r.has_room && !disabled, r.accelerator, max_changed)
        });
        let peek = self.reveal_mode == PasswordRevealMode::Peek;
        let show_button = peek && invocable;
        if !show_button {
            // a button that went away mid-press must not come back pressed
            button.update(cx, |v, _| *v = VisualState::default());
        }
        let revealed = self.reveal_mode == PasswordRevealMode::Visible || (show_button && (button.read(cx).is_pressed() || accelerator));

        let now = Instant::now();
        let ms = motion_ms(template.transition(BORDER, "Background").unwrap_or(0), cx);
        let (fill, animating) = visual.update(cx, |v, _| (v.color("fill", fill, ms, now), v.animating(now)));
        if animating {
            window.request_animation_frame();
        }

        let editor_style = InputEditorStyle {
            foreground: fg,
            muted_foreground: placeholder,
            background: if fill.a > 0. { fill } else { look.theme.color(keys::SOLID_BACKGROUND_FILL_COLOR_BASE) },
            border: stroke.color,
            selection,
            caret: fg,
            ..InputEditorStyle::default()
        };
        let max_length = self.max_length;
        // set_masked notifies, so only on a change
        let remask = reveal.update(cx, |r, _| r.masked.replace(!revealed) != Some(!revealed));
        self.state.update(cx, |state, cx| {
            state.set_disabled(disabled, cx);
            state.set_editor_style(editor_style);
            if remask {
                state.set_masked(!revealed, window, cx);
            }
            if max_changed {
                let max = if max_length == 0 { usize::MAX } else { max_length };
                state.set_validator(move |text, _| text.encode_utf16().count() <= max, cx);
            }
        });

        let drawn = DRAW_CHAR && self.password_char == PASSWORD_CHAR;
        // gpui-base masks with its own bullet: lay that out invisibly, at the size
        // where it advances like the password char, and paint the password char over it
        let mask = (!revealed && !empty).then(|| {
            let theirs = advance(BASE_MASK_CHAR, font_size, &family, window);
            let ours = match drawn {
                true => font_size.as_f32() * DRAWN[0],
                false => advance(self.password_char, font_size, &family, window),
            };
            let size = if theirs > 0. { font_size * (ours / theirs) } else { font_size };
            let count = self.state.read(cx).value().chars().count();
            (size, SharedString::from(self.password_char.to_string().repeat(count)))
        });
        let overlay = mask.as_ref().map(|(_, text)| {
            let (state, text, family) = (self.state.clone(), text.clone(), family.clone());
            canvas(
                |_, _, _| Pen::new(),
                move |bounds, pen, window, cx| {
                    let Some(start) = state.read(cx).range_to_bounds(&(0..0)) else {
                        return;
                    };
                    if drawn {
                        let [advance, left, diameter, drop] = DRAWN.map(|em| font_size * em);
                        // quads snap to pixels: whole ones, or the circles differ in width
                        let scale = window.scale_factor();
                        let snap = |v: Pixels| px((v.as_f32() * scale).round() / scale);
                        let diameter = snap(diameter);
                        let top = snap(start.origin.y + start.size.height / 2. + drop - diameter / 2.);
                        window.with_content_mask(Some(pen.mask(bounds)), |window| {
                            for i in 0..text.chars().count() {
                                let at = point(snap(start.origin.x + advance * i as f32 + left), top);
                                pen.quad(gpui_kit::fill(Bounds::new(at, size(diameter, diameter)), fg).corner_radii(diameter / 2.), window);
                            }
                        });
                        return;
                    }
                    let runs = [run(&text, family.clone(), fg)];
                    let line = window.text_system().shape_line(text.clone(), font_size, &runs, None);
                    window.with_content_mask(Some(pen.mask(bounds)), |window| {
                        pen.line(&line, Bounds::new(start.origin, size(line.width, start.size.height)), fg, window, cx);
                    });
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full()
        });

        let input = Input::new(&self.state).into_any_element();
        let input = if zooming() && !focused && mask.is_none() {
            let (value, hint) = (self.state.read(cx).value(), self.state.read(cx).presentation().placeholder().clone());
            stand_in(input, value, (hint, placeholder), false).into_any_element()
        } else {
            input
        };
        let editor = div()
            .relative()
            .flex_1()
            .min_w_0()
            .pl(pad_l + border_l)
            .pt(pad_t + border_t)
            .pr(pad_r + border_r)
            .pb(pad_b + border_b)
            .child(
                div()
                    .relative()
                    .when_some(mask.as_ref(), |d, (size, _)| d.text_size(*size).text_color(Hsla::transparent_black()))
                    .child(input)
                    .children(overlay),
            );

        let reveal_button = show_button.then(|| {
            let t = cx.winui();
            let (bg, border, glyph) = match button.read(cx).common(false) {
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
            let [ml, mt, mr, mb] = t.edges(keys::TEXT_BOX_INNER_BUTTON_MARGIN);
            // PasswordBox::OnRevealButtonSizeChanged keeps the button square
            let element = div()
                .id(key.clone())
                .flex()
                .flex_none()
                .w(min_h)
                .h(min_h)
                .pl(ml)
                .pt(mt)
                .pr(mr)
                .pb(mb)
                .cursor_default()
                // IsTabStop="False": pressing it leaves focus on the box
                .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                .child(
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(t.radius(keys::CONTROL_CORNER_RADIUS))
                        .bg(t.color(bg))
                        .border_l(border_l)
                        .border_t(border_t)
                        .border_r(border_r)
                        .border_b(border_b)
                        .border_color(t.color(border))
                        .font_family(t.symbol_font())
                        .text_size(px(t.number(keys::PASSWORD_BOX_ICON_FONT_SIZE)))
                        .line_height(px(t.number(keys::PASSWORD_BOX_ICON_FONT_SIZE)))
                        .text_color(t.color(glyph))
                        .child(REVEAL_GLYPH),
                );
            track_pointer(element, &button)
        });

        let room = {
            let reveal = reveal.clone();
            canvas(
                move |bounds, _, cx| {
                    let has_room = bounds.size.width > font_size * MIN_REVEAL_EMS;
                    reveal.update(cx, |r, cx| {
                        if r.has_room != has_room {
                            r.has_room = has_room;
                            cx.notify();
                        }
                    })
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full()
        };

        let chrome = Chrome { fill, stroke, widths, radius, inner_fill };
        let focus_on_press = focus.clone();
        let accel_down = reveal.clone();
        let accel_up = reveal.clone();
        let paste_into = self.state.clone();
        let field = div()
            .id(id)
            .relative()
            .flex()
            .items_center()
            .min_w(min_w)
            .min_h(min_h)
            .rounded(radius)
            .cursor_text()
            .children(chrome.layers())
            .child(room)
            .child(editor)
            .children(reveal_button)
            // a password never goes to the clipboard, revealed or not
            .capture_action(|_: &Copy, _, cx| cx.stop_propagation())
            .capture_action(|_: &Cut, _, cx| cx.stop_propagation())
            .when(max_length > 0, |d| {
                d.capture_action(move |_: &Paste, window, cx| {
                    let Some(pasted) = cx.read_from_clipboard().and_then(|item| item.text()) else {
                        return;
                    };
                    paste_into.update(cx, |state, cx| {
                        let held = state.value().encode_utf16().count() - state.selected_value().encode_utf16().count();
                        // a single line box takes the first line
                        let line = pasted.lines().next().unwrap_or_default();
                        state.replace(clip_to(line, max_length.saturating_sub(held)), window, cx);
                    });
                    cx.stop_propagation();
                })
            })
            .capture_key_down(move |event, _, cx| {
                if event.keystroke.key == "f8" && event.keystroke.modifiers.alt {
                    accel_down.update(cx, |r, cx| {
                        r.accelerator = true;
                        cx.notify();
                    });
                }
            })
            .capture_key_up(move |event, _, cx| {
                if event.keystroke.key == "f8" {
                    accel_up.update(cx, |r, cx| {
                        r.accelerator = false;
                        cx.notify();
                    });
                }
            })
            .when(!disabled, |d| {
                d.on_mouse_down(MouseButton::Left, move |_, window, cx| focus_on_press.focus(window, cx))
            });
        let field = track_pointer(field, &visual);

        let mut root = div()
            .flex()
            .flex_col()
            .font_family(family)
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

#[cfg(test)]
mod tests {
    use super::clip_to;

    #[test]
    fn paste_is_cut_to_the_room_left() {
        assert_eq!(clip_to("secret", 3), "sec");
        assert_eq!(clip_to("a\u{1f600}b", 2), "a");
        assert_eq!(clip_to("ab", 0), "");
    }
}
