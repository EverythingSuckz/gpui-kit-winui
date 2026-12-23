use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Div, Entity, FontWeight, HighlightStyle, Hsla, ImageFormat, IntoElement, ParentElement as _, SharedString,
    Styled, StyledText, WeakEntity, Window, div, img, px, rgb,
};
use gpui_kit_winui::tokens::keys;
use gpui_kit_winui::{
    ActiveWinUiTheme as _, Button, ButtonVariants as _, FontIcon, Hyperlink, InfoBar, InfoBarSeverity, RequestedTheme, ScrollViewer, SelectorBar,
    SelectorBarItem, Slider, SliderState, TextBlock, ToggleSwitch, WinUiTheme,
};

use super::color_tiles::{BACKGROUND, Example, FILL, HIGH_CONTRAST, Paint, SIGNAL, STROKE, TEXT, Tile};
use super::design::{CopyButton, caption};
use crate::{Gallery, PageTransition, body, family, highlight, home};

const SECTIONS: [&str; 6] = ["Text", "Fill", "Stroke", "Background", "Signal", "High Contrast"];
const EXAMPLES: [&[Example]; 5] = [TEXT, FILL, STROKE, BACKGROUND, SIGNAL];

/// State the page keeps between frames.
pub(crate) struct State {
    section: usize,
    // when the section changed and which way it came in
    changed: Option<(web_time::Instant, PageTransition)>,
    slider: Entity<SliderState>,
    switches: [bool; 2],
}

impl State {
    pub(crate) fn new(_window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        Self {
            section: 0,
            changed: None,
            slider: cx.new(|_| SliderState::new().min(0.).max(100.).step(1.).default_value(40.)),
            switches: [false; 2],
        }
    }
}

impl Paint {
    fn color(self, cx: &App) -> Hsla {
        match self {
            // high contrast has no brush for some of them
            Self::Key(key) if cx.winui().resource(key).is_none() => gpui_kit::transparent_black(),
            Self::Key(key) => cx.winui().color(key),
            Self::Rgb(hex) => rgb(hex).into(),
        }
    }
}

/// `<Hyperlink>`s to the pages of the materials a tile stands for.
fn materials(id: &'static str, this: &WeakEntity<Gallery>) -> impl IntoElement {
    let link = |text: &'static str, page: &'static str| {
        let this = this.clone();
        Hyperlink::new(text).on_click(move |_, cx| {
            this.update(cx, |g, cx| g.navigate(page.into(), cx)).ok();
        })
    };
    TextBlock::new("See ")
        .id(id)
        .child(link("SystemBackdrop", "SystemBackdrops"))
        .child(" and ")
        .child(link("SystemBackdropElement", "SystemBackdropElement"))
        .text_size(px(12.))
        .line_height(px(16.))
}

/// GalleryTileGridStyle around rows of ColorTiles, one tile a line on a phone.
fn tiles(id: &str, rows: &[&'static [Tile]], phone: bool, this: &WeakEntity<Gallery>, cx: &App) -> Div {
    let t = cx.winui();
    let stroke = t.color(keys::CARD_STROKE_COLOR_DEFAULT);
    let base = t.color(keys::SOLID_BACKGROUND_FILL_COLOR_BASE);
    // inside the grid's border
    let radius = t.radius(keys::OVERLAY_CORNER_RADIUS) - px(1.);
    let last_row = rows.len() - 1;
    div()
        .flex()
        .flex_col()
        .bg(t.color(keys::SOLID_BACKGROUND_FILL_COLOR_BASE))
        .border_1()
        .border_color(stroke)
        .rounded(t.radius(keys::OVERLAY_CORNER_RADIUS))
        .children(rows.iter().enumerate().map(|(r, row)| {
            let last = row.len() - 1;
            div().flex().when(phone, |d| d.flex_col()).children(row.iter().enumerate().map(|(i, tile)| {
                let foreground = tile.foreground.color(cx);
                let (top, bottom) = (r == 0, r == last_row);
                let (left, right) = (i == 0, i == last);
                let corners = match phone {
                    true => [top && left, top && left, bottom && right, bottom && right],
                    false => [top && left, top && right, bottom && right, bottom && left],
                };
                let id = format!("{id}-{r}-{i}");
                div()
                    .when(!phone, |d| d.flex_1().min_w_0())
                    .flex()
                    .flex_col()
                    .p(px(12.))
                    .bg(tile.background.color(cx))
                    .text_color(foreground)
                    .when(corners[0], |d| d.rounded_tl(radius))
                    .when(corners[1], |d| d.rounded_tr(radius))
                    .when(corners[2], |d| d.rounded_br(radius))
                    .when(corners[3], |d| d.rounded_bl(radius))
                    // over the grid's own background, as WinUI keeps a tile's off its border
                    .when(tile.separator && !phone, |d| d.relative().child(div().absolute().top_0().bottom_0().right_0().w(px(1.)).bg(base).child(div().size_full().bg(stroke))))
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(div().text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).child(tile.name))
                                    .child(caption(tile.what).mt(px(2.)).opacity(0.8)),
                            )
                            .when(!tile.brush.is_empty(), |d| {
                                d.child(CopyButton::new(SharedString::from(id), tile.brush).tooltip("Copy brush name").on_tile(foreground))
                            }),
                    )
                    .child(div().flex_1().min_h(px(43.)))
                    .child(match tile.brush {
                        "" => div().pt(px(22.)).child(materials(tile.name, this)),
                        brush => caption(brush).pb(px(6.)),
                    })
            }))
        }))
}

