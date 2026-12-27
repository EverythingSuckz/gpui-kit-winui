//! WinUI Gallery's AppWindowTitleBar page.
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AnyWindowHandle, App, AppContext as _, Context, Entity, IntoElement as _,
    ParentElement as _, Pixels, Rgba, SharedString, Size, Styled as _, WeakEntity, Window, px, rgb, size,
};
use gpui_kit_winui::templates::{CONTROL, Override};
use gpui_kit_winui::{
    AppBarSeparator, AppWindowTitleBar, AppWindowTitleBarColors, Button,
    Checkbox, ColorChanged, ColorPicker, ColorPickerState, ColorSpectrumShape, ComboBox, Flyout, FlyoutPlacement, Hyperlink, OverlappedPresenter,
    SplitButton, TextBlock, TextWrapping, TitleBarHeightOption, TitleBarTheme, titlebar_options,
};

use crate::pages::windowing::{Opening, WEB_NOTE, centred, sample_window};
use crate::{Gallery, body, sample};
use gpui_kit_winui::zoom::div;

// the two columns of the sample's options, with their starting colours
const COLORS: [(&str, u32); 12] = [
    ("BackgroundColor", 0xf2f6fa),
    ("ForegroundColor", 0x1e2933),
    ("ButtonBackgroundColor", 0x3b82f6),
    ("ButtonForegroundColor", 0xffffff),
    ("ButtonHoverBackgroundColor", 0x2563eb),
    ("ButtonHoverForegroundColor", 0xffffff),
    ("InactiveBackgroundColor", 0xe5eaf0),
    ("InactiveForegroundColor", 0x6b7280),
    ("ButtonInactiveBackgroundColor", 0xcbd5e1),
    ("ButtonInactiveForegroundColor", 0x475569),
    ("ButtonPressedBackgroundColor", 0x1d4ed8),
    ("ButtonPressedForegroundColor", 0xffffff),
];
const HEIGHTS: [(&str, TitleBarHeightOption); 3] =
    [("Standard", TitleBarHeightOption::Standard), ("Tall", TitleBarHeightOption::Tall), ("Collapsed", TitleBarHeightOption::Collapsed)];
const THEMES: [(&str, TitleBarTheme); 4] = [
    ("Legacy", TitleBarTheme::Legacy),
    ("UseDefaultAppMode", TitleBarTheme::UseDefaultAppMode),
    ("Light", TitleBarTheme::Light),
    ("Dark", TitleBarTheme::Dark),
];

/// State the page's samples keep between frames.
pub(crate) struct State {
    colors: Vec<Entity<ColorPickerState>>,
    extends: bool,
    height: usize,
    theme: usize,
    /// Each sample's window, once opened.
    windows: [Option<AnyWindowHandle>; 3],
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let colors = COLORS
            .iter()
            .map(|&(_, value)| {
                let state = cx.new(|cx| ColorPickerState::new(window, cx));
                state.update(cx, |s, cx| s.set_color(rgb(value), window, cx));
                // an open sample window follows the gallery
                cx.subscribe(&state, |_, _, _: &ColorChanged, cx| cx.notify()).detach();
                state
            })
            .collect();
        Self {
            colors,
            extends: true,
            height: 0,
            theme: 1,
            windows: [None; 3],
        }
    }
}

fn title_bar_colors(c: [Rgba; 12]) -> AppWindowTitleBarColors {
    let [
        background,
        foreground,
        button_background,
        button_foreground,
        button_hover_background,
        button_hover_foreground,
        inactive_background,
        inactive_foreground,
        button_inactive_background,
        button_inactive_foreground,
        button_pressed_background,
        button_pressed_foreground,
    ] = c.map(|c| Some(c.into()));
    AppWindowTitleBarColors {
        background,
        foreground,
        inactive_background,
        inactive_foreground,
        button_background,
        button_foreground,
        button_hover_background,
        button_hover_foreground,
        button_pressed_background,
        button_pressed_foreground,
        button_inactive_background,
        button_inactive_foreground,
    }
}

fn message(text: &'static str) -> gpui_kit_winui::zoom::Div {
    centred().child(div().m(px(20.)).text_size(px(16.)).line_height(px(21.)).text_center().child(text))
}

