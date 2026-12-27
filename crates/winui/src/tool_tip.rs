//! WinUI's `ToolTip`, shown through gpui's `.tooltip()`.

use std::rc::Rc;

use gpui_kit::{
    AnyView, App, AppContext as _, Bounds, Context, IntoElement, ParentElement as _, Pixels, Point, Render, SharedString, Styled, Task,
    TextRun, Window, font, px,
};
use web_time::{Duration, Instant};

use crate::ActiveWinUiTheme as _;
use crate::templates::{CONTROL, Look, Template, styles};
use crate::tokens::WinUiTheme;
use crate::visual::motion_ms;
use crate::zoom::div;

// the ToolTip's open fade (FadeInThemeAnimation)
const FADE_MS: u32 = 167;
// DEFAULT_MOUSE_OFFSET (ToolTip_Partial.h), unless the tip sets its own
const MOUSE_OFFSET: f32 = 20.;
// DEFAULT_SHOW_DURATION_SECONDS (ToolTipService_Partial.h): the SPI_GETMESSAGEDURATION default
const SHOW_DURATION: Duration = Duration::from_secs(5);
// ToolTipMaxWidth
const MAX_WIDTH: f32 = 320.;
const LINE_HEIGHT: f32 = 16.;

/// `ToolTip.Placement`: the side of the pointer, or of the placement rect's
/// edge the pointer was moved to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToolTipPlacement {
    #[default]
    Top,
    Bottom,
    Left,
    Right,
}

type PlacementRect = Rc<dyn Fn() -> Bounds<Pixels>>;

/// A tool tip with `ToolTip`'s properties. [`ToolTip::build`] makes what
/// `.tooltip()` takes; [`tool_tip`] is the shorthand for text alone.
/// WinUI waits 800ms before showing one: pair it with
/// `.tooltip_show_delay(..)` (gpui's default is 500ms).
///
/// ```ignore
/// div().id("save").tooltip(ToolTip::new("Save").placement(ToolTipPlacement::Right).build())
/// ```
#[derive(Clone)]
pub struct ToolTip {
    text: SharedString,
    placement: ToolTipPlacement,
    horizontal_offset: Option<Pixels>,
    vertical_offset: Option<Pixels>,
    placement_rect: Option<PlacementRect>,
}

impl ToolTip {
    pub fn new(text: impl Into<SharedString>) -> Self {
        Self {
            text: text.into(),
            placement: ToolTipPlacement::Top,
            horizontal_offset: None,
            vertical_offset: None,
            placement_rect: None,
        }
    }

    pub fn placement(mut self, placement: ToolTipPlacement) -> Self {
        self.placement = placement;
        self
    }

    pub fn horizontal_offset(mut self, offset: Pixels) -> Self {
        self.horizontal_offset = Some(offset);
        self
    }

    pub fn vertical_offset(mut self, offset: Pixels) -> Self {
        self.vertical_offset = Some(offset);
        self
    }

    /// `PlacementRect`, in window coordinates and read as the tip opens: a
    /// pointer inside it is moved to its `placement` edge.
    pub fn placement_rect(mut self, rect: impl Fn() -> Bounds<Pixels> + 'static) -> Self {
        self.placement_rect = Some(Rc::new(rect));
        self
    }

    /// The closure for `.tooltip()`.
    pub fn build(self) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
        // the tip is its own root: it takes the theme of what it's on along
        let theme = crate::requested_theme::current();
        move |window, cx| {
            let pointer = window.mouse_position();
            let (tip, theme) = (self.clone(), theme.clone());
            cx.new(|cx: &mut Context<ToolTipView>| {
                let expire = cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(SHOW_DURATION).await;
                    this.update(cx, |view, cx| {
                        view.expired = true;
                        cx.notify();
                    })
                    .ok();
                });
                ToolTipView { tip, theme, pointer, shown: Instant::now(), expired: false, _expire: expire }
            })
            .into()
        }
    }
}

/// A WinUI tool tip for `.tooltip()` on any stateful element:
/// `div().id("save").tooltip(tool_tip("Save"))`. Like WinUI's, it shows
/// centred above the pointer and fades in.
pub fn tool_tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    ToolTip::new(text).build()
}

/// `ToolTipPositioning::QueryRelativePosition`: the tip on the preferred side
/// of `dock`, else the first side with room, shifted into the window. Rects are
/// left, top, right, bottom; offsets may leave `dock` inside out.
fn place(dock: [f32; 4], size: (f32, f32), view: (f32, f32), preferred: ToolTipPlacement) -> (f32, f32) {
    use ToolTipPlacement::{Bottom, Left, Right, Top};
    let [l, t, r, b] = dock;
    let (w, h) = size;
    let fits = |side| match side {
        Top => view.0 >= w && t >= h,
        Bottom => view.0 >= w && view.1 - b >= h,
        Left => l >= w && view.1 >= h,
        Right => view.0 - r >= w && view.1 >= h,
    };
    let order = match preferred {
        Top => [Top, Bottom, Left, Right],
        Bottom => [Bottom, Top, Left, Right],
        Left => [Left, Right, Top, Bottom],
        Right => [Right, Left, Top, Bottom],
    };
    let side = order.into_iter().find(|&side| fits(side)).unwrap_or(preferred);
    let (cx, cy) = ((l + r) / 2., (t + b) / 2.);
    let (x, y) = match side {
        Top => (cx - w / 2., t - h),
        Bottom => (cx - w / 2., b),
        Left => (l - w, cy - h / 2.),
        Right => (r, cy - h / 2.),
    };
    (x.min(view.0 - w).max(0.), y.min(view.1 - h).max(0.))
}

