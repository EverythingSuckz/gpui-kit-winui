//! WinUI's SplitView.
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, Context, Entity, FontWeight, SharedString, Window, px, rgb};
use gpui_kit_winui::tokens::keys;
use gpui_kit_winui::{
    ActiveWinUiTheme as _, ComboBox, ListView, Slider, SliderEvent, SliderState, SplitView, SplitViewDisplayMode, SplitViewPanePlacement,
    ToggleButton, ToggleSwitch,
};

use crate::{Gallery, sample};
use gpui_kit_winui::zoom::div;

/// NavLinks, with the glyphs of their `Symbol` values.
const NAV_LINKS: [(&str, &str); 4] = [("People", "\u{e125}"), ("Globe", "\u{e12b}"), ("Message", "\u{e15f}"), ("Mail", "\u{e119}")];

const DISPLAY_MODES: [(&str, SplitViewDisplayMode); 4] = [
    ("Inline", SplitViewDisplayMode::Inline),
    ("CompactInline", SplitViewDisplayMode::CompactInline),
    ("Overlay", SplitViewDisplayMode::Overlay),
    ("CompactOverlay", SplitViewDisplayMode::CompactOverlay),
];

const BACKGROUNDS: [&str; 4] = ["SystemControlBackgroundChromeMediumLowBrush", "Red", "Blue", "Green"];

/// State the page's samples keep between frames.
pub(crate) struct State {
    open: bool,
    right: bool,
    display_mode: usize,
    background: usize,
    selected: Vec<usize>,
    content: SharedString,
    open_length: Entity<SliderState>,
    compact_length: Entity<SliderState>,
}

impl State {
    pub(crate) fn new(_window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let mut slider = |min: f32, max: f32, value: f32| {
            let state = cx.new(|_| SliderState::new().min(min).max(max).step(8.).default_value(value));
            cx.subscribe(&state, |_, _, _: &SliderEvent, cx| cx.notify()).detach();
            state
        };
        Self {
            open: true,
            right: false,
            // the ComboBox's SelectedIndex="0" sets Inline as the page loads
            display_mode: 0,
            background: 0,
            selected: Vec::new(),
            content: SharedString::default(),
            open_length: slider(128., 500., 256.),
            compact_length: slider(24., 128., 48.),
        }
    }
}

impl Gallery {
    pub(crate) fn split_view_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let state = &self.split_view;
        let (open, right, mode, background) = (state.open, state.right, state.display_mode, state.background);
        let open_length = state.open_length.read(cx).value().end();
        let compact_length = state.compact_length.read(cx).value().end();
        let t = cx.winui();
        let symbols = t.symbol_font();
        let pane_background = match background {
            1 => rgb(0xff0000).into(),
            2 => rgb(0x0000ff).into(),
            3 => rgb(0x008000).into(),
            _ => t.color(keys::SYSTEM_CONTROL_BACKGROUND_CHROME_MEDIUM_LOW_BRUSH),
        };

        // BaseTextBlockStyle
        let heading = |text: &'static str| div().text_size(px(14.)).line_height(px(19.)).font_weight(FontWeight::SEMIBOLD).child(text);
        // the left and right NavLinkItemTemplates
        let links = NAV_LINKS.map(|(label, glyph)| {
            let icon = div().w(px(20.)).flex_none().font_family(symbols.clone()).text_size(px(20.)).line_height(px(20.)).child(glyph);
            let text = div().line_height(px(19.)).whitespace_nowrap().child(label);
            let row = div().flex().items_center();
            if right {
                row.w_full().mr(px(2.)).child(text.flex_1().mr(px(24.))).child(icon)
            } else {
                row.ml(px(2.)).child(icon).child(text.ml(px(24.)))
            }
        });
        let list = ListView::new("NavLinksList")
            .items(links)
            .selected(state.selected.iter().copied())
            .on_selection_change({
                let this = this.clone();
                move |selected, _, cx| {
                    let selected = selected.to_vec();
                    this.update(cx, |g, cx| {
                        g.split_view.selected = selected;
                        cx.notify();
                    })
                    .ok();
                }
            })
            .on_item_click({
                let this = this.clone();
                move |index, _, cx| {
                    this.update(cx, |g, cx| {
                        g.split_view.content = format!("{} Page", NAV_LINKS[index].0).into();
                        cx.notify();
                    })
                    .ok();
                }
            })
            .mt(px(12.))
            .flex_1()
            .min_h_0();

