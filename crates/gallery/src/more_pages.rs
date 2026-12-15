//! NumberBox, ProgressRing, Flyout, MenuFlyout, Expander, ScrollViewer,
//! NavigationView and TitleBar pages, and the notes for pages gpui can't host.

use std::sync::{Arc, OnceLock};

use gpui_kit::base::input::{InputEvent, InputState};
use gpui_kit::{
    AnyElement, Context, Entity, FontWeight, Image, ImageFormat, IntoElement, ParentElement, SharedString, Styled, Window, div, img,
    prelude::*, px, rgb,
};
use gpui_kit_winui::{
    ActiveWinUiTheme as _, Button, ComboBox, Expander, Flyout, MenuFlyout, MenuFlyoutItem, NavItem, NavigationView, NumberBox,
    NumberBoxChanged, NumberBoxState, ProgressRing, RadioButton, ScrollBarVisibility, ScrollViewer, Slider, SliderState, TextBox, TitleBar,
    ToggleButton, ToggleSwitch, tokens::keys,
};

use super::{Gallery, body, sample};

pub struct State {
    nb_expr: Entity<NumberBoxState>,
    nb_spin: Entity<NumberBoxState>,
    nb_money: Entity<NumberBoxState>,
    nb_inline: bool,
    pr_active: bool,
    pr_background: [Option<usize>; 2],
    pr_value: Entity<NumberBoxState>,
    exp_up: bool,
    exp_expanded: bool,
    sv_zoom: Entity<SliderState>,
    sv_zoom_on: bool,
    /// ScrollMode (Disabled, Enabled, Auto), horizontal then vertical
    sv_mode: [usize; 2],
    /// ScrollBarVisibility (Disabled, Auto, Hidden, Visible), horizontal then vertical
    sv_vis: [usize; 2],
    nav_selected: [SharedString; 3],
    nav_open: [bool; 3],
    tb_title: Entity<InputState>,
    tb_subtitle: Entity<InputState>,
    tb_search: Entity<InputState>,
    tb_back: bool,
    tb_pane: bool,
}

impl State {
    pub fn new(window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let nb_expr = cx.new(|cx| {
            NumberBoxState::new(window, cx).accepts_expression(true).placeholder("1 + 2^2", window, cx).with_value(f64::NAN, window, cx)
        });
        let nb_spin = cx.new(|cx| NumberBoxState::new(window, cx).small_change(10.).large_change(100.).with_value(1., window, cx));
        let nb_money = cx.new(|cx| {
            NumberBoxState::new(window, cx).rounding(0.25, 2).placeholder("0.00", window, cx).with_value(f64::NAN, window, cx)
        });
        let pr_value = cx.new(|cx| NumberBoxState::new(window, cx).range(0., 100.).with_value(0., window, cx));
        cx.subscribe(&pr_value, |_, _, _: &NumberBoxChanged, cx| cx.notify()).detach();
        let tb_title = cx.new(|cx| InputState::new(window, cx).default_value("WinUI Gallery"));
        let tb_subtitle = cx.new(|cx| InputState::new(window, cx).default_value("Preview"));
        let tb_search = cx.new(|cx| InputState::new(window, cx).placeholder("Search..."));
        for input in [&tb_title, &tb_subtitle] {
            cx.subscribe(input, |_, _, e: &InputEvent, cx| {
                if matches!(e, InputEvent::Change) {
                    cx.notify();
                }
            })
            .detach();
        }
        Self {
            nb_expr,
            nb_spin,
            nb_money,
            nb_inline: true,
            pr_active: true,
            pr_background: [None, None],
            pr_value,
            exp_up: false,
            exp_expanded: false,
            sv_zoom: cx.new(|_| SliderState::new().min(0.1).max(10.).step(0.1).default_value(4.)),
            sv_zoom_on: true,
            sv_mode: [1, 1],
            sv_vis: [1, 1],
            nav_selected: ["SamplePage1".into(), "SamplePage1".into(), "SamplePage1".into()],
            nav_open: [true; 3],
            tb_title,
            tb_subtitle,
            tb_search,
            tb_back: false,
            tb_pane: false,
        }
    }
}

