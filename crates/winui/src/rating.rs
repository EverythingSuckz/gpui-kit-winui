use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::Disableable;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Bounds, ElementId, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Pixels,
    Refineable as _, RenderOnce, SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled, Window,
    canvas, px,
};

use crate::ActiveWinUiTheme as _;
use crate::templates::{Look, Template, styles};
use crate::tokens::keys;
use crate::zoom::div;

type ChangeHandler = Rc<dyn Fn(&Option<f32>, &mut Window, &mut App)>;

const CAPTION_SPACING: f32 = 12.;
const PART: &str = "ForegroundContentPresenter";

#[derive(Default)]
struct Pointer {
    bounds: Bounds<Pixels>,
    x: Option<f32>,
}

/// A WinUI 3 rating control: a row of stars set by clicking one, with an
/// optional caption. The rating template's states colour the stars.
#[derive(IntoElement)]
pub struct RatingControl {
    id: ElementId,
    value: Option<f32>,
    placeholder: Option<f32>,
    max_rating: u32,
    caption: Option<SharedString>,
    clear_enabled: bool,
    read_only: bool,
    disabled: bool,
    on_change: Option<ChangeHandler>,
    style: StyleRefinement,
}

impl RatingControl {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            value: None,
            placeholder: None,
            max_rating: 5,
            caption: None,
            clear_enabled: true,
            read_only: false,
            disabled: false,
            on_change: None,
            style: StyleRefinement::default(),
        }
    }

    /// The rating, or `None` when unset.
    pub fn value(mut self, value: Option<f32>) -> Self {
        self.value = value;
        self
    }

    /// Shown, in the placeholder colour, while there is no rating.
    pub fn placeholder_value(mut self, value: Option<f32>) -> Self {
        self.placeholder = value;
        self
    }

    pub fn max_rating(mut self, max: u32) -> Self {
        self.max_rating = max.max(1);
        self
    }

    pub fn caption(mut self, caption: impl Into<SharedString>) -> Self {
        self.caption = Some(caption.into());
        self
    }

    /// Whether clicking the current rating clears it; on by default.
    pub fn clear_enabled(mut self, enabled: bool) -> Self {
        self.clear_enabled = enabled;
        self
    }

    pub fn read_only(mut self, read_only: bool) -> Self {
        self.read_only = read_only;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Called with the new rating, `None` once cleared.
    pub fn on_change(mut self, handler: impl Fn(&Option<f32>, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl Disableable for RatingControl {
    fn disabled(self, disabled: bool) -> Self {
        RatingControl::disabled(self, disabled)
    }
}

impl Styled for RatingControl {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// RatingControl::SetRatingTo: what a click (or key) on `rating` leaves.
fn next_rating(old: Option<f32>, rating: f32, max: u32, clear_enabled: bool, from_mouse: bool) -> Option<Option<f32>> {
    let rating = rating.clamp(0., max as f32);
    if old.is_none() && rating == 0. {
        return None;
    }
    Some(if !clear_enabled && rating <= 0. {
        Some(1.)
    } else if Some(rating) == old && clear_enabled && (rating != max as f32 || from_mouse) {
        None
    } else if rating > 0. {
        Some(rating)
    } else {
        None
    })
}

impl RenderOnce for RatingControl {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = ElementId::NamedChild(Arc::new(self.id.clone()), "winui-rating".into());
        let pointer = window.use_keyed_state(key, cx, |_, _| Pointer::default());
        let interactive = !self.read_only && !self.disabled;
        let hover_x = pointer.read(cx).x.filter(|_| interactive);
        let theme = cx.winui();
        let size = theme.number(keys::RATING_CONTROL_FONT_SIZE_FOR_RENDERING) / 2.;
        let spacing = theme.number(keys::RATING_CONTROL_ITEM_SPACING);
        let n = self.max_rating;
        let width = n as f32 * size + (n as f32 - 1.) * spacing;

        let (state, shown) = if let Some(x) = hover_x {
            let hovered = (x / width * n as f32).ceil().clamp(0., n as f32);
            let state = match (self.value, self.placeholder) {
                (Some(_), _) => "PointerOverSet",
                (None, None) => "PointerOverPlaceholder",
                (None, Some(_)) => "PointerOverUnselected",
            };
            (state, hovered)
        } else if let Some(v) = self.value {
            ("Set", v)
        } else if let Some(p) = self.placeholder {
            ("Placeholder", p)
        } else {
            ("Set", 0.)
        };
        let state = if self.disabled { "Disabled" } else { state };
        let template = Template::get(styles::DEFAULT_RATING_CONTROL_STYLE).expect("rating template");
        let look = Look::new(template, &[state], None, cx);
        let theme = &look.theme;
        let fill = look.color(PART, "Foreground");
        let unset = theme.color(keys::RATING_CONTROL_UNSELECTED_FOREGROUND);
        let caption_fg = theme.color(keys::RATING_CONTROL_CAPTION_FOREGROUND);
        let symbol = theme.symbol_font();

        let stars = (0..n).map(|i| {
            let center = size * (i as f32 + 0.5) + i as f32 * spacing;
            // WinUI's swell expression never gets the pointer (its focal point
            // stays at -100), so every star sits at the 0.5 floor
            let glyph = size;
            let filled = (shown - i as f32).clamp(0., 1.);
            let star = |text: &'static str, color| {
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size(px(glyph))
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_family(symbol.clone())
                    .text_size(px(glyph))
                    .line_height(px(glyph))
                    .text_color(color)
                    .child(text)
            };
            div()
                .absolute()
                .left(px(center - glyph / 2.))
                .top(px(size / 2. - glyph / 2.))
                .size(px(glyph))
                .child(star("\u{e734}", unset))
                .when(filled > 0., |s| {
                    s.child(div().absolute().top_0().left_0().h(px(glyph)).w(px(glyph * filled)).overflow_hidden().child(star("\u{e735}", fill)))
                })
        });

        let measure = {
            let pointer = pointer.clone();
            canvas(
                move |bounds, _, cx| {
                    if pointer.read(cx).bounds != bounds {
                        pointer.update(cx, |p, _| p.bounds = bounds);
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0()
        };
        let (hover, moved, click) = (pointer.clone(), pointer.clone(), pointer.clone());
        let on_change = self.on_change;
        let (value, clear_enabled) = (self.value, self.clear_enabled);
        let row = div()
            .id(self.id.clone())
            .relative()
            .flex_none()
            .w(px(width))
            .h(px(size))
            .children(stars)
            .child(measure)
            .when(interactive, |row| {
                row.on_hover(move |over, _, cx| {
                    if !*over {
                        hover.update(cx, |p, cx| {
                            p.x = None;
                            cx.notify();
                        });
                    }
                })
                .on_mouse_move(move |e, _, cx| {
                    moved.update(cx, |p, cx| {
                        p.x = Some((e.position.x - p.bounds.left()).as_f32());
                        cx.notify();
                    });
                })
                .on_mouse_up(MouseButton::Left, move |e, window, cx| {
                    let b = click.read(cx).bounds;
                    let pct = (e.position.x - b.left()).as_f32() / b.size.width.as_f32();
                    let rating = (pct * n as f32).ceil();
                    if let (Some(next), Some(on_change)) = (next_rating(value, rating, n, clear_enabled, true), on_change.as_ref()) {
                        on_change(&next, window, cx);
                    }
                })
            });

        let mut root = div()
            .flex()
            .items_center()
            .min_h(px(32.))
            .child(row)
            .when_some(self.caption, |r, caption| {
                r.child(div().ml(px(CAPTION_SPACING)).text_size(px(12.)).line_height(px(16.)).text_color(caption_fg).child(caption))
            });
        root.style().refine(&self.style);
        root
    }
}

#[cfg(test)]
mod tests {
    use super::next_rating;

    #[test]
    fn clicks_follow_set_rating_to() {
        assert_eq!(next_rating(None, 3., 5, true, true), Some(Some(3.)));
        assert_eq!(next_rating(Some(3.), 3., 5, true, true), Some(None));
        assert_eq!(next_rating(Some(3.), 3., 5, false, true), Some(Some(3.)));
        assert_eq!(next_rating(None, 0., 5, true, true), None);
        assert_eq!(next_rating(Some(2.), 0., 5, false, false), Some(Some(1.)));
    }
}