        let set_open = |this: &gpui_kit::WeakEntity<Gallery>| {
            let this = this.clone();
            move |open: &bool, _: &mut Window, cx: &mut gpui_kit::App| {
                let open = *open;
                this.update(cx, |g, cx| {
                    g.split_view.open = open;
                    cx.notify();
                })
                .ok();
            }
        };
        let split_view = SplitView::new("splitView")
            .display_mode(DISPLAY_MODES[mode].1)
            .pane_placement(if right { SplitViewPanePlacement::Right } else { SplitViewPanePlacement::Left })
            .pane_open(open)
            .open_pane_length(open_length)
            .compact_pane_length(compact_length)
            .pane_background(pane_background)
            .on_pane_open_change(set_open(&this))
            .pane(div().flex_1().min_h_0().flex().flex_col().child(heading("PANE CONTENT").ml(px(60.)).mt(px(12.))).child(list))
            .child(heading("SPLITVIEW CONTENT").ml(px(12.)).mt(px(12.)))
            .child(div().ml(px(12.)).mt(px(12.)).text_size(px(14.)).line_height(px(19.)).child(state.content.clone()));

        let header_slider = |id: &'static str, header: &'static str, state: &Entity<SliderState>| Slider::new(id, state).header(header).w(px(196.));
        let options = div()
            .flex()
            .flex_col()
            .items_start()
            .child(ToggleButton::new("togglePaneButton").label("IsPaneOpen").checked(open).on_click(set_open(&this)))
            .child(
                div().mt(px(12.)).min_w(px(120.)).child(
                    ToggleSwitch::new("PanePlacement")
                        .header("Placement")
                        .off_content("Left")
                        .on_content("Right")
                        .checked(right)
                        .on_click({
                            let this = this.clone();
                            move |on, _, cx| {
                                let on = *on;
                                this.update(cx, |g, cx| {
                                    g.split_view.right = on;
                                    cx.notify();
                                })
                                .ok();
                            }
                        }),
                ),
            )
            .child(
                ComboBox::new("displayModeCombobox")
                    .header("DisplayMode")
                    .items(DISPLAY_MODES.map(|(name, _)| name.to_string()))
                    .selected_index(Some(mode))
                    .on_change({
                        let this = this.clone();
                        move |index: &usize, _, cx| {
                            let index = *index;
                            this.update(cx, |g, cx| {
                                g.split_view.display_mode = index;
                                cx.notify();
                            })
                            .ok();
                        }
                    })
                    .w(px(196.))
                    .mt(px(4.)),
            )
            .child(
                ComboBox::new("paneBackgroundCombobox")
                    .header("PaneBackground")
                    .items(BACKGROUNDS.map(String::from))
                    .selected_index(Some(background))
                    .on_change({
                        let this = this.clone();
                        move |index: &usize, _, cx| {
                            let index = *index;
                            this.update(cx, |g, cx| {
                                g.split_view.background = index;
                                cx.notify();
                            })
                            .ok();
                        }
                    })
                    .w(px(196.))
                    .mt(px(12.)),
            )
            .child(div().mt(px(12.)).child(header_slider("openPaneLengthSlider", "OpenPaneLength", &state.open_length)))
            .child(header_slider("compactPaneLengthSlider", "CompactPaneLength", &state.compact_length));

        let subs = [
            (
                "PaneBackground",
                match background {
                    0 => format!("{{ThemeResource {}}}", BACKGROUNDS[0]),
                    i => BACKGROUNDS[i].to_string(),
                },
            ),
            ("IsPaneOpen", if open { "True" } else { "False" }.to_string()),
            ("OpenPaneLength", open_length.to_string()),
            ("CompactPaneLength", compact_length.to_string()),
            ("DisplayMode", DISPLAY_MODES[mode].0.to_string()),
        ];
        vec![self.example(
            "split-view",
            sample(include_str!("../../samples/BasicSplitview.txt"), &subs),
            div().flex_1().child(div().w(px(400.)).max_w_full().h(px(300.)).child(split_view)),
            None,
            Some(options.into_any_element()),
            cx,
        )]
    }
}
