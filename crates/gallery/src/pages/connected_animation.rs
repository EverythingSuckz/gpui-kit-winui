//! WinUI Gallery's Connected Animation page.
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, Context, Corners, Entity, FontWeight, Hsla, Pixels, RenderImage, ScrollHandle, SharedString, WeakEntity,
    Window, canvas, point, px, rgb, size,
};
use gpui_kit_winui::tokens::{AccentShade, ThemeVariant, WinUiTheme, keys};
use gpui_kit_winui::{
    ActiveWinUiTheme as _, Button, ChildrenTransitions, ConnectedAnimation, ConnectedAnimationConfiguration, ConnectedAnimations,
    ConnectedElement, EntranceThemeTransition, FontIcon, Frame, FrameState, GridView, ItemsRepeater, ListView, NavigationTransition, RadioButton,
    RepeaterLayout, ScrollViewer, SelectionMode,
};

use super::page_transition::{SamplePage, content_panel, sample_page_1, sample_page_2};
use crate::{Gallery, body, home_acrylic, landscape, sample};
use gpui_kit_winui::zoom::{self, div};

/// The dummy texts of CustomDataObject. Its views and likes are random, these are fixed.
const DESCRIPTIONS: [&str; 8] = [
    "Lorem ipsum dolor sit amet, consectetur adipiscing elit. Integer id facilisis lectus. Cras nec convallis ante, quis pulvinar tellus. Integer dictum accumsan pulvinar. Pellentesque eget enim sodales sapien vestibulum consequat.",
    "Nullam eget mattis metus. Donec pharetra, tellus in mattis tincidunt, magna ipsum gravida nibh, vitae lobortis ante odio vel quam.",
    "Quisque accumsan pretium ligula in faucibus. Mauris sollicitudin augue vitae lorem cursus condimentum quis ac mauris. Pellentesque quis turpis non nunc pretium sagittis. Nulla facilisi. Maecenas eu lectus ante. Proin eleifend vel lectus non tincidunt. Fusce condimentum luctus nisi, in elementum ante tincidunt nec.",
    "Aenean in nisl at elit venenatis blandit ut vitae lectus. Praesent in sollicitudin nunc. Pellentesque justo augue, pretium at sem lacinia, scelerisque semper erat. Ut cursus tortor at metus lacinia dapibus.",
    "Ut consequat magna luctus justo egestas vehicula. Integer pharetra risus libero, et posuere justo mattis et.",
    "Proin malesuada, libero vitae aliquam venenatis, diam est faucibus felis, vitae efficitur erat nunc non mauris. Suspendisse at sodales erat.",
    "Aenean vulputate, turpis non tincidunt ornare, metus est sagittis erat, id lobortis orci odio eget quam. Suspendisse ex purus, lobortis quis suscipit a, volutpat vitae turpis.",
    "Duis facilisis, quam ut laoreet commodo, elit ex aliquet massa, non varius tellus lectus et nunc. Donec vitae risus ut ante pretium semper. Phasellus consectetur volutpat orci, eu dapibus turpis. Fusce varius sapien eu mattis pharetra.",
];
const VIEWS: [u32; 13] = [188, 805, 905, 621, 697, 342, 518, 276, 960, 433, 151, 784, 609];
const LIKES: [u32; 13] = [14, 37, 19, 84, 67, 52, 28, 91, 45, 73, 11, 60, 33];
/// The pictures' proportions, width by height.
const ASPECTS: [f32; 13] = [
    400. / 268.,
    400. / 268.,
    400. / 268.,
    400. / 268.,
    400. / 268.,
    400. / 268.,
    400. / 268.,
    400. / 268.,
    1.,
    1024. / 400.,
    133. / 266.,
    1.,
    400. / 130.,
];

const CONFIGURATIONS: [(&str, ConnectedAnimationConfiguration); 4] = [
    // without a configuration WinUI plays Gravity
    ("Default", ConnectedAnimationConfiguration::Gravity),
    ("Gravity", ConnectedAnimationConfiguration::Gravity),
    ("Direct", ConnectedAnimationConfiguration::Direct),
    ("Basic", ConnectedAnimationConfiguration::Basic),
];

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Collection,
    Detail(usize),
}

