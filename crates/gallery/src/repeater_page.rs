//! The ItemsRepeater page: WinUI-Gallery's ItemsRepeaterPage samples.

use gpui_kit::{AnyElement, Context, FontWeight, Hsla, IntoElement, ParentElement, SharedString, Size, Styled, prelude::*, px, rgb, size};
use gpui_kit_winui::{
    ActiveWinUiTheme as _, Arranged, Button, ComboBox, FlowAlignment, ItemsRepeater, RadioButton, RepeaterLayout, ScrollViewer, Slider, TextBox,
    templates::Override, tokens::keys,
};

use super::{Gallery, body, sample};
use gpui_kit_winui::zoom::{Div, div};

/// ItemsRepeaterPage's MaxLength: a bar's full length.
pub const MAX_LENGTH: f32 = 425.;

pub const COLORS: [(&str, u32); 20] = [
    ("Blue", 0x0000ff),
    ("BlueViolet", 0x8a2be2),
    ("Crimson", 0xdc143c),
    ("DarkCyan", 0x008b8b),
    ("DarkGoldenrod", 0xb8860b),
    ("DarkMagenta", 0x8b008b),
    ("DarkOliveGreen", 0x556b2f),
    ("DarkRed", 0x8b0000),
    ("DarkSlateBlue", 0x483d8b),
    ("DeepPink", 0xff1493),
    ("IndianRed", 0xcd5c5c),
    ("MediumSlateBlue", 0x7b68ee),
    ("Maroon", 0x800000),
    ("MidnightBlue", 0x191970),
    ("Peru", 0xcd853f),
    ("SaddleBrown", 0x8b4513),
    ("SteelBlue", 0x4682b4),
    ("OrangeRed", 0xff4500),
    ("Firebrick", 0xb22222),
    ("DarkKhaki", 0xbdb76b),
];

const FRUITS: [&str; 7] = ["Apricots", "Bananas", "Grapes", "Strawberries", "Watermelon", "Plums", "Blueberries"];
const VEGETABLES: [&str; 7] = ["Broccoli", "Spinach", "Sweet potato", "Cauliflower", "Onion", "Brussels sprouts", "Carrots"];
const GRAINS: [&str; 7] = ["Rice", "Quinoa", "Pasta", "Bread", "Farro", "Oats", "Barley"];
const PROTEINS: [&str; 7] = ["Steak", "Chicken", "Tofu", "Salmon", "Pork", "Chickpeas", "Eggs"];
const EXTRAS: [&str; 7] = ["Garlic", "Lemon", "Butter", "Lime", "Feta Cheese", "Parmesan Cheese", "Breadcrumbs"];

const MIXED: [Result<u32, &str>; 9] = [
    Ok(64),
    Err("Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua."),
    Ok(128),
    Err("Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat."),
    Ok(256),
    Err("Duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore eu fugiat nulla pariatur."),
    Ok(512),
    Err("Excepteur sint occaecat cupidatat non proident, sunt in culpa qui officia deserunt mollit anim id est laborum."),
    Ok(1024),
];

// Segoe UI Variable's natural line height, for text without a LineHeight
const LINE_FACTOR: f32 = 1.33;

pub struct Recipe {
    pub num: usize,
    pub color: u32,
    pub ingredients: Vec<&'static str>,
}

type Card = (usize, u32, Vec<&'static str>, f32);

pub struct Rng(u64);

impl Rng {
    pub fn seeded() -> Self {
        Self(web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64) | 1)
    }

    /// In `lo..hi`, as .NET's `Random.Next(lo, hi)`.
    pub fn next(&mut self, lo: usize, hi: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        lo + (self.0 % (hi - lo).max(1) as u64) as usize
    }
}

/// GetRecipeList: a colour, one of the first six of each food group, then
/// up to three extras.
pub fn recipes(rng: &mut Rng) -> Vec<Recipe> {
    (0..1000)
        .map(|num| {
            let color = COLORS[rng.next(0, 19)].1;
            let mut ingredients =
                vec![FRUITS[rng.next(0, 6)], VEGETABLES[rng.next(0, 6)], GRAINS[rng.next(0, 6)], PROTEINS[rng.next(0, 6)]];
            let mut i = 0;
            while i < rng.next(0, 4) {
                let extra = EXTRAS[rng.next(0, 6)];
                if !ingredients.contains(&extra) {
                    ingredients.push(extra);
                }
                i += 1;
            }
            Recipe { num, color, ingredients }
        })
        .collect()
}

