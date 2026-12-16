//! WinUI's `ToolTip`, shown through gpui's `.tooltip()`.

use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyView, App, AppContext as _, Context, IntoElement, ParentElement as _, Point, Pixels, Render, SharedString,
    Styled, Window, div, px,
};
use web_time::Instant;

use crate::templates::{CONTROL, Look, Template, styles};
use crate::visual::motion_ms;
use crate::ActiveWinUiTheme as _;

// the ToolTip's open fade (FadeInThemeAnimation)
const FADE_MS: u32 = 167;
// gap between the pointer and the bubble above it
const POINTER_GAP: f32 = 12.;
const EDGE: f32 = 4.;

/// A WinUI tool tip for `.tooltip()` on any stateful element:
/// `div().id("save").tooltip(tool_tip("Save"))`. Like WinUI's, it shows
/// centred above the pointer and fades in.
pub fn tool_tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |window, cx| {
        let pointer = window.mouse_position();
        let viewport = window.viewport_size();
        let text = text.clone();
        cx.new(|_| ToolTipView { text, pointer, viewport: (viewport.width.into(), viewport.height.into()), shown: Instant::now() })
            .into()
    }
}

struct ToolTipView {
    text: SharedString,
    pointer: Point<Pixels>,
    viewport: (f32, f32),
    shown: Instant,
}

impl Render for ToolTipView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ms = motion_ms(FADE_MS, cx);
        let t = if ms == 0 { 1. } else { (self.shown.elapsed().as_secs_f32() * 1000. / ms as f32).min(1.) };
        if t < 1. {
            window.request_animation_frame();
        }
        // gpui puts the view at the pointer; the bubble is placed from there, and
        // its size is only known after layout, so it's estimated from the text
        let (x, y) = (f32::from(self.pointer.x), f32::from(self.pointer.y));
        let width = self.text.chars().count() as f32 * 7. + 20.;
        let left = (x - width / 2.).min(self.viewport.0 - width - EDGE).max(EDGE) - x;
        let above = y - POINTER_GAP - 32. >= EDGE;
        // a zero-size root, so gpui's own edge flipping leaves it alone
        div().size_0().child(
            div()
                .absolute()
                .left(px(left))
                .when(above, |d| d.bottom(px(POINTER_GAP)))
                .when(!above, |d| d.top(px(POINTER_GAP + 8.)))
                .opacity(t)
                .child(bubble(self.text.clone(), cx)),
        )
    }
}

/// A `DefaultToolTipStyle` bubble around `text`.
pub(crate) fn bubble(text: impl Into<SharedString>, cx: &App) -> gpui_kit::Div {
    let tip = Template::get(styles::DEFAULT_TOOL_TIP_STYLE).expect("tool tip template");
    let tip = Look::new(tip, &[], None, cx);
    let [pl, pt, pr, pb] = tip.edges(CONTROL, "Padding");
    let [bl, bt, br, bb] = tip.edges(CONTROL, "BorderThickness");
    div()
        .flex_none()
        .whitespace_nowrap()
        .pl(pl)
        .pt(pt)
        .pr(pr)
        .pb(pb)
        .rounded(tip.px(CONTROL, "CornerRadius"))
        .bg(tip.color(CONTROL, "Background"))
        .border_color(tip.color(CONTROL, "BorderBrush"))
        .border_l(bl)
        .border_t(bt)
        .border_r(br)
        .border_b(bb)
        // tooltips are their own root: nothing above sets the font, and gpui's
        // default family doesn't exist on the web
        .font_family(cx.winui().font_family.clone())
        .text_color(tip.color(CONTROL, "Foreground"))
        .text_size(tip.px(CONTROL, "FontSize"))
        .line_height(px(16.))
        .child(text.into())
}
