use std::rc::Rc;
use std::sync::OnceLock;

use gpui_kit::base::input::InputState;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, HighlightStyle, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled, StyledText, Window, div, px,
};
use gpui_kit_winui::tokens::keys;
use gpui_kit_winui::{
    ActiveWinUiTheme as _, AutoSuggestBox, FontIcon, ItemsLayout, ItemsView, RequestedTheme, ScrollViewer, Symbol, TextBox, tool_tip,
};

use super::design::{CopyButton, caption};
use crate::{Gallery, body, family, highlight};

const FLUENT_ONLY: &str = "This icon is only available in Segoe Fluent Icons (the default icon font on Windows 11). On Windows 10, Segoe MDL2 Assets doesn't have it.";

/// An entry of WinUI Gallery's IconsData.json.
struct Icon {
    code: &'static str,
    glyph: char,
    name: &'static str,
    fluent_only: bool,
    tags: Vec<&'static str>,
}

fn icons(cx: &App) -> &'static [Icon] {
    static ICONS: OnceLock<Vec<Icon>> = OnceLock::new();
    ICONS.get_or_init(|| {
        let all = include_str!("../../assets/icons.txt").lines().filter_map(|line| {
            let mut fields = line.split('\t');
            let code = fields.next()?;
            let glyph = char::from_u32(u32::from_str_radix(code, 16).ok()?)?;
            Some(Icon { code, glyph, name: fields.next()?, fluent_only: fields.next()? == "1", tags: fields.collect() })
        });
        // the browser's icon font has only some of them
        let font = cx.text_system().resolve_font(&gpui_kit::font(cx.winui().symbol_font()));
        all.filter(|icon| !cfg!(target_family = "wasm") || cx.text_system().advance(font, px(16.), icon.glyph).is_ok()).collect()
    })
}

/// State the page keeps between frames.
pub(crate) struct State {
    search: Entity<InputState>,
    query: SharedString,
    // indices into the icons
    found: Rc<Vec<usize>>,
    selected: usize,
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        Self {
            search: cx.new(|cx| TextBox::state(window, cx).placeholder("Search icons by name, code, or tags")),
            query: "".into(),
            found: Rc::new((0..icons(cx).len()).collect()),
            selected: 0,
        }
    }

    /// Every word must be in the code, the name or a tag; the first icon found is selected.
    fn filter(&mut self, query: &str, cx: &App) {
        let lower = query.to_lowercase();
        let words: Vec<&str> = lower.split(' ').collect();
        let fits = |icon: &Icon| {
            let name = icon.name.to_lowercase();
            words.iter().all(|w| icon.code.contains(w) || name.contains(w) || icon.tags.iter().any(|t| t.to_lowercase().contains(w)))
        };
        self.found = Rc::new(icons(cx).iter().enumerate().filter(|(_, icon)| fits(icon)).map(|(i, _)| i).collect());
        self.query = query.to_string().into();
        if let Some(first) = self.found.first() {
            self.selected = *first;
        }
    }
}

/// A caption over a SampleCodePresenter; `rust` colours the code as Rust or XAML.
fn code(label: &'static str, text: String, rust: Option<bool>, cx: &App) -> impl IntoElement {
    let t = cx.winui();
    let lines = match rust {
        Some(rust) => highlight::lines(&text, rust, t.is_dark()),
        None => vec![(text.clone(), Vec::new())],
    };
    div()
        .child(caption(label).text_color(t.color(keys::TEXT_FILL_COLOR_SECONDARY)))
        .child(
            div()
                .mt(px(4.))
                .mb(px(8.))
                .min_h(px(32.))
                .flex()
                .items_start()
                .child(
                    ScrollViewer::new(SharedString::from(format!("icon-code-{label}"))).horizontal(true).vertical(false).flex_1().min_w_0().child(
                        div()
                            .flex_none()
                            .pb(px(9.))
                            .whitespace_nowrap()
                            .font_family(family("Consolas"))
                            .text_size(px(14.))
                            .line_height(px(17.))
                            .children(lines.into_iter().map(|(line, runs)| {
                                let runs = runs.into_iter().map(|(r, color)| (r, HighlightStyle { color: Some(color), ..Default::default() }));
                                StyledText::new(line).with_highlights(runs)
                            })),
                    ),
                )
                .child(div().flex_none().mt(px(1.)).ml(px(8.)).mr(px(8.)).child(CopyButton::new(SharedString::from(format!("icon-copy-{label}")), text))),
        )
}

