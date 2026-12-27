use gpui_kit::{AnyElement, AppContext as _, Context, Entity, IntoElement, ParentElement as _, SharedString, Styled as _, Window, px, rgb};
use gpui_kit_winui::{
    Button, ComboBox, InfoBadge, InfoBadgeStyle, NavItem, NavigationView, NumberBox, NumberBoxChanged, NumberBoxState, PaneDisplayMode,
    ToggleSwitch,
};

use crate::{Gallery, sample};
use gpui_kit_winui::zoom::div;

const STYLES: [(&str, InfoBadgeStyle); 4] = [
    ("Attention", InfoBadgeStyle::Attention),
    ("Informational", InfoBadgeStyle::Informational),
    ("Success", InfoBadgeStyle::Success),
    ("Critical", InfoBadgeStyle::Critical),
];

/// The sample's Display Mode choices.
const NAV_MODES: [(&str, PaneDisplayMode); 3] =
    [("LeftExpanded", PaneDisplayMode::Left), ("LeftCompact", PaneDisplayMode::LeftCompact), ("Top", PaneDisplayMode::Top)];

/// State the page's samples keep between frames.
pub(crate) struct State {
    style: usize,
    /// The NavigationView sample: badge shown, display mode, selection and pane.
    badge_on: bool,
    nav_mode: usize,
    nav_selected: SharedString,
    nav_open: bool,
    value: Entity<NumberBoxState>,
}

impl State {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Gallery>) -> Self {
        let value = cx.new(|cx| NumberBoxState::new(window, cx).range(-1., f64::INFINITY).with_value(1., window, cx));
        cx.subscribe(&value, |_, _, _: &NumberBoxChanged, cx| cx.notify()).detach();
        Self { style: 0, value, badge_on: true, nav_mode: 0, nav_selected: "Home".into(), nav_open: true }
    }
}

impl Gallery {
    pub(crate) fn info_badge_samples(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let set = |f: fn(&mut State, usize)| {
            let this = this.clone();
            move |v: usize, cx: &mut gpui_kit::App| {
                this.update(cx, |g, cx| {
                    f(&mut g.info_badge, v);
                    cx.notify();
                })
                .ok();
            }
        };
        let s = &self.info_badge;
        let mode = NAV_MODES[s.nav_mode].1;
        let open = set(|s, v| s.nav_open = v == 1);
        let pick = {
            let this = this.clone();
            move |id: &SharedString, _: &mut gpui_kit::Window, cx: &mut gpui_kit::App| {
                let id = id.clone();
                this.update(cx, |g, cx| {
                    g.info_badge.nav_selected = id;
                    cx.notify();
                })
                .ok();
            }
        };
        let nav = NavigationView::new("nvSample1")
            .pane_display_mode(mode)
            .pane_toggle(true)
            .pane_open(s.nav_open)
            .on_pane_change(move |o, _, cx| open(*o as usize, cx))
            .selected(Some(s.nav_selected.clone()))
            .on_select(pick)
            .menu_items([
                NavItem::item("Home", "Home").icon("\u{e80f}"),
                NavItem::item("Account", "Account").icon("\u{e77b}"),
                NavItem::item("InboxPage", "Inbox")
                    .icon("\u{e715}")
                    .info_badge(InfoBadge::new().value(5).opacity(if s.badge_on { 1. } else { 0. })),
            ]);
        let mode_combo = set(|s, v| s.nav_mode = v);
        let badge_toggle = set(|s, v| s.badge_on = v == 1);
        let embedded = self.example(
            "info-badge-navigation-view",
            sample(include_str!("../../samples/InfoBadgeEmbeddedNavigationView.txt"), &[]),
            div().w_full().h(px(300.)).child(nav),
            None,
            Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .w(px(160.))
                    .child(
                        ToggleSwitch::new("ToggleInfoBadgeOpacity")
                            .header("InfoBadge Opacity")
                            .checked(s.badge_on)
                            .on_click(move |on: &bool, _, cx| badge_toggle(*on as usize, cx)),
                    )
                    .child(
                        ComboBox::new("NavigationViewDisplayMode")
                            .header("Display Mode")
                            .items(NAV_MODES.map(|(name, _)| name))
                            .selected_index(Some(s.nav_mode))
                            .on_change(move |i: &usize, _, cx| mode_combo(*i, cx)),
                    )
                    .into_any_element(),
            ),
            cx,
        );

        let style = self.info_badge.style;
        let (name, kind) = STYLES[style];
        let styles = self.example(
            "info-badge-styles",
            sample(
                include_str!("../../samples/InfoBadgeDifferentStyles.txt"),
                &[("Style", name.to_string())],
            ),
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_center()
                .gap(px(20.))
                .child(InfoBadge::new().kind(kind).icon(kind.icon_glyph().unwrap_or("")))
                .child(InfoBadge::new().kind(kind).value(10))
                .child(InfoBadge::new().kind(kind)),
            None,
            Some(
                ComboBox::new("InfoBadgeStyleComboBox")
                    .header("Styles")
                    .items(STYLES.map(|(name, _)| name))
                    .selected_index(Some(style))
                    .on_change({
                        let this = this.clone();
                        move |i: &usize, _, cx| {
                            let i = *i;
                            this.update(cx, |g, cx| {
                                g.info_badge.style = i;
                                cx.notify();
                            })
                            .ok();
                        }
                    })
                    .w(px(160.))
                    .into_any_element(),
            ),
            cx,
        );

        let value = self.info_badge.value.read(cx).value();
        let value = if value.is_nan() { -1 } else { value as i32 };
        let dynamic = self.example(
            "info-badge-dynamic-value",
            sample(include_str!("../../samples/InfoBadgeDynamicValue.txt"), &[]),
            div().w_full().flex().justify_center().child(InfoBadge::new().value(value)),
            None,
            Some(
                NumberBox::new("info-badge-value", &self.info_badge.value)
                    .header("InfoBadge Value")
                    .inline_spin_buttons()
                    .w(px(160.))
                    .into_any_element(),
            ),
            cx,
        );

        let placed = self.example(
            "info-badge-placed",
            sample(include_str!("../../samples/InfoBadgePlacedInsideButton.txt"), &[]),
            // the badge sits in the button's top right corner, over its content Grid
            div()
                .relative()
                .w(px(200.))
                .h(px(60.))
                .mx_auto()
                .child(
                    Button::new("info-badge-placed-button")
                        .icon("\u{e895}")
                        .tooltip("Refresh required")
                        .w(px(200.))
                        .h(px(60.))
                        .p(px(0.)),
                )
                .child(InfoBadge::new().background(rgb(0xc42b1c)).icon("\u{f13c}").absolute().top_0().right_0()),
            None,
            None,
            cx,
        );
        vec![embedded, styles, placed, dynamic]
    }
}