/// A window whose title bar is ours to draw, `bar` reading the page's options.
fn title_bar_window(
    from: &Window,
    title: &'static str,
    text: &'static str,
    bar: impl Fn(&State, &App) -> (AppWindowTitleBar, bool) + 'static,
    gallery: WeakEntity<Gallery>,
    cx: &App,
) -> Opening {
    let client: Size<Pixels> = size(px(600.), px(400.)).map(|d| d / from.scale_factor());
    let content = move |_: &mut Window, cx: &mut App| {
        let Some(gallery) = gallery.upgrade() else { return div().into_any_element() };
        let (bar, extends) = bar(&gallery.read(cx).app_window_title_bar, cx);
        if extends {
            div()
                .size_full()
                .child(message(text))
                .child(div().absolute().top_0().left_0().right_0().child(bar))
                .into_any_element()
        } else {
            div().size_full().flex().flex_col().child(bar).child(div().flex_1().min_h_0().child(message(text))).into_any_element()
        }
    };
    let mut sample = sample_window(from, title, client, content, cx);
    sample.options.titlebar = Some(titlebar_options(title));
    sample.setup(|window, cx| {
        let mut presenter = OverlappedPresenter::default();
        presenter.is_always_on_top = true;
        presenter.is_resizable = false;
        presenter.apply(window, cx);
    })
}

impl Gallery {
    fn open_title_bar_window(&mut self, which: usize, window: &mut Window, cx: &mut Context<Self>) {
        let gallery = cx.entity().downgrade();
        let sample = match which {
            0 => title_bar_window(
                window,
                "AppWindowTitleBarWindow",
                "This is a sample window to demonstrate AppWindowTitleBar color customization.",
                |state, cx| {
                    let colors = std::array::from_fn(|i| state.colors[i].read(cx).color());
                    (AppWindowTitleBar::new("AppWindowTitleBarWindow").colors(title_bar_colors(colors)), false)
                },
                gallery,
                cx,
            ),
            1 => title_bar_window(
                window,
                "AppWindowTitleBarExtendWindow",
                "This is a sample window to demonstrate content extending into the title bar area and title bar height options.",
                |state, _| {
                    let bar = AppWindowTitleBar::new("AppWindowTitleBarExtendWindow")
                        .extends_content(state.extends)
                        .height_option(HEIGHTS[state.height].1);
                    (bar, state.extends)
                },
                gallery,
                cx,
            ),
            _ => {
                // the theme is fixed when the window opens, as in the sample
                let theme = THEMES[self.app_window_title_bar.theme].1;
                title_bar_window(
                    window,
                    "AppWindowTitleBarThemeHeightWindow",
                    "This is a sample window to demonstrate AppWindowTitleBar theme customization.",
                    move |_, _| (AppWindowTitleBar::new("AppWindowTitleBarThemeHeightWindow").preferred_theme(theme), false),
                    gallery,
                    cx,
                )
            }
        };
        sample.open(cx, move |g, handle, view, cx| {
            g.app_window_title_bar.windows[which] = Some(handle);
            cx.observe_release(&view, |_, _, cx| cx.notify()).detach();
            cx.notify();
        });
    }

    fn title_bar_launch(&self, which: usize, id: &'static str, cx: &mut Context<Self>) -> AnyElement {
        let web = cfg!(target_family = "wasm");
        let open = self.app_window_title_bar.windows[which].is_some_and(|w| cx.windows().contains(&w));
        let this = cx.entity().downgrade();
        let button = Button::new(id).label("Show window").disabled(web || open).on_click(move |_, window, cx| {
            this.update(cx, |g, cx| g.open_title_bar_window(which, window, cx)).ok();
        });
        let mut content = div().flex().flex_col().items_start().gap(px(12.)).child(button);
        if web {
            content = content.child(body(WEB_NOTE));
        }
        content.into_any_element()
    }

