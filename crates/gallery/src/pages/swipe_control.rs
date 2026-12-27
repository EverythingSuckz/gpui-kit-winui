//! WinUI's SwipeControl.
use std::sync::{Arc, OnceLock};

use gpui_kit::{
    AnyElement, Context, ElementId, Hsla, Image, ImageFormat, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window,
    img, px, rgb, rgba, white,
};
use gpui_kit_winui::tokens::keys;
use gpui_kit_winui::{
    ActiveWinUiTheme as _, ListView, SwipeBehaviorOnInvoked, SwipeBrush, SwipeControl, SwipeItem, SwipeItems, SwipeMode,
};

use crate::{Gallery, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
pub(crate) struct State {
    // None until the item is first invoked: WinUI's page then keeps another glyph for "off"
    accepted: Option<bool>,
    flagged: Option<bool>,
    archived: bool,
    items: Vec<SharedString>,
    selected: Vec<usize>,
}

impl State {
    pub(crate) fn new(_window: &mut Window, _cx: &mut Context<Gallery>) -> Self {
        Self {
            accepted: None,
            flagged: None,
            archived: false,
            items: (1..=4).map(|i| format!("Swipe Item {i}").into()).collect(),
            selected: Vec::new(),
        }
    }
}

/// The sample's CoffeeCup.png, tinted as a monochrome BitmapIcon.
fn coffee_cup(dark: bool) -> Arc<Image> {
    static CUPS: OnceLock<[Arc<Image>; 2]> = OnceLock::new();
    let png = |bytes: &[u8]| Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec()));
    CUPS.get_or_init(|| {
        [png(include_bytes!("../../assets/CoffeeCupBlack.png")), png(include_bytes!("../../assets/CoffeeCupWhite.png"))]
    })[dark as usize]
        .clone()
}

/// The samples' content: a centred caption inside the control's 1px border.
fn caption(text: &'static str, border: Hsla) -> gpui_kit_winui::zoom::Div {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .border_color(border)
        .child(div().m(px(12.)).text_size(px(14.)).line_height(px(19.)).child(text))
}

impl Gallery {
    pub(crate) fn swipe_control_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let state = &self.swipe_control;
        let (accepted, flagged, archived) = (state.accepted, state.flagged, state.archived);
        let (rows, selected) = (state.items.clone(), state.selected.clone());
        let this = cx.entity().downgrade();
        let t = cx.winui();
        let dark = t.is_dark();
        let border = t.color(keys::BUTTON_BACKGROUND);
        // the samples' legacy brushes: ButtonBackgroundThemeBrush and AppBarItemForegroundThemeBrush
        let legacy_bg: Hsla = if dark { rgba(0x00000000) } else { rgba(0xb6b6b6b3) }.into();
        let legacy_fg: Hsla = if dark { white() } else { gpui_kit::black() };
        let control = |id: &'static str| SwipeControl::new(id).w(px(500.)).max_w_full().h(px(68.)).m(px(12.));
        let item = |text: &'static str| SwipeItem::new(text).background(legacy_bg).foreground(legacy_fg);

        let accept = {
            let this = this.clone();
            item(if accepted == Some(true) { "Cancel" } else { "Accept" })
                .icon(match accepted {
                    None => "\u{e8fb}",
                    Some(true) => "\u{e711}",
                    Some(false) => "\u{e10b}",
                })
                .on_invoked(move |_, cx| {
                    this.update(cx, |g, cx| {
                        g.swipe_control.accepted = Some(accepted != Some(true));
                        cx.notify();
                    })
                    .ok();
                })
        };
        let flag = {
            let this = this.clone();
            item(if flagged == Some(true) { "Unmark" } else { "Flag" })
                .icon(match flagged {
                    None => "\u{e7c1}",
                    Some(true) => "\u{eb4b}",
                    Some(false) => "\u{e129}",
                })
                .on_invoked(move |_, cx| {
                    this.update(cx, |g, cx| {
                        g.swipe_control.flagged = Some(flagged != Some(true));
                        cx.notify();
                    })
                    .ok();
                })
        };
        let reveal = control("swipe-reveal")
            .left_items(SwipeItems::new(SwipeMode::Reveal).item(accept).item(flag))
            .child(caption(
                match (accepted == Some(true), flagged == Some(true)) {
                    (true, false) => "Swipe Right - Accepted",
                    (true, true) => "Swipe Right - Accepted & Flagged",
                    (false, true) => "Swipe Right - Flagged",
                    (false, false) => "Swipe Right",
                },
                border,
            ));

