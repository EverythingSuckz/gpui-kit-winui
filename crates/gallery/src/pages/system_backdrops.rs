//! WinUI Gallery's System Backdrops page.
use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::{
    AnyElement, App, Context, FontWeight, IntoElement as _, ParentElement as _, SharedString, Styled as _, Window, img, px, size,
};
use gpui_kit_winui::tokens::ThemeVariant;
use gpui_kit_winui::{AppWindowTitleBar, ComboBox, RichTextBlock, Run, SystemBackdrop, titlebar_options};

use crate::pages::windowing::{launch, sample_window};
use crate::{Gallery, logo, sample};
use gpui_kit_winui::zoom::div;

const TYPES: &str = "A window can use one of the following system backdrops:
1. *Mica:* An opaque material that samples the desktop wallpaper once to tint the window background. Best for main app windows.
2. *Mica Alt:* A variant of Mica with stronger tinting. Recommended for apps with a tabbed title bar.
3. *Desktop Acrylic (Base):* A semi-transparent material that shows a blurred view of the content behind the window.
4. *Desktop Acrylic (Thin):* A lighter variant of Desktop Acrylic with more transparency.

*Mica vs. Acrylic:* Mica is opaque and renders the desktop wallpaper within the window background. Desktop Acrylic is semi-transparent and \
reveals a blurred view of what is behind the window in real-time. Mica is more performant because it captures the wallpaper only once, while \
Acrylic updates continuously.

In this library they are the values of one enum, *SystemBackdrop*, which you apply to a window. They all require Windows 11 version 22H2 or later.";

const MICA: &str = "There are 2 kinds of Mica:
1. *Base:* The default, lighter appearance.
2. *Alt:* A darker appearance with stronger tinting of the desktop wallpaper.

Windows draws the material itself, so MicaController's tint, luminosity and fallback colors can't be changed here.";

const ACRYLIC: &str = "There are 2 kinds of Desktop Acrylic:
1. *Base:* The default, darker appearance with less transparency.
2. *Thin:* A lighter appearance with more transparency.

Note: DesktopAcrylicBackdrop is a third look, between the two. Windows itself only has Thin: SystemBackdrop::fill gives the tint that turns \
it into the others, and the root of the window draws it over the blur.";

const ALL: &[(&str, SystemBackdrop)] = &[
    ("Mica", SystemBackdrop::Mica),
    ("MicaAlt", SystemBackdrop::MicaAlt),
    ("Acrylic", SystemBackdrop::DesktopAcrylic),
    ("None", SystemBackdrop::None),
];
const MICAS: &[(&str, SystemBackdrop)] =
    &[("Mica", SystemBackdrop::Mica), ("MicaAlt", SystemBackdrop::MicaAlt), ("None", SystemBackdrop::None)];
const ACRYLICS: &[(&str, SystemBackdrop)] =
    &[("Acrylic", SystemBackdrop::DesktopAcrylicBase), ("AcrylicThin", SystemBackdrop::DesktopAcrylicThin), ("None", SystemBackdrop::None)];

/// Lines of text, with what is between asterisks in bold.
fn text(id: &'static str, text: &'static str) -> RichTextBlock {
    text.lines().fold(RichTextBlock::new(id).selectable(false), |block, line| {
        // an empty paragraph has no height
        let line = if line.is_empty() { " " } else { line };
        block.paragraph(line.split('*').enumerate().map(|(i, text)| match i % 2 {
            0 => text.into(),
            _ => Run::new(text).font_weight(FontWeight::BOLD).into(),
        }))
    })
}

impl Gallery {
    fn open_backdrop_window(kinds: &'static [(&'static str, SystemBackdrop)], window: &mut Window, cx: &mut Context<Self>) {
        const TITLE: &str = "SystemBackdrop sample window";
        let picked = Rc::new(Cell::new(0));
        let supported = Rc::new(Cell::new(true));
        let theme = Rc::new(Cell::new(None::<ThemeVariant>));
        let picked_theme = Rc::new(Cell::new(0));
        let content = {
            let (picked, supported, theme) = (picked.clone(), supported.clone(), theme.clone());
            move |window: &mut Window, cx: &mut App| {
                let (name, backdrop) = kinds[picked.get()];
                // an unsupported one leaves the window without any
                let shown = if supported.get() { backdrop } else { SystemBackdrop::None };
                let items: Vec<SharedString> = kinds.iter().map(|(name, _)| (*name).into()).collect();
                let status = if supported.get() { String::new() } else { format!("{name} isn't supported. Switching to default color.") };
                let backdrops = {
                    let (picked, supported) = (picked.clone(), supported.clone());
                    ComboBox::new("backdrop").header("Current backdrop ").items(items).selected_index(Some(picked.get())).w_full().on_change(
                        move |&i, window, _| {
                            picked.set(i);
                            supported.set(kinds[i].1.apply(window));
                            window.refresh();
                        },
                    )
                };
                let themes = {
                    let (theme, picked_theme) = (theme.clone(), picked_theme.clone());
                    let selected = picked_theme.get();
                    let items = ["Use system setting", "Light", "Dark"].map(SharedString::from).to_vec();
                    ComboBox::new("theme").header("Window theme ").items(items).selected_index(Some(selected)).w_full().on_change(
                        move |&i, window, _| {
                            picked_theme.set(i);
                            let system = ThemeVariant::from_appearance(window.appearance());
                            theme.set(Some([system, ThemeVariant::Light, ThemeVariant::Dark][i]));
                            window.refresh();
                        },
                    )
                };
                let bar = AppWindowTitleBar::new("").extends_content(true);
                let title = div()
                    .h(px(32.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .pl(px(8.))
                    .child(img(logo()).size(px(18.)))
                    .child(div().text_size(px(12.)).line_height(px(16.)).child(TITLE));
                let choices = div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(20.))
                    .child(div().min_h(px(19.)).child(status))
                    .child(div().w(px(172.)).flex().flex_col().gap(px(20.)).child(backdrops).child(themes));
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    .bg(shown.fill(window, cx))
                    .child(title)
                    .child(choices)
                    .child(div().absolute().top_0().left_0().right_0().child(bar))
                    .into_any_element()
            }
        };
        let mut sample = sample_window(window, TITLE, size(px(900.), px(600.)), content, cx);
        sample.options.titlebar = Some(titlebar_options(TITLE));
        sample.theme(theme).setup(move |window, _| supported.set(kinds[0].1.apply(window))).open(cx, |_, _, _, _| {});
    }

    pub(crate) fn system_backdrops_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut show = |id: &'static str, about: &'static str, kinds, code: &'static str| {
            let button = launch(id, "Show window", move |_, window, cx| Self::open_backdrop_window(kinds, window, cx), cx);
            let content = div().flex_1().min_w_0().flex().flex_col().gap(px(10.)).child(text(id, about)).child(button);
            self.example(id, sample(code, &[]), content, None, None, cx)
        };
        vec![
            show("backdrop-types", TYPES, ALL, include_str!("../../samples/SystemBackdropsBackdropTypes.txt")),
            show("backdrop-mica", MICA, MICAS, include_str!("../../samples/SystemBackdropsMicacontroller.txt")),
            show("backdrop-acrylic", ACRYLIC, ACRYLICS, include_str!("../../samples/SystemBackdropsDesktopacryliccontroller.txt")),
        ]
    }
}
