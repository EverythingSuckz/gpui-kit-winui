use gpui_kit::{AnyElement, App, Context, Div, FontWeight, Hsla, IntoElement, ParentElement, Styled, WeakEntity, Window, div, px, rgb};
use gpui_kit_winui::{ActiveWinUiTheme as _, ItemsLayout, ItemsView, SelectorBar, SelectorBarItem, tokens::keys};

use crate::{Gallery, PageTransition, body, sample};

/// State the page's samples keep between frames.
#[derive(Default)]
pub(crate) struct State {
    basic: Option<usize>,
    /// Page1 is selected at first (IsSelected).
    page: usize,
    /// When the frame last navigated, and which way it slid.
    navigated: Option<(web_time::Instant, PageTransition)>,
    /// Pink is selected at first.
    collection: usize,
}

/// Pink, Plum and PowderBlue, with how many swatches each shows.
const COLLECTIONS: [(u32, usize); 3] = [(0xffc0cb, 5), (0xdda0dd, 7), (0xb0e0e6, 4)];

fn update(this: &WeakEntity<Gallery>, cx: &mut App, f: impl FnOnce(&mut State)) {
    this.update(cx, |g, cx| {
        f(&mut g.selector_bar);
        cx.notify();
    })
    .ok();
}

impl Gallery {
    pub(crate) fn selector_bar_samples(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let basic = self.example(
            "selector-bar-basic",
            sample(include_str!("../../samples/SelectorBarBasic.txt"), &[]),
            SelectorBar::new("SelectorBarBasic")
                .item(SelectorBarItem::new("Recent").icon("\u{e121}"))
                .item(SelectorBarItem::new("Shared").icon("\u{e72d}"))
                .item(SelectorBarItem::new("Favorites").icon("\u{e113}"))
                .selected_index(self.selector_bar.basic)
                .on_change({
                    let this = this.clone();
                    move |i, _, cx| {
                        let i = *i;
                        update(&this, cx, |s| s.basic = Some(i))
                    }
                }),
            None,
            None,
            cx,
        );

        let page = self.selector_bar.page;
        let (dx, alpha) = match self.selector_bar.navigated {
            Some((at, way)) => {
                let ms = at.elapsed().as_secs_f32() * 1000.;
                if ms < PageTransition::MS {
                    window.request_animation_frame();
                }
                let (dx, _, alpha) = way.frame(ms, false);
                (dx, alpha)
            }
            None => (0., 1.),
        };
        let frame_page = div()
            .w_full()
            .overflow_hidden()
            .child(div().relative().left(px(dx)).opacity(alpha).child(sample_page(page, cx)));
        let frame = self.example(
            "selector-bar-frame",
            sample(include_str!("../../samples/SelectorBarFrameSlide.txt"), &[]),
            div()
                .flex()
                .flex_col()
                .items_start()
                .child(
                    SelectorBar::new("SelectorBarFrame")
                        .items((1..=5).map(|n| SelectorBarItem::new(format!("Page{n}"))))
                        .selected_index(Some(page))
                        .on_change({
                            let this = this.clone();
                            move |i, _, cx| {
                                let i = *i;
                                update(&this, cx, |s| {
                                    // SelectorBar2_SelectionChanged: FromRight going forward, FromLeft going back
                                    let way = if i > s.page { PageTransition::FromRight } else { PageTransition::FromLeft };
                                    s.navigated = Some((web_time::Instant::now(), way));
                                    s.page = i;
                                })
                            }
                        }),
                )
                .child(frame_page),
            None,
            None,
            cx,
        );

        let collection = self.selector_bar.collection;
        let (color, count) = COLLECTIONS[collection];
        let collections = self.example(
            "selector-bar-collections",
            sample(include_str!("../../samples/SelectorBarCollections.txt"), &[]),
            div()
                .flex()
                .flex_col()
                .items_start()
                .child(
                    SelectorBar::new("SelectorBarCollections")
                        .items(["Pink", "Plum", "PowderBlue"].map(SelectorBarItem::new))
                        .selected_index(Some(collection))
                        .on_change({
                            let this = this.clone();
                            move |i, _, cx| {
                                let i = *i;
                                update(&this, cx, |s| s.collection = i)
                            }
                        }),
                )
                .child(
                    ItemsView::new("SelectorBarCollectionsItems")
                        .layout(ItemsLayout::HorizontalStack { spacing: 8. })
                        .items((0..count).map(|_| div().w(px(112.)).h(px(82.)).bg(rgb(color))))
                        // ColorsTemplate's ItemContainer Margin="4"
                        .w_full()
                        .p(px(4.)),
                ),
            None,
            None,
            cx,
        );

        vec![basic, frame, collections]
    }
}