/// State the page's samples keep between frames.
pub(crate) struct State {
    list: Entity<ConnectedAnimations>,
    list_frame: Entity<FrameState<Page>>,
    list_scroll: ScrollHandle,
    cards: Entity<ConnectedAnimations>,
    selected: Vec<usize>,
    detail: Option<usize>,
    // the detail card is on its way back, only the smoke is left
    closing: bool,
    simple: Entity<ConnectedAnimations>,
    simple_frame: Entity<FrameState<SamplePage>>,
    configuration: usize,
    repeater: Entity<ConnectedAnimations>,
    repeater_frame: Entity<FrameState<Page>>,
    repeater_scroll: ScrollHandle,
}

impl State {
    pub(crate) fn new(cx: &mut Context<Gallery>) -> Self {
        Self {
            list: cx.new(|_| ConnectedAnimations::new()),
            list_frame: cx.new(|_| FrameState::new(Page::Collection)),
            list_scroll: ScrollHandle::new(),
            cards: cx.new(|_| ConnectedAnimations::new()),
            selected: Vec::new(),
            detail: None,
            closing: false,
            simple: cx.new(|_| ConnectedAnimations::new()),
            simple_frame: cx.new(|_| FrameState::new(SamplePage::One)),
            configuration: 0,
            repeater: cx.new(|_| ConnectedAnimations::new()),
            repeater_frame: cx.new(|_| FrameState::new(Page::Collection)),
            repeater_scroll: ScrollHandle::new(),
        }
    }
}

/// An item's picture, filling its box (UniformToFill).
fn picture(index: usize, corners: Corners<Pixels>) -> impl IntoElement {
    let prepaint = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
        (zoom::place(bounds).0, landscape(index + 1).use_render_image(window, cx))
    };
    let paint = move |_: Bounds<Pixels>, (bounds, data): (Bounds<Pixels>, Option<Arc<RenderImage>>), window: &mut Window, _: &mut App| {
        let Some(data) = data else { return };
        let (w, h) = (bounds.size.width, bounds.size.height);
        let filled = size(w.max(h * ASPECTS[index]), h.max(w / ASPECTS[index]));
        let whole = Bounds::new(bounds.center() - point(filled.width / 2., filled.height / 2.), filled);
        // fails only if the atlas can't take the image
        let _ = window.paint_image(bounds, whole, corners, data, 0, false);
    };
    canvas(prepaint, paint).size_full()
}

/// How the collections draw a card, which must outlive their page.
#[derive(Clone, Copy)]
struct CardColors {
    text: Hsla,
    secondary: Hsla,
    stroke: Hsla,
    panel: Hsla,
    button: Hsla,
    button_stroke: Hsla,
    // what the caption is on without acrylic
    solid: Hsla,
    variant: ThemeVariant,
    dark: bool,
}

impl CardColors {
    fn new(t: &WinUiTheme) -> Self {
        Self {
            text: t.color(keys::TEXT_FILL_COLOR_PRIMARY_BRUSH),
            secondary: t.color(keys::TEXT_FILL_COLOR_SECONDARY_BRUSH),
            stroke: t.color(keys::CARD_STROKE_COLOR_DEFAULT_BRUSH),
            panel: t.color(keys::CARD_BACKGROUND_FILL_COLOR_DEFAULT_BRUSH),
            button: t.color(keys::CONTROL_FILL_COLOR_DEFAULT_BRUSH),
            button_stroke: t.color(keys::CONTROL_STROKE_COLOR_DEFAULT),
            solid: t.color(keys::SOLID_BACKGROUND_FILL_COLOR_BASE_BRUSH),
            variant: t.variant,
            dark: t.is_dark(),
        }
    }
}

thread_local! {
    /// The captions' acrylic, by picture and whether it is dark.
    static CAPTIONS: RefCell<HashMap<(usize, bool), Arc<RenderImage>>> = RefCell::default();
}