struct ToolTipView {
    tip: ToolTip,
    theme: Option<Rc<WinUiTheme>>,
    pointer: Point<Pixels>,
    shown: Instant,
    expired: bool,
    _expire: Task<()>,
}

impl Render for ToolTipView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.expired {
            return div().size_0();
        }
        let ms = motion_ms(FADE_MS, cx);
        let t = if ms == 0 { 1. } else { (self.shown.elapsed().as_secs_f32() * 1000. / ms as f32).min(1.) };
        if t < 1. {
            window.request_animation_frame();
        }

        let _scope = self.theme.as_deref().map(|theme| theme.clone().enter(cx));
        // the size decides the position, so it's measured ahead of layout
        let style = Template::get(styles::DEFAULT_TOOL_TIP_STYLE).expect("tool tip template");
        let style = Look::new(style, &[], None, cx);
        let [pl, pt, pr, pb] = style.edges(CONTROL, "Padding");
        let [bl, bt, br, bb] = style.edges(CONTROL, "BorderThickness");
        let font_size = style.px(CONTROL, "FontSize");
        let chrome_w = (pl + pr + bl + br).as_f32();
        let run = TextRun {
            len: self.tip.text.len(),
            font: font(cx.winui().font_family.clone()),
            color: style.color(CONTROL, "Foreground"),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let text = self.tip.text.clone();
        let natural = window.text_system().shape_line(text.clone(), font_size, std::slice::from_ref(&run), None).width.as_f32();
        let wraps = natural.ceil() + chrome_w > MAX_WIDTH;
        let lines = if wraps {
            window
                .text_system()
                .shape_text(text.clone(), font_size, &[run], Some(px(MAX_WIDTH - chrome_w)), None)
                .map_or(1, |lines| lines.iter().map(|l| l.wrap_boundaries().len() + 1).sum())
        } else {
            1
        };
        let width = if wraps { MAX_WIDTH } else { natural.ceil() + chrome_w };
        let height = lines as f32 * LINE_HEIGHT + (pt + pb + bt + bb).as_f32();

        let (mut x, mut y) = (self.pointer.x.as_f32(), self.pointer.y.as_f32());
        // MovePointToPointerToolTipShowPosition
        if let Some(rect) = self.tip.placement_rect.as_ref().map(|r| r()).filter(|r| r.contains(&self.pointer)) {
            match self.tip.placement {
                ToolTipPlacement::Left => x = rect.left().as_f32(),
                ToolTipPlacement::Right => x = rect.right().as_f32(),
                ToolTipPlacement::Top => y = rect.top().as_f32(),
                ToolTipPlacement::Bottom => y = rect.bottom().as_f32(),
            }
        }
        let h = self.tip.horizontal_offset.map_or(MOUSE_OFFSET, Pixels::as_f32);
        let v = self.tip.vertical_offset.map_or(MOUSE_OFFSET, Pixels::as_f32);
        let view = window.viewport_size();
        let (left, top) =
            place([x - h, y - v, x + h, y + v], (width, height), (view.width.as_f32(), view.height.as_f32()), self.tip.placement);
        // gpui puts the view a pixel past the pointer; a zero-size root keeps
        // its own edge flipping out of the way
        let origin = (self.pointer.x.as_f32() + 1., self.pointer.y.as_f32() + 1.);
        let bubble = bubble(text, cx);
        div().size_0().child(
            div()
                .absolute()
                .left(px(left - origin.0))
                .top(px(top - origin.1))
                .opacity(t)
                .child(if wraps { bubble.w(px(MAX_WIDTH)).whitespace_normal() } else { bubble }),
        )
    }
}

/// A `DefaultToolTipStyle` bubble around `text`.
pub(crate) fn bubble(text: impl Into<SharedString>, cx: &App) -> crate::zoom::Div {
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
        .line_height(px(LINE_HEIGHT))
        .child(text.into())
}

#[cfg(test)]
mod tests {
    use super::{ToolTipPlacement::*, place};

    #[test]
    fn placement_follows_winui() {
        let view = (1000., 800.);
        let dock = [380., 280., 420., 320.];
        assert_eq!(place(dock, (100., 30.), view, Top), (350., 250.));
        assert_eq!(place(dock, (100., 30.), view, Right), (420., 285.));
        // no room above: below
        assert_eq!(place([380., -10., 420., 30.], (100., 30.), view, Top), (350., 30.));
        // VerticalOffset="-80" turns the rect inside out: the tip ends 80 below the pointer
        assert_eq!(place([380., 380., 420., 220.], (100., 30.), view, Top), (350., 350.));
    }
}