        let archive = {
            let this = this.clone();
            SwipeItem::new("Archive").icon("\u{e7b8}").behavior_on_invoked(SwipeBehaviorOnInvoked::Close).on_invoked(move |_, cx| {
                this.update(cx, |g, cx| {
                    g.swipe_control.archived = !g.swipe_control.archived;
                    cx.notify();
                })
                .ok();
            })
        };
        let execute = control("swipe-execute")
            .right_items(SwipeItems::new(SwipeMode::Execute).item(archive))
            .child(caption(if archived { "Archived - Swipe Left" } else { "Swipe Left" }, border));

        let list_row = {
            let (this, rows) = (this.clone(), rows.clone());
            move |at: usize| {
                let name = rows[at].clone();
                let colored = |text: &'static str, glyph: &'static str, color: u32| {
                    SwipeItem::new(text).icon(glyph).background(Hsla::from(rgb(color))).foreground(white())
                };
                let delete = {
                    let (this, name) = (this.clone(), name.clone());
                    let delete = SwipeItem::new("Delete").icon("\u{e74d}").background(Hsla::from(rgb(0xff0000)));
                    // the row leaves as it is, without sliding shut first
                    delete.behavior_on_invoked(SwipeBehaviorOnInvoked::RemainOpen).on_invoked(move |_, cx| {
                        this.update(cx, |g, cx| {
                            let state = &mut g.swipe_control;
                            if let Some(at) = state.items.iter().position(|item| *item == name) {
                                state.items.remove(at);
                                state.selected.retain(|&i| i != at);
                                state.selected.iter_mut().filter(|i| **i > at).for_each(|i| *i -= 1);
                                cx.notify();
                            }
                        })
                        .ok();
                    })
                };
                let swipe = SwipeControl::new(ElementId::Name(format!("swipe-row-{name}").into()))
                    .h(px(68.))
                    .min_w(px(200.))
                    .left_items(
                        SwipeItems::new(SwipeMode::Reveal)
                            .item(colored("Reply All", "\u{e8c2}", 0x3e6fa7))
                            .item(colored("Open", "\u{e8c3}", 0xff9501)),
                    )
                    .right_items(SwipeItems::new(SwipeMode::Execute).item(delete))
                    .child(
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .border_t_1()
                            .border_color(border)
                            .child(div().m(px(12.)).text_size(px(24.)).line_height(px(32.)).child(name)),
                    );
                // the sample zeroes ListViewItem's padding
                div().ml(px(-16.)).mr(px(-12.)).child(swipe)
            }
        };
        let select = this.clone();
        let list = ListView::new("swipe-list")
            .w_full()
            .max_w(px(800.))
            .h(px(300.))
            .m(px(12.))
            .keyed_items(rows, list_row)
            .selected(selected)
            .on_selection_change(move |next, _, cx| {
                let next = next.to_vec();
                select
                    .update(cx, |g, cx| {
                        g.swipe_control.selected = next;
                        cx.notify();
                    })
                    .ok();
            });

        let lock = SwipeItem::new("Lock")
            .icon("\u{e72e}")
            .background(SwipeBrush::Gradient(vec![
                (0., rgb(0x8990f9).into()),
                (0.5, rgb(0x5b66fb).into()),
                (1., rgb(0x5c1df4).into()),
            ]))
            .behavior_on_invoked(SwipeBehaviorOnInvoked::Close);
        let gradient = control("swipe-gradient")
            .right_items(SwipeItems::new(SwipeMode::Execute).item(lock))
            .child(caption("Swipe Left", border));

        let cup = coffee_cup(dark);
        let coffee = item("Coffee").icon_element(move |_| img(cup.clone()).w(px(16.)).h(px(14.)).into_any_element());
        let custom = control("swipe-custom")
            .left_items(SwipeItems::new(SwipeMode::Reveal).item(coffee))
            .child(caption("Swipe Right", border));

        vec![
            self.example(
                "swipe-reveal",
                sample(include_str!("../../samples/SwipeControlSwipeRightRevealActions.txt"), &[]),
                reveal,
                None,
                None,
                cx,
            ),
            self.example(
                "swipe-execute",
                sample(include_str!("../../samples/SwipeControlSwipeLeftInvokeExecute.txt"), &[]),
                execute,
                None,
                None,
                cx,
            ),
            self.example("swipe-list", sample(include_str!("../../samples/SwipeControlCustomSwipeListview.txt"), &[]), list, None, None, cx),
            self.example(
                "swipe-gradient",
                sample(include_str!("../../samples/SwipeControlGradientBackground.txt"), &[]),
                gradient,
                None,
                None,
                cx,
            ),
            self.example("swipe-custom", sample(include_str!("../../samples/SwipeControlCustomIcons.txt"), &[]), custom, None, None, cx),
        ]
    }
}