const LOREM: &str = "Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat. Duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariatur. Excepteur sint occaecat cupidatat non proident, sunt in culpa qui officia deserunt mollit anim id est laborum.";
/// SamplePages' TileHeight.
const TILE: f32 = 150.;

/// A Grid cell: a MinHeight tile with a margin, `weight` star columns wide.
fn tile(weight: f32, margin: f32, color: impl Into<Hsla>) -> Div {
    div().flex_grow(weight).flex_basis(px(0.)).min_w_0().h(px(TILE)).m(px(margin)).bg(color.into())
}

fn row(children: impl IntoIterator<Item = Div>) -> Div {
    div().flex().w_full().children(children)
}

fn ellipse(size: f32, color: u32) -> Div {
    div().flex_none().size(px(size)).rounded_full().bg(rgb(color))
}

/// WinUI-Gallery's SampleSupport/SamplePages, the Frame's five pages.
fn sample_page(page: usize, cx: &App) -> AnyElement {
    let accent = cx.winui().color(keys::SYSTEM_CONTROL_BACKGROUND_ACCENT_BRUSH);
    let text = |margin_y: f32, margin_x: f32| body(LOREM).mx(px(margin_x)).my(px(margin_y));
    match page {
        0 => div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .child(div().flex_none().min_w(px(250.)).m(px(5.)).bg(accent))
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .child(row([tile(1., 6., rgb(0xa9a9a9)), tile(1., 6., rgb(0xd3d3d3))]))
                            .child(row([tile(1., 6., rgb(0xd3d3d3)), tile(1., 6., rgb(0xa9a9a9))])),
                    ),
            )
            .child(text(12., 6.))
            .into_any_element(),
        1 => div()
            .flex()
            .items_start()
            .child(div().flex_none().w(px(150.)).h(px(200.)).m(px(12.)).bg(accent))
            .child(
                div()
                    .flex_1()
                    .min_h(px(200.))
                    .m(px(12.))
                    .child(
                        div()
                            .mb(px(12.))
                            .text_size(px(28.))
                            .line_height(px(36.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Lorem ipsum dolor sit amet, consectetur adipiscing elit"),
                    )
                    .child(body(LOREM)),
            )
            .into_any_element(),
        2 => div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .child(div().flex_grow(2.).flex_basis(px(0.)).min_h(px(2. * TILE + 10.)).m(px(5.)).bg(rgb(0xd3d3d3)))
                    .child(
                        div()
                            .flex_grow(2.)
                            .flex_basis(px(0.))
                            .flex()
                            .flex_col()
                            .child(row([tile(1., 5., rgb(0xa9a9a9)), tile(1., 5., rgb(0xd3d3d3))]))
                            .child(row([tile(1., 5., rgb(0x808080)), tile(1., 5., rgb(0xa9a9a9))])),
                    ),
            )
            .child(text(5., 5.))
            .into_any_element(),
        3 => div()
            .flex()
            .flex_col()
            .child(row([tile(2., 5., rgb(0xe9967a)), tile(1., 5., rgb(0x8b0000)), tile(1., 5., rgb(0xf08080))]))
            .child(row([tile(1., 5., rgb(0xf08080)), tile(1., 5., rgb(0x8b0000)), tile(2., 5., rgb(0xcd5c5c))]))
            .child(text(5., 5.))
            .into_any_element(),
        _ => {
            let centred = |weight: f32, child: Div| {
                div().flex_grow(weight).flex_basis(px(0.)).min_w_0().flex().items_center().justify_center().child(child)
            };
            div()
                .flex()
                .flex_col()
                .child(row([tile(1., 5., rgb(0xf0e68c)), tile(1., 5., rgb(0xbdb76b)), centred(4., ellipse(150., 0x8fbc8f))]))
                .child(row([centred(2., ellipse(75., 0x3cb371)), tile(4., 5., rgb(0x556b2f))]))
                .child(text(5., 5.))
                .into_any_element()
        }
    }
}