impl Gallery {
    fn icon_details(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some(icon) = icons(cx).get(self.iconography.selected) else {
            return div().into_any_element();
        };
        let this = cx.entity().downgrade();
        let t = cx.winui();
        let caution = t.color("SystemFillColorCautionBrush");
        let secondary = t.color(keys::TEXT_FILL_COLOR_SECONDARY);
        let (card, stroke) = (t.color(keys::CARD_BACKGROUND_FILL_COLOR_DEFAULT), t.color(keys::CARD_STROKE_COLOR_DEFAULT));
        let upper = icon.code.to_uppercase();
        let symbol = Symbol::ALL.iter().map(|s| format!("{s:?}")).find(|s| s == icon.name);

        div()
            .flex()
            .flex_col()
            .pl(px(16.))
            .py(px(16.))
            .pr(px(8.))
            .child(
                div()
                    .flex()
                    .items_start()
                    .mb(px(28.))
                    .child(
                        CopyButton::new("icon-copy-glyph", icon.glyph.to_string())
                            .glyph(icon.glyph.to_string(), 48., 9.),
                    )
                    .when(icon.fluent_only, |d| {
                        d.child(
                            div()
                                .id("icon-fluent-only")
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .mt(px(4.))
                                .ml(px(8.))
                                .text_color(caution)
                                .tooltip(tool_tip(FLUENT_ONLY))
                                .child(FontIcon::new("\u{e7ba}").font_size(px(12.)))
                                .child(caption("Only supported in Segoe Fluent Icons")),
                        )
                    }),
            )
            .child(code("Icon name", icon.name.into(), None, cx))
            .child(code("Text glyph", format!("&#x{upper};"), None, cx))
            .child(code("Code glyph", format!("\\u{{{}}}", icon.code), None, cx))
            .child(code("FontIcon XAML", format!("<FontIcon Glyph=\"&#x{upper};\" />"), Some(false), cx))
            .child(code("FontIcon Rust", format!("FontIcon::new(\"\\u{{{}}}\")", icon.code), Some(true), cx))
            .when_some(symbol, |d, name| {
                d.child(code("SymbolIcon XAML", format!("<SymbolIcon Symbol=\"{name}\" />"), Some(false), cx))
                    .child(code("SymbolIcon Rust", format!("SymbolIcon::new(Symbol::{name})"), Some(true), cx))
            })
            .child(caption("Tags").mt(px(4.)).text_color(secondary))
            .child(match icon.tags.is_empty() {
                true => body("No tags available.").mt(px(4.)),
                false => div().flex().flex_wrap().gap(px(4.)).mt(px(10.)).children(icon.tags.iter().enumerate().map(|(i, tag)| {
                    let this = this.clone();
                    let hover = t.color(keys::SUBTLE_FILL_COLOR_SECONDARY);
                    div()
                        .id(("icon-tag", i))
                        .max_w_full()
                        .px(px(8.))
                        .py(px(3.))
                        .rounded(px(12.))
                        .bg(card)
                        .border_1()
                        .border_color(stroke)
                        .hover(|d| d.bg(hover))
                        .child(caption(*tag).truncate().text_color(secondary))
                        .on_click(move |_, window, cx| {
                            this.update(cx, |g, cx| {
                                g.iconography.search.update(cx, |s, cx| s.set_value(*tag, window, cx));
                                g.iconography.filter(tag, cx);
                                cx.notify();
                            })
                            .ok();
                        })
                })),
            })
            .into_any_element()
    }

