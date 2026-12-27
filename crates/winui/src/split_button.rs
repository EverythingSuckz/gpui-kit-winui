use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::base::{self, Disableable};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ElementId, InteractiveElement as _, IntoElement, ParentElement, Pixels, Refineable as _,
    RenderOnce, SharedString, StatefulInteractiveElement as _, StyleRefinement, Styled, Window, px,
};

use crate::templates::{CONTROL, Look, Override, Overrides, Template, styles};
use crate::tokens::{Stroke, keys};
use crate::visual::{VisualState, track_pointer};
use crate::zoom::{Div, div, inside};

type ClickHandler = Rc<dyn Fn(&mut Window, &mut App)>;
type ToggleHandler = Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// A WinUI 3 split button: a primary action, and a chevron that opens a
/// flyout of related ones. `SplitButtonStyle` for the look.
#[derive(IntoElement)]
pub struct SplitButton {
    id: ElementId,
    flyout: Option<crate::AnyFlyout>,
    disabled: bool,
    on_click: Option<ClickHandler>,
    accessibility_label: Option<SharedString>,
    overrides: Overrides,
    children: Vec<AnyElement>,
    style: StyleRefinement,
}

impl SplitButton {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            flyout: None,
            disabled: false,
            on_click: None,
            accessibility_label: None,
            overrides: Overrides::default(),
            children: Vec::new(),
            style: StyleRefinement::default(),
        }
    }

    /// What the chevron opens: a [`crate::MenuFlyout`] or [`crate::Flyout`].
    pub fn flyout(mut self, flyout: impl Into<crate::AnyFlyout>) -> Self {
        self.flyout = Some(flyout.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// The primary part's click.
    pub fn on_click(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn accessibility_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessibility_label = Some(label.into());
        self
    }

    /// Overrides one property of a template part (`PrimaryBackgroundGrid`,
    /// `SecondaryButtonBorder`, ...) or, with [`CONTROL`], of the control:
    /// `Padding`, say.
    pub fn override_part(mut self, state: Option<&str>, part: &str, prop: &str, value: Override) -> Self {
        self.overrides.set(state, part.to_string(), prop.to_string(), value);
        self
    }
}

/// A WinUI 3 toggle split button: a split button whose primary part stays
/// checked, like a [`crate::ToggleButton`].
#[derive(IntoElement)]
pub struct ToggleSplitButton {
    inner: SplitButton,
    checked: bool,
    on_change: Option<ToggleHandler>,
}

impl ToggleSplitButton {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self { inner: SplitButton::new(id), checked: false, on_change: None }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// Called with the new checked value when the primary part is clicked.
    pub fn on_click(mut self, handler: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }

    pub fn flyout(mut self, flyout: impl Into<crate::AnyFlyout>) -> Self {
        self.inner = self.inner.flyout(flyout);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.inner.disabled = disabled;
        self
    }

    pub fn accessibility_label(mut self, label: impl Into<SharedString>) -> Self {
        self.inner = self.inner.accessibility_label(label);
        self
    }

    pub fn override_part(mut self, state: Option<&str>, part: &str, prop: &str, value: Override) -> Self {
        self.inner = self.inner.override_part(state, part, prop, value);
        self
    }
}

macro_rules! common_impls {
    ($ty:ty, $($inner:tt)*) => {
        impl Disableable for $ty {
            fn disabled(self, disabled: bool) -> Self {
                <$ty>::disabled(self, disabled)
            }
        }

        impl Styled for $ty {
            fn style(&mut self) -> &mut StyleRefinement {
                &mut self$($inner)*.style
            }
        }

        impl ParentElement for $ty {
            fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
                self$($inner)*.children.extend(elements);
            }
        }
    };
}

common_impls!(SplitButton,);
common_impls!(ToggleSplitButton, .inner);

impl RenderOnce for SplitButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        render(self, None, window, cx)
    }
}