impl Gallery {
    /// What the ColorPageExample `title` shows its brushes on.
    fn color_example(&self, title: &'static str, this: &WeakEntity<Self>, cx: &App) -> AnyElement {
        let t = cx.winui();
        let color = |key: &str| t.color(key);
        let control = t.radius(keys::CONTROL_CORNER_RADIUS);
        let overlay = t.radius(keys::OVERLAY_CORNER_RADIUS);
        let aa = |key: &str| div().text_size(px(42.)).line_height(px(56.)).font_weight(FontWeight::SEMIBOLD).text_color(color(key)).child("Aa");
        let surface = |fill: &str, stroke: &str| {
            div().relative().w(px(120.)).h(px(40.)).rounded(overlay).bg(color(fill)).border_1().border_color(color(stroke))
        };
        // the page layer on the right of a small window
        let layer = |fill: &str| {
            div()
                .absolute()
                .right_0()
                .top_0()
                .bottom_0()
                .w(px(90.))
                .rounded_r(overlay - px(1.))
                .bg(color(fill))
                .border_l_1()
                .border_color(color("CardStrokeColorDefaultBrush"))
        };
        let switch = |i: usize| {
            let this = this.clone();
            ToggleSwitch::new(("color-switch", i)).on_content("").off_content("").min_w(px(40.)).checked(self.color_page.switches[i]).on_click(move |on, _, cx| {
                let on = *on;
                this.update(cx, |g, cx| {
                    g.color_page.switches[i] = on;
                    cx.notify();
                })
                .ok();
            })
        };
        match title {
            "Text" => aa("TextFillColorPrimaryBrush").into_any_element(),
            "Accent Text" => aa("AccentTextFillColorPrimaryBrush").into_any_element(),
            "Text On Accent" => aa("TextOnAccentFillColorPrimaryBrush").into_any_element(),
            "Control Fill" => Button::new("color-fill").label("Text").into_any_element(),
            "Control Alt Fill" => switch(0).into_any_element(),
            "Neutral Solid" => Slider::new("color-slider", &self.color_page.slider).accessibility_label("Neutral solid").w(px(240.)).into_any_element(),
            // a ScrollBar at rest: its thin indicator between room for two arrows
            "Neutral Strong" => div()
                .relative()
                .w(px(200.))
                .h(px(20.))
                .child(div().absolute().left(px(15.)).bottom(px(3.)).w(px(30.)).h(px(2.)).rounded_full().bg(color("ControlStrongFillColorDefaultBrush")))
                .into_any_element(),
            "Subtle Fill" => div()
                .child(div().p(px(8.)).child(body("Rest")))
                .child(div().min_w(px(120.)).p(px(12.)).rounded(control).bg(color("SubtleFillColorSecondaryBrush")).child(body("Hover")))
                .into_any_element(),
            "Control On Image Fill" => div()
                .relative()
                .child(
                    img(home::cached("valley", ImageFormat::Jpeg, include_bytes!("../../assets/valley.jpg"))).h(px(150.)).rounded(control),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(8.))
                        .right(px(8.))
                        .size(px(20.))
                        .rounded(control)
                        .bg(color("ControlOnImageFillColorDefaultBrush"))
                        .border_1()
                        .border_color(color("ControlStrongStrokeColorDefaultBrush")),
                )
                .into_any_element(),
            "Accent Fill" => Button::new("color-accent").label("Text").accent().into_any_element(),
            "Card Stroke" => div().w(px(60.)).h(px(48.)).rounded(control).bg(color("CardBackgroundFillColorDefaultBrush")).into_any_element(),
            "Control Elevation (gradient strokes)" => Button::new("color-elevation").label("Text").into_any_element(),
            "Control Stroke" => Button::new("color-stroke").label("Text").into_any_element(),
            "Control Strong Stroke" => switch(1).into_any_element(),
            "Surface Stroke" => surface("AcrylicBackgroundFillColorBaseBrush", "SurfaceStrokeColorDefaultBrush").into_any_element(),
            "Divider Stroke" => surface("AcrylicBackgroundFillColorBaseBrush", "SurfaceStrokeColorDefaultBrush")
                .flex()
                .justify_center()
                .child(div().w(px(1.)).h_full().bg(color("DividerStrokeColorDefaultBrush")))
                .into_any_element(),
            "Focus Stroke" => div()
                .rounded(px(10.))
                .border_2()
                .border_color(color("FocusStrokeColorOuterBrush"))
                .child(
                    div().rounded(px(8.)).border_2().border_color(color("FocusStrokeColorInnerBrush")).child(
                        div()
                            .w(px(120.))
                            .h(px(40.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.))
                            .border_1()
                            .border_color(color("SurfaceStrokeColorDefaultBrush"))
                            .child(body("Text")),
                    ),
                )
                .into_any_element(),
            "Card Background" => div()
                .w(px(60.))
                .h(px(30.))
                .rounded(control)
                .bg(color("CardBackgroundFillColorDefaultBrush"))
                .border_1()
                .border_color(color("CardStrokeColorDefaultBrush"))
                .into_any_element(),
            "Smoke Background" => surface("CardBackgroundFillColorDefaultBrush", "CardStrokeColorDefaultBrush").into_any_element(),
            "Layer" => surface("AcrylicBackgroundFillColorBaseBrush", "CardStrokeColorDefaultBrush")
                .child(layer("LayerFillColorDefaultBrush"))
                .into_any_element(),
            "Layer on Acrylic" => surface("AcrylicBackgroundFillColorDefaultBrush", "CardStrokeColorDefaultBrush")
                .child(layer("LayerOnAcrylicFillColorDefaultBrush"))
                .into_any_element(),
            "Layer on Mica Base Alt" => div()
                .p(px(8.))
                .rounded(overlay)
                .bg(color("SolidBackgroundFillColorBaseBrush"))
                .child(
                    div()
                        .w(px(150.))
                        .h(px(30.))
                        .flex()
                        .items_center()
                        .pl(px(8.))
                        .pr(px(12.))
                        .rounded(control)
                        .border_1()
                        .border_color(color("ControlStrokeColorSecondaryBrush"))
                        .child(caption("Text").flex_1())
                        .child(FontIcon::new("\u{e711}").font_size(px(12.))),
                )
                .into_any_element(),
            "Solid Background" => surface("SolidBackgroundFillColorBaseBrush", "CardStrokeColorDefaultBrush").rounded(control).into_any_element(),
            "Mica Background" | "Acrylic Background" => {
                surface("AcrylicBackgroundFillColorBaseBrush", "CardStrokeColorDefaultBrush").into_any_element()
            }
            "Accent Acrylic Background" => {
                surface("AccentAcrylicBackgroundFillColorBaseBrush", "CardStrokeColorDefaultBrush").into_any_element()
            }
            _ => div()
                .w(px(458.))
                .max_w_full()
                .child(
                    InfoBar::new("color-signal")
                        .title("Title")
                        .message("This is body text. Windows 11 is faster and more intuitive.")
                        .severity(InfoBarSeverity::Error)
                        .closable(false)
                        .open(true),
                )
                .into_any_element(),
        }
    }

    fn color_section(&self, this: &WeakEntity<Self>, cx: &App) -> Div {
        let phone = self.phone;
        let section = div().flex().flex_col().gap(px(4.));
        let Some(examples) = EXAMPLES.get(self.color_page.section) else {
            let intro = "Below are the default high contrast themes shown. The brush names are the same, and the OS will choose the right colors based on the selected theme.";
            return section.pt(px(12.)).child(body(intro)).children(HIGH_CONTRAST.iter().enumerate().map(|(i, (name, rows))| {
                div()
                    .child(
                        div()
                            .mt(px(if i == 0 { 12. } else { 24. }))
                            .mb(px(4.))
                            .text_size(px(20.))
                            .line_height(px(28.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(*name),
                    )
                    .child(RequestedTheme::new(self.sample_theme, tiles(name, rows, phone, this, cx)))
            }));
        };
        let t = cx.winui();
        let stroke = t.color(keys::CARD_STROKE_COLOR_DEFAULT);
        section.children(examples.iter().map(|example| {
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .mt(px(36.))
                        .mb(px(8.))
                        .p(px(12.))
                        .rounded(px(8.))
                        .bg(t.color(keys::SOLID_BACKGROUND_FILL_COLOR_BASE))
                        .bg(example.background.color(cx))
                        .border_1()
                        .border_color(stroke)
                        .text_color(example.foreground.color(cx))
                        .child(div().text_size(px(20.)).line_height(px(28.)).font_weight(FontWeight::SEMIBOLD).child(example.title))
                        .child(caption(example.description).mt(px(4.)).opacity(0.8))
                        .child(div().mt(px(12.)).flex().justify_center().child(self.color_example(example.title, this, cx))),
                )
                .children(example.grids.iter().enumerate().map(|(i, row)| tiles(&format!("{}-{i}", example.title), &[row], phone, this, cx)))
        }))
    }

    pub(crate) fn color_samples(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let gutter = self.gutter();
        let selected = self.color_page.section;

        let dark = WinUiTheme::app(cx).is_dark();
        let code = highlight::lines("div().text_color(cx.winui().color(\"TextFillColorPrimaryBrush\"))", true, dark).into_iter().map(|(line, runs)| {
            StyledText::new(line).with_highlights(runs.into_iter().map(|(r, color)| (r, HighlightStyle { color: Some(color), ..Default::default() })))
        });
        let bar = SelectorBar::new("ColorSections").items(SECTIONS.map(SelectorBarItem::new)).selected_index(Some(selected)).on_change({
            let this = this.clone();
            move |i, _, cx| {
                let i = *i;
                this.update(cx, |g, cx| {
                    let way = if i > g.color_page.section { PageTransition::FromRight } else { PageTransition::FromLeft };
                    g.color_page.changed = Some((web_time::Instant::now(), way));
                    g.color_page.section = i;
                    cx.notify();
                })
                .ok();
            }
        });
        let head = div()
            .flex_none()
            .px(gutter)
            .child(body("The brushes below are part of WinUI 3 and you can reference them in your app. For example:"))
            .child(
                ScrollViewer::new("color-code")
                    .horizontal(true)
                    .vertical(false)
                    .mt(px(16.))
                    .child(div().whitespace_nowrap().font_family(family("Consolas")).text_size(px(14.)).line_height(px(16.)).children(code)),
            )
            // six sections don't fit a phone
            .child(ScrollViewer::new("color-sections").horizontal(true).vertical(false).mt(px(15.)).mb(px(-2.)).ml(px(-12.)).child(div().flex().flex_none().child(bar)));

        let (dx, alpha) = match self.color_page.changed {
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
        let content = div().relative().left(px(dx)).opacity(alpha).px(gutter).pb(gutter).child(self.color_section(&this, cx));
        let content = match selected == SECTIONS.len() - 1 {
            true => content.into_any_element(),
            false => RequestedTheme::new(self.sample_theme, content).into_any_element(),
        };
        let scroller = ScrollViewer::new(("color-section", selected)).flex_1().min_h_0().child(content);
        vec![head.into_any_element(), scroller.into_any_element()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit_winui::ThemeVariant;

    // only high contrast may miss a brush: elsewhere it is a wrong name
    #[gpui_kit::test]
    fn every_brush_exists(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            gpui_kit_winui::init(cx);
            for variant in [ThemeVariant::Light, ThemeVariant::Dark, ThemeVariant::HighContrast] {
                let _scope = variant.enter(cx);
                let exists = |paint: Paint| {
                    if let (Paint::Key(key), true) = (paint, variant != ThemeVariant::HighContrast) {
                        assert!(cx.winui().resource(key).is_some(), "{key}");
                    }
                    paint.color(cx);
                };
                for example in EXAMPLES.into_iter().flatten() {
                    exists(example.background);
                    exists(example.foreground);
                    for tile in example.grids.iter().copied().flatten() {
                        exists(tile.background);
                        exists(tile.foreground);
                    }
                }
            }
        });
    }
}