    pub(crate) fn iconography_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let gutter = self.gutter();
        let narrow = self.narrow;
        let details = self.icon_details(cx);
        let state = &self.iconography;
        let t = cx.winui();

        let search = AutoSuggestBox::new("IconsAutoSuggestBox", &state.search)
            .query_icon("\u{e721}")
            .on_text_changed({
                let this = this.clone();
                move |text, _, _, cx| {
                    this.update(cx, |g, cx| {
                        // a tag that was clicked has been looked up already
                        if g.iconography.query != *text {
                            g.iconography.filter(text, cx);
                            cx.notify();
                        }
                    })
                    .ok();
                }
            })
            .w(px(304.))
            .max_w_full();

        let found = state.found.clone();
        let items = ItemsView::new(SharedString::from(format!("icons-{}", state.query)))
            .layout(ItemsLayout::UniformGrid { min_row_spacing: 8., min_column_spacing: 8., max_columns: None })
            .item_size(96., 96.)
            .selected(state.found.iter().position(|i| *i == state.selected))
            .on_selection_change({
                let found = found.clone();
                move |selected, _, cx| {
                    let Some(icon) = selected.first().and_then(|i| found.get(*i)).copied() else { return };
                    this.update(cx, |g, cx| {
                        g.iconography.selected = icon;
                        cx.notify();
                    })
                    .ok();
                }
            })
            .lazy_items(found.len(), move |i, _, cx| {
                let icon = &icons(cx)[found[i]];
                let t = cx.winui();
                div()
                    .id("tile")
                    .size_full()
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .pb(px(16.))
                    .rounded(t.radius(keys::CONTROL_CORNER_RADIUS))
                    .bg(t.color(keys::CARD_BACKGROUND_FILL_COLOR_DEFAULT))
                    .border_1()
                    .border_color(t.color(keys::CARD_STROKE_COLOR_DEFAULT))
                    .tooltip(tool_tip(icon.name))
                    .child(FontIcon::new(icon.glyph.to_string()).font_size(px(28.)))
                    .child(
                        div().absolute().left(px(8.)).right(px(8.)).bottom(px(8.)).flex().justify_center().child(
                            caption(icon.name).min_w_0().truncate().text_color(t.color(keys::TEXT_FILL_COLOR_SECONDARY)),
                        ),
                    )
            })
            .p(px(16.))
            .pt(px(19.));

        // beside the icons, or under them where there is no room
        let panel = div()
            .flex_none()
            .bg(t.color(keys::CARD_BACKGROUND_FILL_COLOR_DEFAULT))
            .border_color(t.color(keys::DIVIDER_STROKE_COLOR_DEFAULT))
            .map(|d| match narrow {
                true => d.h(px(260.)).border_t_1().rounded_b(px(7.)),
                false => d.w(px(334.)).h_full().border_l_1().rounded_r(px(7.)),
            })
            .child(ScrollViewer::new(("icon-details", state.selected)).size_full().child(details));

        let page = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(8.))
            .px(gutter)
            .pb(gutter)
            .child(div().flex_none().mt(px(16.)).child(search))
            .child(
                div().flex_1().min_h_0().child(RequestedTheme::new(
                    self.sample_theme,
                    div()
                        .size_full()
                        .flex()
                        .when(narrow, |d| d.flex_col())
                        .rounded(px(8.))
                        .bg(t.color(keys::SOLID_BACKGROUND_FILL_COLOR_BASE))
                        .border_1()
                        .border_color(t.color(keys::CARD_STROKE_COLOR_DEFAULT))
                        .child(items.flex_1().min_w_0().min_h_0())
                        .child(panel),
                )),
            );
        vec![page.into_any_element()]
    }
}