/// The sample's ActivityFeedLayout: rows of three, alternating a double-wide
/// item at the end and at the start; only whole rows are laid out.
fn activity_feed(available: Size<f32>, count: usize, min: Size<f32>, row_spacing: f32, column_spacing: f32) -> Arranged {
    let width = min.width.max((available.width - column_spacing * 3.) / 4.);
    let rows = count / 3;
    let mut rects = vec![gpui_kit::Bounds::default(); count];
    for row in 0..rows {
        let y = row as f32 * (min.height + row_spacing);
        let widths = if row % 2 == 0 { [width, width, width * 2. + column_spacing] } else { [width * 2. + column_spacing, width, width] };
        let mut x = 0.;
        for (col, w) in widths.into_iter().enumerate() {
            rects[row * 3 + col] = gpui_kit::Bounds::new(gpui_kit::point(x, y), size(w, min.height));
            x += w + column_spacing;
        }
    }
    let height = (rows as f32 - 1.) * (min.height + row_spacing) + min.height;
    Arranged { rects, extent: size(width * 4. + column_spacing * 2., height.max(0.)) }
}

/// The sample's VariedImageSizeLayout: fixed-width columns, each item into the
/// shortest one.
fn varied_columns(available: Size<f32>, count: usize, width: f32, size_of: &mut dyn FnMut(usize) -> Size<f32>) -> Arranged {
    let columns = ((available.width / width) as usize).max(1);
    let mut offsets = vec![0f32; columns];
    let rects = (0..count)
        .map(|i| {
            let (col, y) = offsets.iter().copied().enumerate().fold((0, f32::MAX), |best, (c, y)| if y < best.1 { (c, y) } else { best });
            let h = size_of(i).height;
            offsets[col] += h;
            gpui_kit::Bounds::new(gpui_kit::point(col as f32 * width, y), size(width, h))
        })
        .collect();
    Arranged { rects, extent: size(columns as f32 * width, offsets.into_iter().fold(0., f32::max)) }
}

fn recipe_height(r: &Recipe) -> f32 {
    // margin 5, the 75 tall swatch with margin 8, the title, a blank line then
    // one per ingredient, margin 15, margin 5
    5. + 8. + 75. + 8. + 28. * LINE_FACTOR + (r.ingredients.len() + 1) as f32 * 14. * LINE_FACTOR + 15. + 5.
}