/// The acrylic strip at the bottom of a card, with its title.
fn caption(index: usize, scale: f32, colors: CardColors) -> impl IntoElement {
    let corners = Corners { bottom_left: px(4. * scale), bottom_right: px(4. * scale), ..Default::default() };
    let made = move |window: &mut Window, cx: &mut App| {
        if colors.variant == ThemeVariant::HighContrast {
            return None;
        }
        let key = (index, colors.dark);
        CAPTIONS.with_borrow(|made| made.get(&key).cloned()).or_else(|| {
            let photo = landscape(index + 1).use_render_image(window, cx)?;
            let made = home_acrylic::caption(&photo, (150., 110.), 24., colors.dark)?;
            CAPTIONS.with_borrow_mut(|all| all.insert(key, made.clone()));
            Some(made)
        })
    };
    let prepaint = move |bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App| (zoom::place(bounds).0, made(window, cx));
    let paint = move |_: Bounds<Pixels>, (bounds, strip): (Bounds<Pixels>, Option<Arc<RenderImage>>), window: &mut Window, _: &mut App| match strip {
        Some(strip) => {
            let _ = window.paint_image(bounds, bounds, corners, strip, 0, false);
        }
        None => window.paint_quad(gpui_kit::fill(bounds, colors.solid).corner_radii(corners)),
    };
    div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(px(24. * scale))
        .child(canvas(prepaint, paint).absolute().inset_0())
        .child(
            div()
                .relative()
                .px(px(8. * scale))
                .py(px(4. * scale))
                .text_size(px(12. * scale))
                .line_height(px(16. * scale))
                .text_color(colors.text)
                .child(format!("Item {}", index + 1)),
        )
}

/// A picture with its caption, as CardPage and ItemsRepeaterCollectionPage have it.
fn card(index: usize, scale: f32, colors: CardColors) -> AnyElement {
    div().relative().size_full().child(picture(index, Corners::all(px(4. * scale)))).child(caption(index, scale, colors)).into_any_element()
}

