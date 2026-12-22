//! Keeps gpui-base's semantic tokens in step with the WinUI theme, so Base
//! widgets this crate doesn't restyle (scrollbars, selection, focus rings) match.

use gpui_kit::App;
use gpui_kit::base::{Theme, ThemeAppearance};

use crate::tokens::{WinUiTheme, keys::*};

pub(crate) fn apply(winui: &WinUiTheme, cx: &mut App) {
    fill(winui, Theme::global_mut(cx));
}

pub(crate) fn fill(winui: &WinUiTheme, base: &mut Theme) {
    base.appearance = if winui.is_dark() { ThemeAppearance::Dark } else { ThemeAppearance::Light };

    let c = &mut base.tokens.colors;
    c.background = winui.color(SOLID_BACKGROUND_FILL_COLOR_BASE);
    c.foreground = winui.color(TEXT_FILL_COLOR_PRIMARY);
    c.surface = winui.color(CARD_BACKGROUND_FILL_COLOR_DEFAULT);
    c.surface_foreground = winui.color(TEXT_FILL_COLOR_PRIMARY);
    c.primary = winui.color(ACCENT_FILL_COLOR_DEFAULT_BRUSH);
    c.primary_foreground = winui.color(TEXT_ON_ACCENT_FILL_COLOR_PRIMARY);
    c.secondary = winui.color(CONTROL_FILL_COLOR_DEFAULT);
    c.secondary_foreground = winui.color(TEXT_FILL_COLOR_PRIMARY);
    c.muted = winui.color(CONTROL_FILL_COLOR_SECONDARY);
    c.muted_foreground = winui.color(TEXT_FILL_COLOR_SECONDARY);
    c.accent = winui.color(SUBTLE_FILL_COLOR_SECONDARY);
    c.accent_foreground = winui.color(TEXT_FILL_COLOR_PRIMARY);
    c.destructive = winui.color(SYSTEM_FILL_COLOR_CRITICAL);
    c.destructive_foreground = winui.color(TEXT_ON_ACCENT_FILL_COLOR_PRIMARY);
    c.border = winui.color(CONTROL_STROKE_COLOR_DEFAULT);
    c.input = winui.color(CONTROL_STROKE_COLOR_DEFAULT);
    c.ring = winui.color(FOCUS_STROKE_COLOR_OUTER);
    c.selection = winui.color(ACCENT_FILL_COLOR_SELECTED_TEXT_BACKGROUND_BRUSH);

    let control = winui.radius(CONTROL_CORNER_RADIUS);
    let overlay = winui.radius(OVERLAY_CORNER_RADIUS);
    let r = &mut base.tokens.radius;
    r.sm = control;
    r.md = control;
    r.lg = overlay;
    r.xl = overlay;

    base.tokens.typography.sans = winui.font_family.clone();
}