fn cliff() -> Arc<Image> {
    static IMAGE: OnceLock<Arc<Image>> = OnceLock::new();
    IMAGE.get_or_init(|| Arc::new(Image::from_bytes(ImageFormat::Jpeg, include_bytes!("../assets/cliff.jpg").to_vec()))).clone()
}

fn update(this: &gpui_kit::WeakEntity<Gallery>, cx: &mut gpui_kit::App, f: impl FnOnce(&mut State)) {
    this.update(cx, |g, cx| {
        f(&mut g.more);
        cx.notify();
    })
    .ok();
}

/// Pages for WinUI features gpui has no counterpart for: what to use instead.
pub fn unsupported(id: &str) -> Option<&'static str> {
    Some(match id {
        "WebView2" => {
            "Not implemented: gpui has no web engine. Host WebView2 through the wry crate in a child window, or open the page in the browser with cx.open_url."
        }
        "MapControl" => "Not implemented: gpui has no map control. Draw map tiles from a tile server with img(), or host a web map in WebView2 (wry).",
        "InkCanvas" => {
            "Not implemented: gpui reports mouse and touchpad input but not pen pressure or tilt, and has no InkToolbar. Simple strokes can be drawn with PathBuilder and paint_path."
        }
        "CaptureElementPreview" => "Not implemented: gpui has no camera capture. Read frames with a capture crate (nokhwa, Media Foundation) and paint them with img().",
        "MediaPlayerElement" => "Not implemented: gpui has no media playback. Decode with a media crate (ffmpeg, GStreamer) and paint frames with img().",
        "AnimatedVisualPlayer" | "AnimatedIcon" => "Not implemented: gpui has no Lottie renderer. The controls here animate their glyphs by hand.",
        "Sound" => "Not implemented: gpui has no audio. Play sounds with an audio crate such as rodio.",
        "XamlCompInterop" | "Composition" | "ConnectedAnimation" | "ImplicitTransition" | "PageTransition" | "ThemeTransition"
        | "ParallaxView" | "ThemeShadow" => {
            "Not implemented: gpui has no composition layer. Animate in render with window.request_animation_frame, as the controls in this gallery do."
        }
        "AppNotification" | "BadgeNotificationManager" | "JumpList" => {
            "Shell APIs, not UI: call them through the windows crate (Windows.UI.Notifications, Windows.UI.StartScreen)."
        }
        "Clipboard" => "gpui alternative: cx.write_to_clipboard and cx.read_from_clipboard.",
        "StoragePickers" => "gpui alternative: cx.prompt_for_paths and cx.prompt_for_new_path open the system file dialogs.",
        "ContentIsland" => "Not applicable: content islands host XAML content in other UI frameworks.",
        "SystemBackdrops" | "SystemBackdropElement" => {
            "gpui alternative: WindowBackgroundAppearance gives the window Mica or blur, as this gallery's window uses."
        }
        "Acrylic" | "RadialGradientBrush" => "Not implemented: gpui has no in-window backdrop blur or radial gradients.",
        _ => return None,
    })
}

impl Gallery {
    pub(super) fn unsupported_note(&mut self, note: &'static str, cx: &mut Context<Self>) -> AnyElement {
        body(note).mt(px(12.)).text_color(cx.winui().color(keys::TEXT_FILL_COLOR_SECONDARY)).into_any_element()
    }