/// CardPage's destinationElement. In flight it has the likeness of its button.
fn detail_card(index: usize, scale: f32, colors: CardColors, close: Option<AnyElement>) -> AnyElement {
    let u = |v: f32| px(v * scale);
    let close = close.unwrap_or_else(|| {
        div()
            .size(u(36.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(u(4.))
            .bg(colors.button)
            .border_1()
            .border_color(colors.button_stroke)
            .text_color(colors.text)
            .child(FontIcon::new("\u{e711}").font_size(u(14.)))
            .into_any_element()
    });
    let top = Corners { top_left: u(7.), top_right: u(7.), ..Default::default() };
    div()
        .size_full()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(u(8.))
        .border_1()
        .border_color(colors.stroke)
        .child(div().relative().flex_1().min_h_0().child(picture(index, top)).child(div().absolute().top(u(8.)).right(u(8.)).child(close)))
        .child(
            div()
                .flex_none()
                .px(u(16.))
                .py(u(12.))
                .rounded_b(u(7.))
                .bg(colors.panel)
                .child(
                    div()
                        .text_size(u(20.))
                        .line_height(u(28.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.text)
                        .child(format!("Item {}", index + 1)),
                )
                .child(
                    div()
                        .mt(u(4.))
                        .text_size(u(14.))
                        .line_height(u(20.))
                        .text_color(colors.secondary)
                        .line_clamp(3)
                        .text_ellipsis()
                        .child(DESCRIPTIONS[index % DESCRIPTIONS.len()]),
                ),
        )
        .into_any_element()
}

/// "Views: 188", with `text` the size and line height.
fn count(label: &'static str, value: u32, text: (f32, f32), bold: FontWeight) -> gpui_kit_winui::zoom::Div {
    div()
        .flex()
        .text_size(px(text.0))
        .line_height(px(text.1))
        .child(div().font_weight(FontWeight::BOLD).child(label))
        .child(div().ml(px(5.)).font_weight(bold).child(value.to_string()))
}

/// DetailedInfoPage's coordinatedPanel.
fn coordinated_panel(index: usize, scale: f32) -> gpui_kit_winui::zoom::Div {
    let text = (20. * scale, 28. * scale);
    div()
        .child(
            div()
                .mb(px(10. * scale))
                .text_size(px(34. * scale))
                .line_height(px(40. * scale))
                .font_weight(FontWeight::LIGHT)
                .whitespace_nowrap()
                .child(format!("Item {}", index + 1)),
        )
        .child(count("Views:", VIEWS[index], text, FontWeight::SEMIBOLD))
        .child(count("Likes:", LIKES[index], text, FontWeight::SEMIBOLD))
}

/// What a frame of collection and detail pages needs to move between them.
#[derive(Clone)]
struct Route {
    service: Entity<ConnectedAnimations>,
    frame: Entity<FrameState<Page>>,
    // the element ids of the collection's pictures
    source: &'static str,
}

impl Route {
    fn open(&self, index: usize, window: &mut Window, cx: &mut App) {
        self.service.update(cx, |s, _| s.prepare("ForwardConnectedAnimation", (self.source, index)));
        self.frame.update(cx, |f, cx| f.navigate(Page::Detail(index), NavigationTransition::Suppress, cx));
        self.service.update(cx, |s, cx| {
            let animation = ConnectedAnimation::default().coordinated(["coordinatedPanel"]);
            s.start("ForwardConnectedAnimation", "detailedImage", animation, window, cx);
        });
    }

    fn back(&self, index: usize, window: &mut Window, cx: &mut App) {
        self.service.update(cx, |s, _| s.prepare("BackConnectedAnimation", "detailedImage"));
        self.frame.update(cx, |f, cx| f.go_back(cx));
        self.service.update(cx, |s, cx| {
            let animation = ConnectedAnimation::new(ConnectedAnimationConfiguration::Direct);
            s.start("BackConnectedAnimation", (self.source, index), animation, window, cx);
        });
    }

    fn picture(&self, index: usize, corners: f32) -> ConnectedElement {
        ConnectedElement::new((self.source, index), &self.service, move |_, _, _, _| picture(index, Corners::all(px(corners))))
            .child(picture(index, Corners::all(px(corners))))
    }

    /// DetailedInfoPage.xaml. On a phone its picture leaves room for the text.
    fn detail(&self, index: usize, narrow: bool) -> AnyElement {
        let route = self.clone();
        let most = if narrow { (150., 150.) } else { (640., 400.) };
        let height = f32::min(most.1, most.0 / ASPECTS[index]);
        let image = ConnectedElement::new("detailedImage", &self.service, move |_, _, _, _| picture(index, Corners::default()))
            // cropped where it would push the text out of the card
            .min_w(px(100.))
            .w(px(height * ASPECTS[index]))
            .h(px(height))
            .child(picture(index, Corners::default()));
        let panel = ConnectedElement::new("coordinatedPanel", &self.service, move |_, scale, _, _| coordinated_panel(index, scale))
            .flex_none()
            .mx(px(20.))
            .child(coordinated_panel(index, 1.));
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .child(Button::new("GoBackButton").label("Go Back").on_click(move |_, window, cx| route.back(index, window, cx))),
            )
            .child(div().pt(px(52.)).px(px(20.)).pb(px(20.)).flex().items_start().child(image).child(panel))
            .child(
                div()
                    .m(px(10.))
                    .text_size(px(20.))
                    .line_height(px(28.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(DESCRIPTIONS[index % DESCRIPTIONS.len()]),
            )
            .into_any_element()
    }
}

fn update(this: &WeakEntity<Gallery>, cx: &mut App, change: impl FnOnce(&mut State)) {
    this.update(cx, |g, cx| {
        change(&mut g.connected_animation);
        cx.notify();
    })
    .ok();
}

impl Gallery {
    pub(crate) fn connected_animation_samples(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![self.connected_list(cx), self.connected_cards(cx), self.connected_simple(cx), self.connected_repeater(cx)]
    }

    fn connected_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.connected_animation;
        let narrow = self.narrow;
        let route = Route { service: state.list.clone(), frame: state.list_frame.clone(), source: "list-picture" };
        let scroll = state.list_scroll.clone();
        let frame = Frame::new("CollectionContentFrame", &state.list_frame, move |page, _, _, _| match *page {
            Page::Detail(index) => route.detail(index, narrow),
            Page::Collection => {
                let caption = (12., 16.);
                let width = if narrow { 100. } else { 150. };
                let rows = (0..8).map(|index| {
                    let picture = route.picture(index, 0.).flex_none().w(px(width)).h(px(width / 1.5));
                    let text = div()
                        .ml(px(12.))
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .mb(px(6.))
                                .text_size(px(20.))
                                .line_height(px(28.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(format!("Item {}", index + 1)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .child(count("Views:", VIEWS[index], caption, FontWeight::NORMAL))
                                .child(count("Likes:", LIKES[index], caption, FontWeight::NORMAL).ml(px(8.))),
                        )
                        .child(
                            div()
                                .mt(px(8.))
                                .max_w(px(500.))
                                .italic()
                                .text_size(px(14.))
                                .line_height(px(20.))
                                .line_clamp(2)
                                .text_ellipsis()
                                .child(DESCRIPTIONS[index]),
                        );
                    div().w_full().flex().items_start().py(px(12.)).child(picture).child(text)
                });
                let route = route.clone();
                ListView::new("collection")
                    .size_full()
                    .selection_mode(SelectionMode::None)
                    .track_scroll(&scroll)
                    .items(rows)
                    .on_item_click(move |index, window, cx| route.open(index, window, cx))
                    .into_any_element()
            }
        })
        .h(px(750.));
        self.example(
            "connected-list",
            sample(include_str!("../../samples/ConnectedAnimationListPage.txt"), &[]),
            frame,
            None,
            None,
            cx,
        )
    }

    fn connected_cards(&self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let state = &self.connected_animation;
        let colors = CardColors::new(cx.winui());
        let smoke = cx.winui().color(keys::SMOKE_FILL_COLOR_DEFAULT_BRUSH);
        let service = &state.cards;
        let items = (0..13).map(|index| {
            ConnectedElement::new(("card", index), service, move |_, scale, _, _| card(index, scale, colors))
                .w(px(150.))
                .h(px(110.))
                .child(card(index, 1., colors))
        });
        let (select, open) = (this.clone(), (this.clone(), service.clone()));
        let grid = GridView::new("card-collection")
            .w_full()
            .max_w(px(1400.))
            .max_h(px(700.))
            .item_margin([4.; 4])
            .items(items)
            .selected(state.selected.clone())
            .on_selection_change(move |selected, _, cx| {
                let selected = selected.to_vec();
                update(&select, cx, |s| s.selected = selected);
            })
            .on_item_click(move |index, window, cx| {
                let (this, service) = &open;
                service.update(cx, |s, cx| {
                    s.prepare("forwardAnimation", ("card", index));
                    s.start("forwardAnimation", "destinationElement", ConnectedAnimation::default(), window, cx);
                });
                update(this, cx, |s| (s.detail, s.closing) = (Some(index), false));
            });
        let detail = state.detail.map(|index| {
            let (this, service) = (this.clone(), service.clone());
            let back = service.clone();
            let close = Button::new("connected-close")
                .icon("\u{e711}")
                .accessibility_label("Close")
                .tooltip("Close")
                .size(px(36.))
                .on_click(move |_, window, cx| {
                    let done = this.clone();
                    // the smoke stays until the card is back
                    let animation = ConnectedAnimation::new(ConnectedAnimationConfiguration::Direct)
                        .on_completed(move |_, cx| update(&done, cx, |s| (s.detail, s.closing) = (None, false)));
                    update(&this, cx, |s| s.closing = true);
                    back.update(cx, |s, cx| {
                        s.prepare("backwardsAnimation", "destinationElement");
                        s.start("backwardsAnimation", ("card", index), animation, window, cx);
                    });
                });
            div().absolute().inset_0().occlude().bg(smoke).flex().items_center().justify_center().when(!state.closing, |d| {
                d.child(
                    ConnectedElement::new("destinationElement", &service, move |_, scale, _, _| detail_card(index, scale, colors, None))
                        .flex_none()
                        .w(px(400.))
                        .max_w_full()
                        .h(px(320.))
                        .child(detail_card(index, 1., colors, Some(close.into_any_element()))),
                )
            })
        });
        let tall = if state.detail.is_some() { 320. } else { 300. };
        self.example(
            "connected-cards",
            sample(include_str!("../../samples/ConnectedAnimationElementsSame.txt"), &[]),
            div().relative().w_full().min_h(px(tall)).child(grid).children(detail),
            None,
            None,
            cx,
        )
    }

    fn connected_simple(&self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        let state = &self.connected_animation;
        let accent: Hsla = rgb(cx.winui().accent.shade(AccentShade::Base)).into();
        let service = state.simple.clone();
        let frame = Frame::new("SimpleFrame", &state.simple_frame, move |page, _, _, _| {
            let square = move || div().size_full().bg(accent);
            let block = |id: &'static str| {
                ConnectedElement::new(id, &service, move |_, _, _, _| square()).size_full().child(square()).into_any_element()
            };
            match page {
                SamplePage::One => sample_page_1(1., block("SourceElement")),
                SamplePage::Two => {
                    let panel = ChildrenTransitions::new("ContentPanel")
                        .entrance(EntranceThemeTransition::default())
                        .child("content", content_panel(1.));
                    sample_page_2(1., block("DestinationElement"), panel.into_any_element())
                }
            }
        })
        .h(px(500.));
        let (service, simple_frame) = (state.simple.clone(), state.simple_frame.clone());
        let (chosen, configuration) = (state.configuration, CONFIGURATIONS[state.configuration].1);
        let navigate = Button::new("NavigateButton").label("Navigate").on_click(move |_, window, cx| {
            let (from, to, next) = match simple_frame.read(cx).page() {
                SamplePage::One => ("SourceElement", "DestinationElement", SamplePage::Two),
                SamplePage::Two => ("DestinationElement", "SourceElement", SamplePage::One),
            };
            service.update(cx, |s, _| s.prepare("ForwardConnectedAnimation", from));
            simple_frame.update(cx, |f, cx| f.navigate(next, NavigationTransition::Suppress, cx));
            service.update(cx, |s, cx| s.start("ForwardConnectedAnimation", to, ConnectedAnimation::new(configuration), window, cx));
        });
        let radios = CONFIGURATIONS.iter().enumerate().map(|(i, (label, _))| {
            let this = this.clone();
            RadioButton::new(SharedString::from(format!("connected-configuration-{i}")))
                .label(*label)
                .checked(chosen == i)
                .on_click(move |_, cx| update(&this, cx, |s| s.configuration = i))
        });
        let options = div()
            .flex()
            .flex_col()
            .child(navigate)
            .child(body("Configurations").line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).my(px(6.)))
            .child(div().flex().flex_col().items_start().gap(px(8.)).children(radios));
        self.example(
            "connected-simple",
            sample(include_str!("../../samples/SimpleConnectedAnimation.txt"), &[("Configuration", format!("{configuration:?}"))]),
            frame,
            None,
            Some(options.into_any_element()),
            cx,
        )
    }

    fn connected_repeater(&self, cx: &mut Context<Self>) -> AnyElement {
        let state = &self.connected_animation;
        let narrow = self.narrow;
        let colors = CardColors::new(cx.winui());
        let route = Route { service: state.repeater.clone(), frame: state.repeater_frame.clone(), source: "repeater-picture" };
        let scroll = state.repeater_scroll.clone();
        let frame = Frame::new("ItemsRepeaterFrame", &state.repeater_frame, move |page, _, _, _| match *page {
            Page::Detail(index) => route.detail(index, narrow),
            Page::Collection => {
                let route = route.clone();
                let repeater = ItemsRepeater::new("repeater", 13, move |index, _, _| {
                    let open = route.clone();
                    div()
                        .id(("repeater-item", index))
                        .relative()
                        .size_full()
                        .child(route.picture(index, 4.).size_full())
                        .child(caption(index, 1., colors))
                        .on_click(move |_, window, cx| open.open(index, window, cx))
                        .into_any_element()
                })
                .layout(RepeaterLayout::UniformGrid { min_item: Some(size(150., 120.)), min_row_spacing: 8., min_column_spacing: 8. })
                .w_full();
                ScrollViewer::new("repeater-scroll").size_full().track_scroll(&scroll).child(repeater).into_any_element()
            }
        })
        .h(px(400.));
        let note = body(
            "Unlike ListView and GridView, ItemsRepeater does not have built-in ConnectedAnimation methods. Use ConnectedAnimationService.PrepareToAnimate() directly, and manually find the target element in the visual tree. Click an item to navigate with a connected animation.",
        );
        self.example(
            "connected-repeater",
            sample(include_str!("../../samples/ConnectedAnimationItemsrepeater.txt"), &[]),
            div().w_full().child(note.mb(px(12.))).child(frame),
            None,
            None,
            cx,
        )
    }
}
