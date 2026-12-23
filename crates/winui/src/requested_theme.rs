//! WinUI's `FrameworkElement.RequestedTheme`: one part of a window in another theme.

use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::base::Theme;
use gpui_kit::{
    AnyElement, App, Bounds, Element, ElementId, Global, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels,
    TextStyleRefinement, Window,
};

use crate::tokens::{ActiveWinUiTheme as _, ThemeVariant, WinUiTheme, keys};

thread_local! {
    /// The scope being drawn, with its place in [`Scopes`].
    static CURRENT: RefCell<Option<Scope>> = const { RefCell::new(None) };
}

type Scope = (usize, Rc<WinUiTheme>);

/// The themes of the scopes entered, outermost first. A scope left stays until
/// the next at its depth takes its place.
#[derive(Default)]
struct Scopes(Vec<Rc<WinUiTheme>>);

impl Global for Scopes {}

/// The theme of the part being drawn, if it has its own.
pub(crate) fn scoped(cx: &App) -> Option<&WinUiTheme> {
    let depth = CURRENT.with_borrow(|scope| scope.as_ref().map(|(depth, _)| *depth))?;
    cx.try_global::<Scopes>()?.0.get(depth).map(|theme| &**theme)
}

/// [`scoped`], to take along to where the scope is no more.
pub(crate) fn current() -> Option<Rc<WinUiTheme>> {
    CURRENT.with_borrow(|scope| scope.as_ref().map(|(_, theme)| theme.clone()))
}

/// Reads of the WinUI theme give another theme until this is dropped.
#[must_use]
pub struct ThemeScope {
    before: Option<Scope>,
}

impl Drop for ThemeScope {
    fn drop(&mut self) {
        CURRENT.set(self.before.take());
    }
}

impl ThemeVariant {
    /// Makes [`ActiveWinUiTheme::winui`](crate::ActiveWinUiTheme::winui) give this
    /// variant while the scope lives: for code that reads colours as it builds
    /// what goes into a [`RequestedTheme`].
    pub fn enter(self, cx: &mut App) -> ThemeScope {
        WinUiTheme { variant: self, ..cx.winui().clone() }.enter(cx)
    }
}

impl WinUiTheme {
    pub(crate) fn enter(self, cx: &mut App) -> ThemeScope {
        let theme = Rc::new(self);
        let before = CURRENT.take();
        let depth = before.as_ref().map_or(0, |(depth, _)| depth + 1);
        let scopes = &mut cx.default_global::<Scopes>().0;
        scopes.truncate(depth);
        scopes.push(theme.clone());
        CURRENT.set(Some((depth, theme)));
        ThemeScope { before }
    }
}

/// Draws its child, popups included, in a theme of its own. It adds nothing to the layout.
///
/// ```ignore
/// RequestedTheme::new(ThemeVariant::Dark, Button::new("ok").label("OK"))
/// ```
pub struct RequestedTheme {
    variant: Option<ThemeVariant>,
    child: AnyElement,
}

impl RequestedTheme {
    /// None (WinUI's `ElementTheme.Default`) keeps the theme around it.
    pub fn new(variant: impl Into<Option<ThemeVariant>>, child: impl IntoElement) -> Self {
        Self { variant: variant.into(), child: child.into_any_element() }
    }
}

/// `f` with the WinUI theme, gpui-base's and the inherited text colour in `variant`.
fn within<R>(
    variant: Option<ThemeVariant>,
    base: &mut Option<Theme>,
    window: &mut Window,
    cx: &mut App,
    f: impl FnOnce(&mut Window, &mut App) -> R,
) -> R {
    let Some(variant) = variant else { return f(window, cx) };
    let _scope = variant.enter(cx);
    let theme = base.get_or_insert_with(|| {
        let mut theme = Theme::global(cx);
        crate::base_tokens::fill(cx.winui(), &mut theme);
        theme
    });
    std::mem::swap(Theme::global_mut(cx), theme);
    let text = TextStyleRefinement { color: Some(cx.winui().color(keys::TEXT_FILL_COLOR_PRIMARY)), ..Default::default() };
    let result = window.with_text_style(Some(text), |window| f(window, cx));
    std::mem::swap(Theme::global_mut(cx), theme);
    result
}

impl Element for RequestedTheme {
    type RequestLayoutState = Option<Theme>;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Option<Theme>) {
        let mut base = None;
        let id = within(self.variant, &mut base, window, cx, |window, cx| self.child.request_layout(window, cx));
        (id, base)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        base: &mut Option<Theme>,
        window: &mut Window,
        cx: &mut App,
    ) {
        within(self.variant, base, window, cx, |window, cx| {
            self.child.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        base: &mut Option<Theme>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        within(self.variant, base, window, cx, |window, cx| self.child.paint(window, cx));
    }
}