    pub(super) fn number_box_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let m = &self.more;
        let expr = self.example(
            "number-expr",
            sample(include_str!("../samples/NumberboxEvaluatesExpressions.txt"), &[]),
            NumberBox::new("number-expr", &m.nb_expr).header("Enter an expression:").hide_spin_buttons(),
            None,
            None,
            cx,
        );
        let inline = m.nb_inline;
        let spin = NumberBox::new("NumberBoxSpinButtonPlacementExample", &m.nb_spin).header("Enter an integer:");
        let options = div().flex().flex_col().gap(px(8.)).child(body("SpinButton placement")).children(
            ["Inline", "Compact"].into_iter().enumerate().map(|(i, label)| {
                let this = this.clone();
                RadioButton::new(SharedString::from(format!("spin-placement-{i}")))
                    .label(label)
                    .checked(inline == (i == 0))
                    .on_click(move |_, cx| update(&this, cx, |s| s.nb_inline = i == 0))
            }),
        );
        let spin = self.example(
            "number-spin",
            sample(
                include_str!("../samples/NumberboxSpinButton.txt"),
                &[("SpinButtonPlacementMode", if inline { "Inline" } else { "Compact" }.into())],
            ),
            div().child(if inline { spin.inline_spin_buttons() } else { spin }),
            None,
            Some(options.into_any_element()),
            cx,
        );
        let money = self.example(
            "number-money",
            sample(include_str!("../samples/FormattedNumberboxRoundsNearest.txt"), &[]),
            NumberBox::new("FormattedNumberBox", &self.more.nb_money).header("Enter a dollar amount:").hide_spin_buttons(),
            None,
            None,
            cx,
        );
        vec![expr, spin, money]
    }

    pub(super) fn progress_ring_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let light_gray = rgb(0xd3d3d3);
        let background = |i: usize, g: &Gallery| g.more.pr_background[i].filter(|b| *b == 1).map(|_| light_gray);
        let combo = |i: usize, g: &Gallery| {
            let this = this.clone();
            ComboBox::new(SharedString::from(format!("BackgroundComboBox{}", i + 1)))
                .header("Background color")
                .placeholder("Pick a color")
                .items(["Transparent", "LightGray"].map(String::from))
                .selected_index(g.more.pr_background[i])
                .on_change(move |sel: &usize, _, cx| {
                    let sel = *sel;
                    update(&this, cx, |s| s.pr_background[i] = Some(sel))
                })
                .w(px(200.))
        };
        let bg_sub = |i: usize, g: &Gallery| match g.more.pr_background[i] {
            Some(1) => "Background=\"LightGray\"".to_string(),
            _ => String::new(),
        };
        let active = self.more.pr_active;
        let indeterminate = self.example(
            "progress-ring-indeterminate",
            sample(
                include_str!("../samples/IndeterminateProgressRing.txt"),
                &[("IsActive", if active { "True" } else { "False" }.into()), ("Background", bg_sub(0, self))],
            ),
            div().flex_1().child(
                ProgressRing::new()
                    .active(active)
                    .when_some(background(0, self), |r, c| r.background(c))
                    .size(px(60.))
                    .ml(px(10.))
                    .mt(px(10.)),
            ),
            None,
            Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        ToggleSwitch::new("ProgressToggle")
                            .header("Progress Options")
                            .on_content("Working")
                            .off_content("Do work")
                            .checked(active)
                            .on_click({
                                let this = this.clone();
                                move |on, _, cx| {
                                    let on = *on;
                                    update(&this, cx, |s| s.pr_active = on)
                                }
                            }),
                    )
                    .child(combo(0, self))
                    .into_any_element(),
            ),
            cx,
        );
        let value = self.more.pr_value.read(cx).value();
        let determinate = self.example(
            "progress-ring-determinate",
            sample(
                include_str!("../samples/DeterminateProgressRing.txt"),
                &[("DeterminateProgressValue", value.to_string()), ("Background", bg_sub(1, self))],
            ),
            div()
                .flex()
                .items_center()
                .child(
                    ProgressRing::new().value(value).when_some(background(1, self), |r, c| r.background(c)).size(px(60.)).mr(px(60.)),
                )
                .child(NumberBox::new("ProgressValue", &self.more.pr_value).header("Progress").inline_spin_buttons().min_w(px(120.))),
            None,
            Some(combo(1, self).into_any_element()),
            cx,
        );
        vec![indeterminate, determinate]
    }

    pub(super) fn flyout_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let cart = self.example(
            "flyout-button",
            sample(include_str!("../samples/ButtonFlyout.txt"), &[]),
            Button::new("Control1").label("Empty cart").flyout(Flyout::new(|handle, _, _| {
                div()
                    .flex()
                    .flex_col()
                    .child(body("All items will be removed. Do you want to continue?").font_weight(FontWeight::SEMIBOLD).mb(px(12.)))
                    .child(div().flex().child(Button::new("DeleteConfirmation").label("Yes, empty my cart").on_click(move |_, _, cx| handle.hide(cx))))
            })),
            None,
            None,
            cx,
        );
        vec![cart]
    }

    pub(super) fn menu_flyout_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let icons = self.example(
            "menu-flyout-icons",
            sample(include_str!("../samples/MenuflyoutIcons.txt"), &[]),
            Button::new("menu-flyout-edit").label("Edit Options").flyout(
                MenuFlyout::new()
                    .items([("Share", "\u{e72d}"), ("Copy", "\u{e8c8}"), ("Delete", "\u{e74d}")].map(|(t, g)| MenuFlyoutItem::new(t).icon(g)))
                    .separator()
                    .items(["Rename", "Select"].map(MenuFlyoutItem::new)),
            ),
            None,
            None,
            cx,
        );
        let note = self.unsupported_note(
            "Not ported yet: cascading MenuFlyoutSubItem, ToggleMenuFlyoutItem, RadioMenuFlyoutItem, keyboard accelerator text and AppBarButton.",
            cx,
        );
        vec![icons, note]
    }

    pub(super) fn expander_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let (up, expanded) = (self.more.exp_up, self.more.exp_expanded);
        let text = self.example(
            "expander-text",
            sample(
                include_str!("../samples/ExpanderTextHeaderContent.txt"),
                &[
                    ("IsExpanded", if expanded { "True" } else { "False" }.into()),
                    ("ExpandDirection", if up { "Up" } else { "Down" }.into()),
                    ("VerticalAlignment", "Top".into()),
                ],
            ),
            div().flex_1().child(
                Expander::new(SharedString::from(if up { "Expander1-up" } else { "Expander1" }))
                    .expand_up(up)
                    .default_expanded(expanded)
                    .header(body("This text is in the header"))
                    .on_toggle({
                        let this = this.clone();
                        move |on, _, cx| {
                            let on = *on;
                            update(&this, cx, |s| s.exp_expanded = on)
                        }
                    })
                    .child(body("This is in the content")),
            ),
            None,
            Some(
                ComboBox::new("ExpandDirectionComboBox")
                    .header("ExpandDirection")
                    .items(["Down", "Up"].map(String::from))
                    .selected_index(Some(up as usize))
                    .on_change(move |i: &usize, _, cx| {
                        let i = *i;
                        update(&this, cx, |s| s.exp_up = i == 1)
                    })
                    .into_any_element(),
            ),
            cx,
        );
        let align = self.example(
            "expander-align",
            sample(include_str!("../samples/ModifyingExpandersContentAlignment.txt"), &[]),
            div().w(px(500.)).child(
                Expander::new("expander-align")
                    .content_padding(px(0.))
                    .header(div().flex().justify_center().child(ToggleButton::new("expander-align-toggle").label("This ToggleButton is centered")))
                    .child(div().m(px(4.)).child(Button::new("expander-align-button").label("This Button is left aligned"))),
            ),
            None,
            None,
            cx,
        );
        vec![text, align]
    }

    pub(super) fn scroll_viewer_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let zoom = self.more.sv_zoom.read(cx).value().end();
        let (zoom_on, mode, vis) = (self.more.sv_zoom_on, self.more.sv_mode, self.more.sv_vis);
        const MODES: [&str; 3] = ["Disabled", "Enabled", "Auto"];
        const VISIBILITY: [&str; 4] = ["Disabled", "Auto", "Hidden", "Visible"];
        let visibility = |i: usize| match i {
            0 => ScrollBarVisibility::Disabled,
            2 => ScrollBarVisibility::Hidden,
            3 => ScrollBarVisibility::Visible,
            _ => ScrollBarVisibility::Auto,
        };
        let combo = |id: &'static str, items: &[&str], selected: usize, set: fn(&mut State, usize)| {
            let this = this.clone();
            ComboBox::new(id)
                .items(items.iter().map(|s| s.to_string()))
                .selected_index(Some(selected))
                .on_change(move |i: &usize, _, cx| {
                    let i = *i;
                    update(&this, cx, |s| set(s, i))
                })
                .w_full()
        };
        let row = |label: &'static str, combo: ComboBox| {
            div()
                .flex()
                .items_center()
                .child(div().w(px(80.)).mr(px(10.)).child(body(label)))
                .child(div().flex_1().min_w_0().child(combo))
        };
        let heading = |text: &'static str| div().flex().justify_center().child(body(text));
        let content = self.example(
            "scroll-viewer-content",
            sample(
                include_str!("../samples/ContentInsideScrollviewer.txt"),
                &[
                    ("ZoomMode", if zoom_on { "Enabled" } else { "Disabled" }.into()),
                    ("HorizontalScrollMode", MODES[mode[0]].into()),
                    ("HorizontalScrollBarVisibility", VISIBILITY[vis[0]].into()),
                    ("VerticalScrollMode", MODES[mode[1]].into()),
                    ("VerticalScrollBarVisibility", VISIBILITY[vis[1]].into()),
                ],
            ),
            ScrollViewer::new("ScrollViewerControl")
                .horizontal(mode[0] != 0)
                .vertical(mode[1] != 0)
                .horizontal_bar(visibility(vis[0]))
                .vertical_bar(visibility(vis[1]))
                .w(px(400.))
                .h(px(266.))
                .child(img(cliff()).flex_none().w(px(400. * zoom)).h(px(266. * zoom))),
            None,
            Some(
                div()
                    .min_w(px(200.))
                    .flex()
                    .flex_col()
                    .child(row("ZoomMode", combo("zoomCombo", &["Disabled", "Enabled"], zoom_on as usize, |s, i| s.sv_zoom_on = i == 1)))
                    .child(div().mt(px(10.)).child(body("Zoom")))
                    .child(Slider::new("ZoomSlider", &self.more.sv_zoom).disabled(!zoom_on).w_full().mt(px(4.)))
                    .child(heading("ScrollMode").my(px(12.)))
                    .child(row("Horizontal", combo("hsmCombo", &MODES, mode[0], |s, i| s.sv_mode[0] = i)))
                    .child(row("Vertical", combo("vsmCombo", &MODES, mode[1], |s, i| s.sv_mode[1] = i)).mt(px(8.)))
                    .child(heading("ScrollbarVisibility").mt(px(20.)).mb(px(12.)))
                    .child(row("Horizontal", combo("hsbvCombo", &VISIBILITY, vis[0], |s, i| s.sv_vis[0] = i)))
                    .child(row("Vertical", combo("vsbvCombo", &VISIBILITY, vis[1], |s, i| s.sv_vis[1] = i)).mt(px(8.)))
                    .child(
                        body("Not ported: ctrl+wheel and pinch zoom; ZoomMode only turns the slider off.")
                            .mt(px(12.))
                            .text_color(cx.winui().color(keys::TEXT_FILL_COLOR_SECONDARY)),
                    )
                    .into_any_element(),
            ),
            cx,
        );
        vec![content]
    }

    pub(super) fn navigation_view_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let nav = |i: usize, id: &'static str, menu: Vec<NavItem>, footer: Vec<NavItem>, g: &Gallery| {
            let (this, pane_this) = (this.clone(), this.clone());
            let selected = g.more.nav_selected[i].clone();
            NavigationView::new(id)
                .pane_toggle(true)
                .pane_open(g.more.nav_open[i])
                .on_pane_change(move |open, _, cx| {
                    let open = *open;
                    update(&pane_this, cx, |s| s.nav_open[i] = open)
                })
                .menu_items(menu)
                .footer_items(footer)
                .selected(Some(selected.clone()))
                .on_select(move |tag, _, cx| {
                    let tag = tag.clone();
                    update(&this, cx, |s| s.nav_selected[i] = tag)
                })
                .child(div().p(px(24.)).child(body(selected)))
        };
        let item = |tag: &'static str, label: &'static str, glyph: &'static str| NavItem::item(tag, label).icon(glyph);
        let default = self.example(
            "nav-default",
            sample(include_str!("../samples/NavigationviewDefaultPanedisplaymode.txt"), &[]),
            div().w_full().h(px(400.)).child(nav(
                0,
                "nvSample",
                vec![
                    item("SamplePage1", "Menu Item1", "\u{e768}"),
                    item("SamplePage2", "Menu Item2", "\u{e74e}"),
                    item("SamplePage3", "Menu Item3", "\u{e72c}"),
                    item("SamplePage4", "Menu Item4", "\u{e896}"),
                ],
                vec![NavItem::item("Settings", "Settings").icon("\u{e713}")],
                self,
            )),
            None,
            None,
            cx,
        );
        let footer = self.example(
            "nav-footer",
            sample(include_str!("../samples/NavigationviewFooterMenuItems.txt"), &[("PaneDisplay", "Auto".into())]),
            div().w_full().h(px(400.)).child(nav(
                1,
                "nvSample9",
                vec![
                    item("SamplePage1", "Browse", "\u{e8f1}"),
                    item("SamplePage2", "Track an Order", "\u{e707}"),
                    item("SamplePage3", "Order History", "\u{e8ec}"),
                ],
                vec![
                    item("SamplePage4", "Account", "\u{e77b}"),
                    item("SamplePage5", "Your Cart", "\u{e719}"),
                    item("SamplePage6", "Help", "\u{e897}"),
                ],
                self,
            )),
            None,
            None,
            cx,
        );
        let hierarchy = self.example(
            "nav-hierarchy",
            sample(include_str!("../samples/HierarchicalNavigationview.txt"), &[("PaneDisplay", "Auto".into())]),
            div().w_full().h(px(460.)).child(nav(
                2,
                "nvSample8",
                vec![
                    item("SamplePage1", "Home", "\u{e80f}"),
                    item("SamplePage2", "Account", "\u{e77b}")
                        .children([item("SamplePage3", "Mail", "\u{e715}"), item("SamplePage4", "Calendar", "\u{e787}")]),
                    item("DocumentOptions", "Document options", "\u{e7c3}")
                        .children([item("SamplePage5", "Create new", "\u{e8f4}"), item("SamplePage6", "Upload file", "\u{e8da}")]),
                ],
                vec![NavItem::item("Settings", "Settings").icon("\u{e713}")],
                self,
            )),
            None,
            None,
            cx,
        );
        vec![default, footer, hierarchy]
    }

    pub(super) fn title_bar_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let t = cx.winui();
        let (card, stroke, radius) = (
            t.color(keys::CARD_BACKGROUND_FILL_COLOR_DEFAULT_BRUSH),
            t.color(keys::SURFACE_STROKE_COLOR_DEFAULT_BRUSH),
            t.radius(keys::OVERLAY_CORNER_RADIUS),
        );
        let accent = t.color(keys::ACCENT_FILL_COLOR_DEFAULT_BRUSH);
        let on_accent = t.color(keys::TEXT_ON_ACCENT_FILL_COLOR_PRIMARY_BRUSH);
        let m = &self.more;
        let (title, subtitle) = (m.tb_title.read(cx).value(), m.tb_subtitle.read(cx).value());
        let (back, pane) = (m.tb_back, m.tb_pane);
        let bar = TitleBar::new(title.clone())
            .embedded(true)
            .subtitle(subtitle.clone())
            .icon(div().size(px(16.)).rounded(px(3.)).bg(accent))
            .content(div().w_full().max_w(px(580.)).child(TextBox::new(&m.tb_search).w_full()))
            .right_header(
                div()
                    .size(px(30.))
                    .rounded_full()
                    .bg(accent)
                    .text_color(on_accent)
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.))
                    .child("JD"),
            )
            .when(back, |b| b.on_back(|_, _| {}))
            .when(pane, |b| b.on_pane_toggle(|_, _| {}));
        let toggle = |id: &'static str, header: &'static str, on: bool, f: fn(&mut State, bool)| {
            let this = this.clone();
            ToggleSwitch::new(id).header(header).checked(on).on_click(move |on, _, cx| {
                let on = *on;
                update(&this, cx, |s| f(s, on))
            })
        };
        let config = self.example(
            "title-bar-config",
            sample(
                include_str!("../samples/TitlebarConfiguration.txt"),
                &[
                    ("Title", title.to_string()),
                    ("Subtitle", subtitle.to_string()),
                    ("BackButtonVisibility", if back { "True" } else { "False" }.into()),
                    ("PaneToggleVisibility", if pane { "True" } else { "False" }.into()),
                ],
            ),
            div()
                .flex_1()
                .w_full()
                .flex()
                .flex_col()
                .justify_center()
                .child(div().w_full().bg(card).border_1().border_color(stroke).rounded(radius).overflow_hidden().child(bar)),
            None,
            Some(
                div()
                    .w(px(240.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(TextBox::new(&self.more.tb_title).header("Title"))
                    .child(TextBox::new(&self.more.tb_subtitle).header("Subtitle"))
                    .child(toggle("BackButtonToggle", "IsBackButtonVisible", back, |s, on| s.tb_back = on))
                    .child(toggle("PaneToggle", "IsPaneToggleButtonVisible", pane, |s, on| s.tb_pane = on))
                    .into_any_element(),
            ),
            cx,
        );
        vec![config]
    }
}