fn radios(this: &gpui_kit::WeakEntity<Gallery>, key: &str, labels: &[&'static str], checked: usize, set: fn(&mut Gallery, usize)) -> Div {
    div().flex().flex_col().gap(px(8.)).children(labels.iter().enumerate().map(|(i, label)| {
        let this = this.clone();
        RadioButton::new(SharedString::from(format!("{key}-{i}"))).label(*label).checked(checked == i).on_click(move |_, cx| {
            this.update(cx, |g, cx| {
                set(g, i);
                cx.notify();
            })
            .ok();
        })
    }))
}

impl Gallery {
    pub(super) fn items_repeater_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let t = cx.winui();
        let chrome_low = t.color(keys::SYSTEM_CHROME_LOW_COLOR);
        let accent = t.color(keys::SYSTEM_CONTROL_BACKGROUND_ACCENT_BRUSH);
        let chrome_medium = t.color(keys::SYSTEM_CONTROL_BACKGROUND_CHROME_MEDIUM_BRUSH);
        let chrome_white = t.color(keys::SYSTEM_CONTROL_FOREGROUND_CHROME_WHITE_BRUSH);
        let control_fill = t.color(keys::CONTROL_FILL_COLOR_DEFAULT_BRUSH);
        let control_stroke = t.color(keys::CONTROL_STROKE_COLOR_DEFAULT_BRUSH);
        let base_low = t.color(keys::SYSTEM_CONTROL_BACKGROUND_BASE_LOW_BRUSH);
        let alt_high = t.color(keys::SYSTEM_CONTROL_FOREGROUND_ALT_HIGH_BRUSH);
        let inverse = t.color(keys::TEXT_FILL_COLOR_INVERSE_BRUSH);
        let base_high = t.color(keys::SYSTEM_CONTROL_FOREGROUND_BASE_HIGH_BRUSH);
        let radius = t.radius(keys::CONTROL_CORNER_RADIUS);
        let header = |text: &'static str| body(text).mb(px(8.));

        let bars = self.rep_bars.clone();
        let layout = self.rep_layout;
        let basic_repeater = ItemsRepeater::new("repeater", bars.len(), move |i, _, _| {
            let length = bars[i];
            match layout {
                1 => div()
                    .w(px(48.))
                    .h(px((MAX_LENGTH / 4.).floor()))
                    .bg(chrome_low)
                    .child(div().w(px(48.)).h(px(length / 4.)).bg(accent))
                    .into_any_element(),
                2 => {
                    let max = (MAX_LENGTH / 6.).floor();
                    let d = length / 6.;
                    div()
                        .size(px(max))
                        .rounded_full()
                        .bg(chrome_low)
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(div().size(px(d)).rounded_full().bg(accent))
                        .into_any_element()
                }
                _ => div().w(px(MAX_LENGTH)).h(px(24.)).bg(chrome_low).child(div().w(px(length)).h_full().bg(accent)).into_any_element(),
            }
        })
        .item_size(move |_, _, _| match layout {
            1 => size(48., (MAX_LENGTH / 4.).floor()),
            2 => size((MAX_LENGTH / 6.).floor(), (MAX_LENGTH / 6.).floor()),
            _ => size(MAX_LENGTH, 24.),
        })
        .layout(match layout {
            1 => RepeaterLayout::Stack { vertical: false, spacing: 8. },
            2 => RepeaterLayout::UniformGrid { min_item: None, min_row_spacing: 8., min_column_spacing: 8. },
            _ => RepeaterLayout::Stack { vertical: true, spacing: 8. },
        })
        .when(layout == 2, |r| r.max_w(px(540.)))
        .when(layout != 1, |r| r.w_full());
        const LAYOUTS: [&str; 3] = ["VerticalStackLayout", "HorizontalStackLayout", "UniformGridLayout"];
        const TEMPLATES: [&str; 3] = ["HorizontalBarTemplate", "VerticalBarTemplate", "CircularTemplate"];
        const LAYOUT_CODE: [&str; 3] = [
            r#"<StackLayout x:Name="VerticalStackLayout" Orientation="Vertical" Spacing="8"/>"#,
            r#"<StackLayout x:Name="HorizontalStackLayout" Orientation="Horizontal" Spacing="8"/> "#,
            r#"<UniformGridLayout x:Name="UniformGridLayout" MinRowSpacing="8" MinColumnSpacing="8"/>"#,
        ];
        const TEMPLATE_CODE: [&str; 3] = [
            "<DataTemplate x:Key=\"HorizontalBarTemplate\" x:DataType=\"l:Bar\">\n    <Border Background=\"{ThemeResource SystemChromeLowColor}\" Width=\"{x:Bind MaxLength}\" >\n        <Rectangle Fill=\"{ThemeResource SystemAccentColor}\" Width=\"{x:Bind Length}\" \n                   Height=\"24\" HorizontalAlignment=\"Left\"/> \n    </Border>\n</DataTemplate>",
            "<DataTemplate x:Key=\"VerticalBarTemplate\" x:DataType=\"l:Bar\">\n    <Border Background=\"{ThemeResource SystemChromeLowColor}\" Height=\"{x:Bind MaxHeight}\">\n        <Rectangle Fill=\"{ThemeResource SystemAccentColor}\" Height=\"{x:Bind Height}\" \n                   Width=\"48\" VerticalAlignment=\"Top\"/>\n    </Border>\n</DataTemplate>",
            "<DataTemplate x:Key=\"CircularTemplate\" x:DataType=\"l:Bar\">\n    <Grid>\n        <Ellipse Fill=\"{ThemeResource SystemChromeLowColor}\" Height=\"{x:Bind MaxDiameter}\" \n                 Width=\"{x:Bind MaxDiameter}\" VerticalAlignment=\"Center\" HorizontalAlignment=\"Center\"/>\n        <Ellipse Fill=\"{ThemeResource SystemAccentColor}\" Height=\"{x:Bind Diameter}\" \n                 Width=\"{x:Bind Diameter}\" VerticalAlignment=\"Center\" HorizontalAlignment=\"Center\"/>\n    </Grid>\n</DataTemplate>",
        ];
        let basic = self.example(
            "repeater-basic",
            sample(
                include_str!("../samples/ItemsRepeaterBasicNonInteractiveItems.txt"),
                &[
                    ("Layout", LAYOUTS[layout].into()),
                    ("ElementGenerator", TEMPLATES[layout].into()),
                    ("SampleCodeLayout", LAYOUT_CODE[layout].into()),
                    ("SampleCodeDT", TEMPLATE_CODE[layout].into()),
                ],
            ),
            div()
                .flex_1()
                .w_full()
                .flex()
                .flex_col()
                .when(layout == 1, |d| d.justify_center())
                .child(ScrollViewer::new("repeater-basic-scroll").w_full().max_h(px(500.)).child(basic_repeater)),
            None,
            Some(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(12.))
                    .child(Button::new("repeater-add").label("Add Item").min_w(px(150.)).on_click({
                        let this = this.clone();
                        move |_, _, cx| {
                            this.update(cx, |g, cx| {
                                let length = g.rep_rng.next(0, MAX_LENGTH as usize) as f32;
                                g.rep_bars.push(length);
                                cx.notify();
                            })
                            .ok();
                        }
                    }))
                    .child(Button::new("repeater-remove").label("Remove Item").min_w(px(150.)).disabled(self.rep_bars.is_empty()).on_click({
                        let this = this.clone();
                        move |_, _, cx| {
                            this.update(cx, |g, cx| {
                                if !g.rep_bars.is_empty() {
                                    g.rep_bars.remove(0);
                                }
                                cx.notify();
                            })
                            .ok();
                        }
                    }))
                    .child(
                        div().child(header("Layout")).child(radios(
                            &this,
                            "repeater-layout",
                            &["StackLayout - Vertical", "StackLayout - Horizontal", "UniformGridLayout"],
                            layout,
                            |g, i| g.rep_layout = i,
                        )),
                    )
                    .into_any_element(),
            ),
            cx,
        );

        let feed = self.rep_feed;
        let numbers = ItemsRepeater::new("repeater2", 500, move |i, _, _| {
            let (bg, fg) = if i % 2 == 0 { (chrome_medium, None) } else { (accent, Some(chrome_white)) };
            div()
                .size_full()
                .bg(bg)
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(14.))
                .when_some(fg, |d, fg| d.text_color(fg))
                .child(i.to_string())
                .into_any_element()
        })
        .layout(if feed == 0 {
            RepeaterLayout::UniformGrid { min_item: Some(size(108., 108.)), min_row_spacing: 12., min_column_spacing: 12. }
        } else {
            RepeaterLayout::custom(|available, count, _| activity_feed(available, count, size(80., 108.), 12., 12.))
        })
        .w_full();
        let virtualizing = self.example(
            "repeater-virtual",
            sample(
                include_str!("../samples/ItemsRepeaterVirtualizingScrollableListItems.txt"),
                &[
                    ("Layout", if feed == 0 { "UniformGridLayout2" } else { "MyFeedLayout" }.into()),
                    ("ItemTemplate", "SimpleItemTemplate".into()),
                    (
                        "SampleCodeLayout2",
                        if feed == 0 {
                            "<UniformGridLayout x:Key=\"UniformGridLayout2\" MinItemWidth=\"108\" MinItemHeight=\"108\"\n                       MinRowSpacing=\"12\" MinColumnSpacing=\"12\"/>"
                        } else {
                            "<common:ActivityFeedLayout x:Key=\"MyFeedLayout\" ColumnSpacing=\"12\"\n                              RowSpacing=\"12\" MinItemSize=\"80, 108\"/>"
                        }
                        .into(),
                    ),
                ],
            ),
            ScrollViewer::new("repeater-virtual-scroll").w_full().h(px(400.)).child(div().pr(px(16.)).child(div().mr(px(12.)).child(numbers))),
            None,
            Some(radios(&this, "repeater-feed", &["Uniform grid", "Custom virtualizing layout"], feed, |g, i| g.rep_feed = i).into_any_element()),
            cx,
        );

        let vertical = self.rep_flow_vertical;
        let alignment = [FlowAlignment::Start, FlowAlignment::Center, FlowAlignment::SpaceBetween, FlowAlignment::SpaceEvenly][self.rep_flow_align];
        let [item_spacing, line_spacing] = [0, 1].map(|i| self.rep_flow_spacing[i].read(cx).value().end());
        let flow_repeater = ItemsRepeater::new("FlowRepeater", 500, move |i, _, _| {
            div()
                .size_full()
                .rounded(radius)
                .bg(control_fill)
                .border_1()
                .border_color(control_stroke)
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(14.))
                .child(format!("Item {}", i + 1))
                .into_any_element()
        })
        .item_size(|_, _, _| size(96., 64.))
        .layout(RepeaterLayout::Flow { vertical, min_item_spacing: item_spacing, line_spacing, alignment })
        .cache_length(0.)
        .on_realized({
            let this = this.clone();
            move |n, _, cx| {
                let n = *n;
                this.update(cx, |g, cx| {
                    g.rep_realized = n;
                    cx.notify();
                })
                .ok();
            }
        });
        let flow_viewport = if vertical {
            div().id("FlowScrollViewer").w(px(520.)).h(px(320.)).overflow_x_scroll().restrict_scroll_to_axis().child(flow_repeater.h_full()).into_any_element()
        } else {
            ScrollViewer::new("FlowScrollViewer").w(px(520.)).h(px(320.)).child(flow_repeater.w_full()).into_any_element()
        };
        const ALIGNMENTS: [&str; 4] = ["Start", "Center", "SpaceBetween", "SpaceEvenly"];
        let spacing_slider = |id: &'static str, label: &'static str, i: usize| {
            div().child(header(label)).child(Slider::new(id, &self.rep_flow_spacing[i]).w(px(150.)))
        };
        let flow_sample = self.example(
            "repeater-flow",
            sample(
                include_str!("../samples/FlowLayoutVirtualization.txt"),
                &[
                    ("Orientation", if vertical { "Vertical" } else { "Horizontal" }.into()),
                    ("LineAlignment", ALIGNMENTS[self.rep_flow_align].into()),
                    ("MinItemSpacing", format!("{item_spacing}")),
                    ("LineSpacing", format!("{line_spacing}")),
                ],
            ),
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(body("Scroll through 500 items. ItemsRepeater creates and recycles only the elements needed near the viewport."))
                .child(flow_viewport)
                .child(body(format!("Realized elements: {} of 500", self.rep_realized))),
            None,
            Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(div().child(header("Orientation")).child(radios(
                        &this,
                        "repeater-flow-orientation",
                        &["Horizontal", "Vertical"],
                        vertical as usize,
                        |g, i| g.rep_flow_vertical = i == 1,
                    )))
                    .child(
                        ComboBox::new("FlowLayoutLineAlignment")
                            .header("LineAlignment")
                            .items(["Start", "Center", "Space between", "Space evenly"].map(String::from))
                            .selected_index(Some(self.rep_flow_align))
                            .on_change({
                                let this = this.clone();
                                move |i: &usize, _, cx| {
                                    let i = *i;
                                    this.update(cx, |g, cx| {
                                        g.rep_flow_align = i;
                                        cx.notify();
                                    })
                                    .ok();
                                }
                            }),
                    )
                    .child(spacing_slider("FlowLayoutItemSpacing", "MinItemSpacing", 0))
                    .child(spacing_slider("FlowLayoutLineSpacing", "LineSpacing", 1))
                    .into_any_element(),
            ),
            cx,
        );

        let mixed = ItemsRepeater::new("MixedTypeRepeater", MIXED.len(), move |i, _, _| {
            let cell = div().size_full().p(px(10.)).child(div().size_full().flex().items_center().justify_center());
            match MIXED[i] {
                Ok(n) => cell
                    .child(
                        div()
                            .absolute()
                            .inset(px(10.))
                            .bg(chrome_medium)
                            .flex()
                            .items_center()
                            .justify_center()
                            .p(px(10.))
                            .text_size(px(46.))
                            .line_height(px(56.))
                            .font_weight(FontWeight::LIGHT)
                            .child(n.to_string()),
                    )
                    .relative()
                    .into_any_element(),
                Err(text) => cell
                    .child(
                        div()
                            .absolute()
                            .inset(px(10.))
                            .bg(accent)
                            .flex()
                            .items_center()
                            .justify_center()
                            .p(px(10.))
                            .text_size(px(14.))
                            .line_height(px(14. * LINE_FACTOR))
                            .text_color(chrome_white)
                            .child(div().w_full().child(text)),
                    )
                    .relative()
                    .into_any_element(),
            }
        })
        .layout(RepeaterLayout::UniformGrid { min_item: Some(size(200., 200.)), min_row_spacing: 0., min_column_spacing: 0. })
        .w_full();
        let mixed_sample = self.example(
            "repeater-mixed",
            sample(include_str!("../samples/ItemsrepeaterMixedTypeCollection.txt"), &[]),
            div()
                .w_full()
                .flex()
                .flex_col()
                .child(body("This is an ItemsRepeater that displays both integer and string items. It uses a DataTemplateSelector to choose the correct layout for each of its items."))
                .child(div().mr(px(12.)).child(mixed)),
            None,
            None,
            cx,
        );

        const CATEGORIES: [(&str, [&str; 7]); 4] = [("Fruits", FRUITS), ("Vegetables", VEGETABLES), ("Grains", GRAINS), ("Proteins", PROTEINS)];
        let outer = ItemsRepeater::new("outerRepeater", CATEGORIES.len(), move |i, _, _| {
            let (name, items) = CATEGORIES[i];
            div()
                .flex()
                .flex_col()
                .child(div().p(px(8.)).text_size(px(28.)).line_height(px(36.)).font_weight(FontWeight::SEMIBOLD).child(name))
                .child(
                    ItemsRepeater::new(SharedString::from(format!("innerRepeater-{i}")), items.len(), move |j, _, _| {
                        div()
                            .m(px(10.))
                            .bg(accent)
                            .p(px(10.))
                            .text_size(px(14.))
                            .line_height(px(14. * LINE_FACTOR))
                            .text_color(chrome_white)
                            .child(items[j])
                            .into_any_element()
                    })
                    .layout(RepeaterLayout::Stack { vertical: false, spacing: 0. }),
                )
                .into_any_element()
        })
        .layout(RepeaterLayout::Stack { vertical: true, spacing: 0. });
        let nested = self.example(
            "repeater-nested",
            sample(include_str!("../samples/LayingOutNestedItemsrepeaters.txt"), &[]),
            div().id("repeater-nested-scroll").w_full().overflow_x_scroll().restrict_scroll_to_axis().child(outer),
            None,
            None,
            cx,
        );

        let handle = self.rep_anim_scroll.clone();
        let viewport = handle.bounds();
        let middle = viewport.size.height.as_f32() / 2.;
        let offset = -handle.offset().y.as_f32();
        let chosen = self.rep_color;
        let buttons = div().flex().flex_col().children(COLORS.iter().enumerate().map(|(i, (name, hex))| {
            let center = i as f32 * 32. + 16.;
            let scale = if middle > 0. { 1. - ((middle + offset) - center).abs() * (0.25 / middle) } else { 1. };
            let color: Hsla = rgb(*hex).into();
            let this = this.clone();
            div().w_full().flex().justify_center().child(
                Button::new(SharedString::from(format!("animated-{name}")))
                    .label(*name)
                    .override_part(Some("Normal"), "ContentPresenter", "Background", Override::Color(color))
                    .override_part(Some("Normal"), "ContentPresenter", "Foreground", Override::Color(inverse))
                    .w(px(250. * scale.max(0.)))
                    .h(px(32. * scale.max(0.)))
                    .text_size(px(14. * scale.max(0.)))
                    .on_click(move |_, _, cx| {
                        this.update(cx, |g, cx| {
                            g.rep_color = Some(i);
                            cx.notify();
                        })
                        .ok();
                    }),
            )
        }));
        let animated = self.example(
            "repeater-animated",
            sample(include_str!("../samples/ItemsRepeaterAnimatedScrollingContentDisplay.txt"), &[]),
            div()
                .flex()
                .items_center()
                .child(ScrollViewer::new("Animated_ScrollViewer").track_scroll(&handle).w(px(250.)).h(px(175.)).child(buttons))
                .child(
                    div()
                        .ml(px(10.))
                        .size(px(150.))
                        .border_1()
                        .border_color(base_high)
                        .when_some(chosen, |d, i| d.bg(rgb(COLORS[i].1))),
                ),
            None,
            None,
            cx,
        );

        let filter = self.rep_filter.read(cx).value().to_lowercase();
        let mut shown: Vec<usize> = (0..self.rep_recipes.len())
            .filter(|i| self.rep_recipes[*i].ingredients.iter().any(|ing| ing.to_lowercase().contains(&filter)) || filter.is_empty())
            .collect();
        shown.sort_by_key(|i| self.rep_recipes[*i].ingredients.len());
        if self.rep_desc {
            // OrderByDescending is stable too
            shown.sort_by_key(|i| std::cmp::Reverse(self.rep_recipes[*i].ingredients.len()));
        }
        let cards: std::rc::Rc<Vec<Card>> =
            std::rc::Rc::new(shown.iter().map(|i| {
                let r = &self.rep_recipes[*i];
                (r.num, r.color, r.ingredients.clone(), recipe_height(r))
            }).collect());
        let heights = cards.clone();
        let recipes = ItemsRepeater::new("VariedImageSizeRepeater", cards.len(), move |i, _, _| {
            let (num, color, ingredients, _) = &cards[i];
            div()
                .m(px(5.))
                .bg(base_low)
                .flex()
                .flex_col()
                .child(
                    div()
                        .h(px(75.))
                        .m(px(8.))
                        .bg(rgb(*color))
                        .opacity(0.8)
                        .p(px(12.))
                        .flex()
                        .justify_center()
                        .text_size(px(35.))
                        .line_height(px(35. * LINE_FACTOR))
                        .text_color(alt_high)
                        .child(num.to_string()),
                )
                .child(
                    div()
                        .mx(px(15.))
                        .mr(px(10.))
                        .text_size(px(28.))
                        .line_height(px(28. * LINE_FACTOR))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("Recipe {num}")),
                )
                .child(
                    div()
                        .mx(px(15.))
                        .mb(px(15.))
                        .text_size(px(14.))
                        .line_height(px(14. * LINE_FACTOR))
                        .child(div().h(px(14. * LINE_FACTOR)))
                        .children(ingredients.iter().map(|ing| div().child(*ing))),
                )
                .into_any_element()
        })
        .item_size(move |i, _, _| size(200., heights[i].3))
        .layout(RepeaterLayout::custom(|available, count, size_of| varied_columns(available, count, 200., size_of)))
        .w_full();
        let sort_button = |id: &'static str, label: &'static str, desc: bool| {
            let this = this.clone();
            Button::new(id).label(label).on_click(move |_, _, cx| {
                this.update(cx, |g, cx| {
                    g.rep_desc = desc;
                    cx.notify();
                })
                .ok();
            })
        };
        let heavy = self.example(
            "repeater-heavy",
            sample(include_str!("../samples/ItemsRepeaterVirtualizedContentHeavyLayout.txt"), &[]),
            div()
                .w_full()
                .h(px(600.))
                .flex()
                .child(div().flex_1().h_full().child(ScrollViewer::new("tracker").size_full().child(recipes)))
                .child(
                    div()
                        .flex_1()
                        .ml(px(10.))
                        .flex()
                        .flex_col()
                        .items_start()
                        .child(TextBox::new(&self.rep_filter).header("Filter by ingredient...").w(px(200.)).mb(px(20.)))
                        .child(body("Sort by number of ingredients").mb(px(10.)))
                        .child(sort_button("recipes-asc", "Least to most", false).mb(px(5.)))
                        .child(sort_button("recipes-desc", "Most to least", true)),
                ),
            None,
            None,
            cx,
        );
        vec![basic, virtualizing, flow_sample, mixed_sample, nested, animated, heavy]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_feed_alternates_the_wide_item() {
        let a = activity_feed(size(500., 0.), 7, size(80., 108.), 12., 12.);
        assert_eq!(a.rects[2].size.width, 244.);
        assert_eq!(a.rects[3].size.width, 244.);
        assert_eq!(a.rects[4].origin.x, 256.);
        assert_eq!(a.rects[6].size.width, 0.);
        assert_eq!(a.extent.height, 228.);
    }

    #[test]
    fn varied_columns_fill_the_shortest_column() {
        let heights = [100., 50., 30., 40.];
        let a = varied_columns(size(400., 0.), 4, 200., &mut |i| size(200., heights[i]));
        assert_eq!(a.rects[2].origin, gpui_kit::point(200., 50.));
        assert_eq!(a.rects[3].origin, gpui_kit::point(200., 80.));
    }
}