impl RenderOnce for ToggleSplitButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        render(self.inner, Some((self.checked, self.on_change)), window, cx)
    }
}

fn render(b: SplitButton, toggle: Option<(bool, Option<ToggleHandler>)>, window: &mut Window, cx: &mut App) -> AnyElement {
    let child = |name: &'static str| ElementId::NamedChild(Arc::new(b.id.clone()), name.into());
    let (primary_id, secondary_id) = (child("primary"), child("secondary"));
    let primary = VisualState::of(&primary_id, window, cx);
    let secondary = VisualState::of(&secondary_id, window, cx);
    let flyout = crate::flyout::state(&b.id, window, cx);
    let open = b.flyout.is_some() && crate::flyout::is_open(&flyout, cx);
    let checked = toggle.as_ref().is_some_and(|(c, _)| *c);

    let state = if b.disabled {
        "Disabled".to_string()
    } else {
        let (p, s) = (primary.read(cx), secondary.read(cx));
        let part = if open {
            "FlyoutOpen"
        } else if p.is_pressed() {
            "PrimaryPressed"
        } else if p.is_hovered() {
            "PrimaryPointerOver"
        } else if s.is_pressed() {
            "SecondaryPressed"
        } else if s.is_hovered() {
            "SecondaryPointerOver"
        } else {
            ""
        };
        match (checked, part) {
            (false, "") => "Normal".into(),
            (true, "") => "Checked".into(),
            (true, part) => format!("Checked{part}"),
            (false, part) => part.into(),
        }
    };
    let template = Template::get(styles::SPLIT_BUTTON_STYLE).expect("split button template");
    let inner = Template::get(styles::SPLIT_BUTTON_INNER_BUTTON_STYLE).expect("split button inner template");
    let overrides = (!b.overrides.is_empty()).then_some(&b.overrides);
    let look = Look::new(template, &[&state], overrides, cx);
    let inner_look = Look::new(inner, &[if b.disabled { "Disabled" } else { "Normal" }], None, cx);
    let theme = &look.theme;
    let radius = look.px(CONTROL, "CornerRadius");
    let [pad_l, pad_t, pad_r, pad_b] = look.edges(CONTROL, "Padding");
    let primary_min = px(theme.number(keys::SPLIT_BUTTON_PRIMARY_BUTTON_SIZE));
    let secondary_w = px(theme.number(keys::SPLIT_BUTTON_SECONDARY_BUTTON_SIZE));
    let (primary_fg, secondary_fg) = if b.disabled {
        let fg = inner_look.color("ContentPresenter", "Foreground");
        (fg, fg)
    } else {
        (look.color("PrimaryButton", "Foreground"), look.color("SecondaryButton", "Foreground"))
    };
    let disabled_fill = inner_look.color("RootGrid", "Background");
    let primary_bg = look.color("PrimaryBackgroundGrid", "Background");
    let secondary_bg = look.color("SecondaryBackgroundGrid", "Background");
    let divider = look.color("DividerBackgroundGrid", "Background");
    let primary_border = look.stroke("PrimaryButtonBorder", "BorderBrush");
    let secondary_border = look.stroke("SecondaryButtonBorder", "BorderBrush");
    let symbol = theme.symbol_font();
    let font = theme.font_family.clone();
    let font_size = look.px(CONTROL, "FontSize");
    let focus = crate::button::focus_ring(cx);

    let close = flyout.clone();
    let on_click = b.on_click;
    let primary_button = base::Button::new(primary_id)
        .disabled(b.disabled)
        .when_some(b.accessibility_label, |p, label| p.accessibility_label(label))
        .on_click(move |_, window, cx| {
            crate::flyout::close(&close, cx);
            match &toggle {
                Some((checked, Some(on_change))) => on_change(&!checked, window, cx),
                Some(_) => {}
                None => {
                    if let Some(on_click) = on_click.as_ref() {
                        on_click(window, cx)
                    }
                }
            }
        })
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .min_w(primary_min)
        .pl(pad_l)
        .pt(pad_t)
        .pr(pad_r)
        .pb(pad_b)
        .rounded_tl(radius)
        .rounded_bl(radius)
        .text_size(font_size)
        .line_height(px(19.))
        .text_color(primary_fg)
        .when(b.disabled, |p| p.child(div().absolute().inset_0().rounded_tl(radius).rounded_bl(radius).bg(disabled_fill)))
        .focus_visible(|s| s.shadow(focus))
        .children(inside(b.children));
    let primary_button = track_pointer(primary_button, &primary);

    let toggle_flyout = flyout.clone();
    let has_flyout = b.flyout.is_some();
    let chevron = div()
        .id(secondary_id)
        .relative()
        .flex_none()
        .w(secondary_w)
        .flex()
        .items_center()
        .justify_end()
        .pr(px(12.))
        .rounded_tr(radius)
        .rounded_br(radius)
        .when(b.disabled, |s| s.bg(disabled_fill))
        .child(
            div()
                .size(px(12.))
                .flex()
                .items_center()
                .justify_center()
                .font_family(symbol)
                .text_size(px(8.))
                .line_height(px(8.))
                .text_color(secondary_fg)
                .child("\u{e96e}"),
        )
        .when(!b.disabled && has_flyout, |s| {
            s.on_click(move |_, window, cx| crate::flyout::toggle(&toggle_flyout, window, cx))
        });
    let chevron = track_pointer(chevron, &secondary);

    let zero = px(0.);
    let mut root = div()
        .id(b.id.clone())
        .relative()
        .flex()
        .rounded(radius)
        .font_family(font)
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left_0()
                .right(secondary_w)
                .rounded_tl(radius)
                .rounded_bl(radius)
                .bg(primary_bg)
                ,
        )
        .child(div().absolute().top_0().bottom_0().right(secondary_w).w(px(1.)).bg(divider))
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .right_0()
                .w(secondary_w)
                .rounded_tr(radius)
                .rounded_br(radius)
                .bg(secondary_bg)
                ,
        )
        .child(primary_button)
        .child(div().flex_none().w(px(1.)))
        .child(chevron)
        .children(border(primary_border, [px(1.), px(1.), zero, px(1.)], [radius, zero, zero, radius]).into_iter().map(
            |layer| layer.left_0().right(secondary_w + px(1.)),
        ))
        .children(
            border(secondary_border, [zero, px(1.), px(1.), px(1.)], [zero, radius, radius, zero])
                .into_iter()
                .map(|layer| layer.right_0().w(secondary_w)),
        );
    root.style().refine(&b.style);
    match b.flyout {
        Some(content) => {
            let content = content.or_placement(crate::FlyoutPlacement::BottomEdgeAlignedLeft);
            crate::flyout::host(root.into_any_element(), &b.id, content, flyout, window, cx)
        }
        None => root.into_any_element(),
    }
}

/// One half's border: corners are top-left, top-right, bottom-right,
/// bottom-left. Elevation strokes get their edge row as its own layer, as in
/// [`crate::visual::Chrome`].
fn border(stroke: Stroke, [l, t, r, b]: [Pixels; 4], [tl, tr, br, bl]: [Pixels; 4]) -> Vec<Div> {
    let layer = |color, [l, t, r, b]: [Pixels; 4]| {
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .rounded_tl(tl)
            .rounded_tr(tr)
            .rounded_br(br)
            .rounded_bl(bl)
            .border_color(color)
            .border_l(l)
            .border_t(t)
            .border_r(r)
            .border_b(b)
    };
    if stroke.edge == stroke.color {
        return vec![layer(stroke.color, [l, t, r, b])];
    }
    let zero = px(0.);
    let (body, edge) = if stroke.edge_at_bottom { ([l, t, r, zero], [zero, zero, zero, b]) } else { ([l, zero, r, b], [zero, t, zero, zero]) };
    vec![layer(stroke.color, body), layer(stroke.edge, edge)]
}
