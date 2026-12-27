//! The PullToRefresh page: WinUI-Gallery's PullToRefreshPage samples.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use gpui_kit::{AnyElement, Context, Image, ImageFormat, IntoElement, ParentElement, Styled, img, px};
use gpui_kit_winui::{ActiveWinUiTheme as _, ListView, RefreshContainer, RefreshDeferral, tokens::keys};

use super::{Gallery, sample};
use gpui_kit_winui::zoom::div;

pub fn controls() -> Vec<String> {
    "AcrylicBrush ColorPicker NavigationView ParallaxView PersonPicture PullToRefreshPage RatingsControl RevealBrush TreeView"
        .split(' ')
        .map(String::from)
        .collect()
}

pub fn friends() -> Vec<String> {
    "Mike Ben Barbra Claire Justin Shawn Drew Lili".split(' ').map(String::from).collect()
}

fn sun(dark: bool) -> Arc<Image> {
    static IMAGES: OnceLock<[Arc<Image>; 2]> = OnceLock::new();
    let [white, black] = IMAGES.get_or_init(|| {
        [include_bytes!("../assets/SunWhite.png").as_slice(), include_bytes!("../assets/SunBlack.png").as_slice()]
            .map(|bytes| Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec())))
    });
    if dark { white.clone() } else { black.clone() }
}

impl Gallery {
    pub(super) fn pull_to_refresh_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let t = cx.winui();
        let border = t.color(keys::TEXT_CONTROL_BORDER_BRUSH);
        let dark = t.is_dark();

        let refresh = |side: usize| {
            let this = this.clone();
            move |deferral: RefreshDeferral, _: &mut gpui_kit::Window, cx: &mut gpui_kit::App| {
                this.update(cx, |_, cx| {
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(if side == 0 { 500 } else { 800 })).await;
                        this.update(cx, |g, cx| {
                            let n = g.ptr_added[side];
                            g.ptr_added[side] += 1;
                            g.ptr_items[side].insert(0, if side == 0 { format!("NewControl {n}") } else { format!("New Friend {n}") });
                            for i in &mut g.ptr_sel[side] {
                                *i += 1;
                            }
                            deferral.complete(cx);
                            cx.notify();
                        })
                        .ok();
                    })
                    .detach();
                })
                .ok();
            }
        };
        let list = |side: usize, id: &'static str| {
            let this = this.clone();
            ListView::new(id)
                .h(px(200.))
                .border_1()
                .border_color(border)
                .track_scroll(&self.ptr_scroll[side])
                .items(self.ptr_items[side].iter().map(|s| div().child(s.clone())))
                .selected(self.ptr_sel[side].clone())
                .on_selection_change(move |sel, _, cx| {
                    let sel = sel.to_vec();
                    this.update(cx, |g, cx| {
                        g.ptr_sel[side] = sel;
                        cx.notify();
                    })
                    .ok();
                })
        };

        let basic = self.example(
            "ptr-basic",
            sample(include_str!("../samples/BasicPulltorefresh.txt"), &[]),
            div().child(
                RefreshContainer::new("rc")
                    .track_scroll(&self.ptr_scroll[0])
                    .on_refresh_requested(refresh(0))
                    .child(list(0, "lv").min_w(px(200.))),
            ),
            None,
            None,
            cx,
        );
        let custom = self.example(
            "ptr-custom",
            sample(include_str!("../samples/CustomIconPulltorefresh.txt"), &[]),
            div().child(
                RefreshContainer::new("rc2")
                    .track_scroll(&self.ptr_scroll[1])
                    .indicator(img(sun(dark)).size(px(35.)))
                    .on_refresh_requested(refresh(1))
                    .child(list(1, "lv2").w(px(200.))),
            ),
            None,
            None,
            cx,
        );
        vec![basic.into_any_element(), custom.into_any_element()]
    }
}
