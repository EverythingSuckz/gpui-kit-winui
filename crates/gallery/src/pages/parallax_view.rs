//! WinUI Gallery's ParallaxView page.
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, Entity, Pixels, ScrollHandle, Size, Window, hsla, px, rgb, white};
use gpui_kit_winui::tokens::keys;
use gpui_kit_winui::{ActiveWinUiTheme as _, ListView, ParallaxView, ScrollView, ScrollViewState, SmoothImage};

use crate::{Gallery, catalog, more_pages, sample};
use gpui_kit_winui::zoom::div;

/// The example's part of a ControlExample 750 high.
const HEIGHT: f32 = 634.;

const RECTANGLES: [u32; 19] = [
    0xf0f8ff, // AliceBlue
    0xfaebd7, // AntiqueWhite
    0x00ffff, // Aqua
    0x7fffd4, // Aquamarine
    0xf0ffff, // Azure
    0xf5f5dc, // Beige
    0xffe4c4, // Bisque
    0xffebcd, // BlanchedAlmond
    0x8a2be2, // BlueViolet
    0xa52a2a, // Brown
    0xdeb887, // BurlyWood
    0x5f9ea0, // CadetBlue
    0x7fff00, // Chartreuse
    0xd2691e, // Chocolate
    0xff7f50, // Coral
    0x6495ed, // CornflowerBlue
    0xfff8dc, // Cornsilk
    0xdc143c, // Crimson
    0x00ffff, // Cyan
];

/// State the page's samples keep between frames.
pub(crate) struct State {
    list: ScrollHandle,
    selected: Vec<usize>,
    scroll_view: Entity<ScrollViewState>,
}

impl State {
    pub(crate) fn new(cx: &mut Context<Gallery>) -> Self {
        Self { list: ScrollHandle::new(), selected: Vec::new(), scroll_view: cx.new(|_| ScrollViewState::new()) }
    }
}

/// cliff.jpg, 400 by 266, as large as it takes to cover the size.
fn picture(size: Size<Pixels>, _: &mut Window, _: &mut App) -> SmoothImage {
    let scale = (size.width / px(400.)).max(size.height / px(266.));
    SmoothImage::new("cliff", more_pages::cliff(), px(400. * scale), px(266. * scale))
}

fn title(text: &'static str) -> gpui_kit_winui::zoom::Div {
    div().w_full().flex().justify_center().child(div().min_w_0().max_w(px(280.)).text_size(px(28.)).line_height(px(37.)).text_color(white()).child(text))
}

impl Gallery {
    pub(crate) fn parallax_view_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let state = &self.parallax_view;
        let text = cx.winui().color(keys::SYSTEM_CONTROL_FOREGROUND_ALT_HIGH_BRUSH);
        let mut titles: Vec<&'static str> = catalog::GROUPS.iter().flat_map(|group| group.items).map(|item| item.title).collect();
        titles.sort_by_key(|title| title.to_lowercase());
        let list = ListView::new("parallax-list")
            .absolute()
            .inset_0()
            .bg(hsla(0., 0., 0., 0.5))
            .track_scroll(&state.list)
            .header(title("Scroll the list to see parallaxing of image"))
            .items(titles.into_iter().map(|title| div().text_color(text).child(title)))
            .selected(state.selected.clone())
            .on_selection_change(move |selected, _, cx| {
                let selected = selected.to_vec();
                this.update(cx, |g, cx| {
                    g.parallax_view.selected = selected;
                    cx.notify();
                })
                .ok();
            });
        let on_list = div()
            .relative()
            .w_full()
            .h(px(HEIGHT))
            .child(ParallaxView::new("parallaxView", picture).source(&state.list).vertical_shift(500.))
            .child(list);

        let handle = state.scroll_view.read(cx).handle().clone();
        let rectangles = ScrollView::new("parallax-scroll")
            .state(&state.scroll_view)
            .absolute()
            .top_0()
            .left_0()
            .w(px(150.))
            .h(px(HEIGHT))
            .child(div().children(RECTANGLES.map(|color| div().h(px(150.)).bg(rgb(color)))));
        let on_scroll_view = div()
            .relative()
            .w_full()
            .h(px(HEIGHT))
            .child(ParallaxView::new("parallaxView2", picture).source(&handle).vertical_shift(500.))
            .child(title("Scroll the rectangles to see parallaxing of image").absolute().top_0().left_0())
            .child(rectangles);
        vec![
            self.example(
                "parallax-list",
                sample(include_str!("../../samples/ParallaxViewParallaxListview.txt"), &[]),
                on_list,
                None,
                None,
                cx,
            ),
            self.example(
                "parallax-scroll",
                sample(include_str!("../../samples/ParallaxViewParallaxScrollview.txt"), &[]),
                on_scroll_view,
                None,
                None,
                cx,
            ),
        ]
    }
}
