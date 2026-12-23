//! WinUI's `Resources` dictionaries over a part of the app, and the compact one.

use std::sync::Arc;

use gpui_kit::{AnyElement, App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId, Pixels, Window};

use crate::tokens::{ActiveWinUiTheme as _, Resource, WinUiTheme, keys};

/// Theme resources with values of their own, as a XAML `ResourceDictionary`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThemeResources(Option<Arc<Vec<(&'static str, Resource)>>>);

impl ThemeResources {
    pub fn new() -> Self {
        Self::default()
    }

    /// WinUI's compact sizing (`DensityStyles/Compact.xaml`): shorter text boxes,
    /// combo boxes, pickers, lists and trees.
    pub fn compact() -> Self {
        [
            (keys::CONTROL_CONTENT_THEME_FONT_SIZE, Resource::Number(14.)),
            (keys::TEXT_CONTROL_THEME_MIN_HEIGHT, Resource::Number(24.)),
            (keys::TEXT_CONTROL_THEME_PADDING, Resource::Edges([2., 2., 6., 1.])),
            (keys::LIST_VIEW_ITEM_MIN_HEIGHT, Resource::Number(32.)),
            (keys::TREE_VIEW_ITEM_MIN_HEIGHT, Resource::Number(24.)),
            (keys::TREE_VIEW_ITEM_MULTI_SELECT_CHECK_BOX_MIN_HEIGHT, Resource::Number(24.)),
            (keys::TREE_VIEW_ITEM_PRESENTER_MARGIN, Resource::Edges([0.; 4])),
            (keys::TREE_VIEW_ITEM_PRESENTER_PADDING, Resource::Edges([0.; 4])),
            (keys::TIME_PICKER_HOST_PADDING, Resource::Edges([0., 1., 0., 2.])),
            (keys::DATE_PICKER_HOST_PADDING, Resource::Edges([0., 1., 0., 2.])),
            (keys::DATE_PICKER_HOST_MONTH_PADDING, Resource::Edges([9., 0., 0., 1.])),
            (keys::COMBO_BOX_EDITABLE_TEXT_PADDING, Resource::Edges([10., 0., 30., 0.])),
            (keys::COMBO_BOX_MIN_HEIGHT, Resource::Number(24.)),
            (keys::COMBO_BOX_PADDING, Resource::Edges([12., 1., 0., 3.])),
            (keys::NAVIGATION_VIEW_ITEM_ON_LEFT_MIN_HEIGHT, Resource::Number(32.)),
        ]
        .into_iter()
        .fold(Self::new(), |resources, (key, value)| resources.set(key, value))
    }

    /// Gives a resource (one of [`keys`](crate::tokens::keys)) another value, of the type it has.
    pub fn set(mut self, key: &'static str, value: Resource) -> Self {
        let entries = Arc::make_mut(self.0.get_or_insert_default());
        match entries.iter_mut().find(|(k, _)| *k == key) {
            Some(entry) => entry.1 = value,
            None => entries.push((key, value)),
        }
        self
    }

    pub(crate) fn get(&self, key: &str) -> Option<Resource> {
        self.0.as_ref()?.iter().find(|(k, _)| *k == key).map(|(_, value)| *value)
    }

    /// These over `outer`'s.
    fn over(&self, outer: &Self) -> Self {
        match (&self.0, &outer.0) {
            (None, _) => outer.clone(),
            (_, None) => self.clone(),
            (Some(entries), Some(_)) => entries.iter().fold(outer.clone(), |all, (key, value)| all.set(key, *value)),
        }
    }
}

/// Draws its child, popups included, with some theme resources changed
/// (`FrameworkElement.Resources`). It adds nothing to the layout.
///
/// ```ignore
/// Resources::new(ThemeResources::compact(), form)
/// ```
pub struct Resources {
    resources: ThemeResources,
    child: AnyElement,
}

impl Resources {
    pub fn new(resources: ThemeResources, child: impl IntoElement) -> Self {
        Self { resources, child: child.into_any_element() }
    }

    fn within<R>(&mut self, cx: &mut App, f: impl FnOnce(&mut AnyElement, &mut App) -> R) -> R {
        let theme = cx.winui();
        let theme = WinUiTheme { resources: self.resources.over(&theme.resources), ..theme.clone() };
        let _scope = theme.enter(cx);
        f(&mut self.child, cx)
    }
}

impl Element for Resources {
    type RequestLayoutState = ();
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
    ) -> (LayoutId, ()) {
        (self.within(cx, |child, cx| child.request_layout(window, cx)), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.within(cx, |child, cx| {
            child.prepaint(window, cx);
        });
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.within(cx, |child, cx| child.paint(window, cx));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ThemeVariant;

    #[test]
    fn compact_values_have_the_type_the_theme_has() {
        for variant in [ThemeVariant::Light, ThemeVariant::Dark, ThemeVariant::HighContrast] {
            let theme = WinUiTheme::new(variant);
            for (key, value) in ThemeResources::compact().0.unwrap().iter() {
                let own = theme.resource(key).unwrap_or_else(|| panic!("{key} is not a theme resource"));
                assert_eq!(std::mem::discriminant(&own), std::mem::discriminant(value), "{key}");
            }
        }
    }

    #[test]
    fn inner_resources_win_over_outer_ones() {
        let inner = ThemeResources::new().set("a", Resource::Number(1.));
        let outer = ThemeResources::new().set("a", Resource::Number(2.)).set("b", Resource::Number(3.));
        let all = inner.over(&outer);
        assert_eq!((all.get("a"), all.get("b"), all.get("c")), (Some(Resource::Number(1.)), Some(Resource::Number(3.)), None));
        assert_eq!(ThemeResources::new().over(&outer), outer);
    }
}