    /// ColorSelector: a swatch opening a ring colour picker.
    fn color_selector(&self, index: usize, cx: &App) -> AnyElement {
        let (name, _) = COLORS[index];
        let state = self.app_window_title_bar.colors[index].clone();
        let swatch = div().w(px(64.)).h(px(32.)).rounded_l(px(4.)).bg(state.read(cx).color());
        let picker = Flyout::new(move |_, _, _| {
            ColorPicker::new(("title-bar-picker", index), &state)
                .spectrum_shape(ColorSpectrumShape::Ring)
                .more_button(false)
                .color_slider(true)
                .channel_text_input(false)
                .hex_input(false)
                .alpha(false)
                .alpha_slider(false)
                .alpha_text_input(false)
        })
        .placement(FlyoutPlacement::Bottom);
        let button = SplitButton::new(name)
            .accessibility_label(name)
            .override_part(None, CONTROL, "Padding", Override::Number(0.))
            .child(swatch)
            .flyout(picker);
        div().flex().flex_col().items_start().gap(px(8.)).child(body(name)).child(div().mt(px(2.)).mb(px(9.)).child(button)).into_any_element()
    }

    fn color_options(&self, cx: &App) -> AnyElement {
        let column = |from: usize| div().flex().flex_col().gap(px(8.)).children((from..from + 6).map(|i| self.color_selector(i, cx)));
        div()
            .flex()
            .gap(px(16.))
            // both columns don't fit on a phone
            .when(self.phone, |d| d.flex_col().gap(px(8.)))
            .child(column(0))
            .when(!self.phone, |d| d.child(AppBarSeparator::new().h_auto().self_stretch()))
            .child(column(6))
            .into_any_element()
    }

    pub(crate) fn app_window_title_bar_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let link = this.clone();
        let intro = TextBlock::new("For the default title bar and basic scenarios, use the ")
            .text_wrapping(TextWrapping::Wrap)
            .child(Hyperlink::new("TitleBar").on_click(move |_, cx| {
                link.update(cx, |g, cx| g.navigate("TitleBar".into(), cx)).ok();
            }))
            .child(" control.")
            .mt(px(8.))
            .into_any_element();

        let show = self.title_bar_launch(0, "title-bar-colors", cx);
        let options = self.color_options(cx);
        let code = sample(include_str!("../../samples/AppWindowTitleBarColors.txt"), &[]).wide_options();
        let colors = self.example("app-window-title-bar-colors", code, show, None, Some(options), cx);

        let set = this.clone();
        let extend = Checkbox::new("title-bar-extends")
            .label("Extend content into title bar")
            .checked(self.app_window_title_bar.extends)
            .on_click(move |on, _, cx| {
                let on = *on;
                set.update(cx, |g, cx| {
                    g.app_window_title_bar.extends = on;
                    cx.notify();
                })
                .ok();
            });
        let set = this.clone();
        let height = combo("title-bar-height", "TitleBarHeightOption", HEIGHTS.map(|h| h.0), self.app_window_title_bar.height, set, |g, i| {
            g.app_window_title_bar.height = i
        });
        let options = div().flex().flex_col().gap(px(20.)).child(extend).child(height);
        let show = self.title_bar_launch(1, "title-bar-extend", cx);
        let code = sample(include_str!("../../samples/AppWindowTitleBarExtend.txt"), &[]);
        let extended = self.example("app-window-title-bar-extend", code, show, None, Some(options.into_any_element()), cx);

        let options = combo("title-bar-theme", "TitleBarTheme", THEMES.map(|t| t.0), self.app_window_title_bar.theme, this, |g, i| {
            g.app_window_title_bar.theme = i
        });
        let show = self.title_bar_launch(2, "title-bar-theme-show", cx);
        let code = sample(include_str!("../../samples/AppWindowTitleBarTheme.txt"), &[]);
        let themed = self.example("app-window-title-bar-theme", code, show, None, Some(options), cx);

        vec![intro, colors, extended, themed]
    }
}

fn combo<const N: usize>(
    id: &'static str,
    header: impl Into<SharedString>,
    items: [&'static str; N],
    selected: usize,
    gallery: WeakEntity<Gallery>,
    set: fn(&mut Gallery, usize),
) -> AnyElement {
    ComboBox::new(id)
        .header(header)
        .items(items)
        .selected_index(Some(selected))
        .w(px(200.))
        .on_change(move |i, _, cx| {
            let i = *i;
            gallery
                .update(cx, |g, cx| {
                    set(g, i);
                    cx.notify();
                })
                .ok();
        })
        .into_any_element()
}
