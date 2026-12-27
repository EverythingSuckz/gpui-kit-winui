use gpui_kit::{
    App, Hsla, IntoElement, ParentElement as _, Refineable as _, RenderOnce, SharedString, StyleRefinement, Styled, Window, px,
};

use crate::ActiveWinUiTheme as _;
use crate::tokens::keys;
use crate::zoom::div;

/// The colour style of an InfoBadge: WinUI's `…InfoBadgeStyle` families.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InfoBadgeStyle {
    /// The accent badge (`InfoBadgeBackground`).
    #[default]
    Default,
    Attention,
    Informational,
    Success,
    Caution,
    Critical,
}

impl InfoBadgeStyle {
    /// The glyph WinUI's `…IconInfoBadgeStyle` sets, if the style has one.
    pub fn icon_glyph(self) -> Option<&'static str> {
        match self {
            Self::Default => None,
            Self::Attention => Some("\u{ea38}"),
            Self::Informational => Some("\u{f13f}"),
            Self::Success => Some("\u{e8fb}"),
            Self::Caution => Some("\u{e171}"),
            Self::Critical => Some("\u{e711}"),
        }
    }

    fn background_key(self) -> &'static str {
        match self {
            Self::Default => keys::INFO_BADGE_BACKGROUND,
            Self::Attention => keys::SYSTEM_FILL_COLOR_ATTENTION_BRUSH,
            Self::Informational => keys::SYSTEM_FILL_COLOR_SOLID_NEUTRAL_BRUSH,
            Self::Success => keys::SYSTEM_FILL_COLOR_SUCCESS_BRUSH,
            Self::Caution => keys::SYSTEM_FILL_COLOR_CAUTION_BRUSH,
            Self::Critical => keys::SYSTEM_FILL_COLOR_CRITICAL_BRUSH,
        }
    }
}

/// A small pill that marks an item: a dot, a glyph or a number (WinUI 3's InfoBadge).
#[derive(IntoElement, Clone)]
pub struct InfoBadge {
    value: i32,
    icon: Option<SharedString>,
    kind: InfoBadgeStyle,
    background: Option<Hsla>,
    foreground: Option<Hsla>,
    style: StyleRefinement,
}

impl InfoBadge {
    pub fn new() -> Self {
        Self {
            value: -1,
            icon: None,
            kind: InfoBadgeStyle::Default,
            background: None,
            foreground: None,
            style: StyleRefinement::default(),
        }
    }

    /// `Value`: -1 (the default) shows the dot or icon; 0 or more shows the number.
    pub fn value(mut self, value: i32) -> Self {
        self.value = value.max(-1);
        self
    }

    /// `IconSource` as a symbol-font glyph, e.g. `"\u{e8fb}"`. Shown when there is no value.
    pub fn icon(mut self, glyph: impl Into<SharedString>) -> Self {
        self.icon = Some(glyph.into());
        self
    }

    /// The colour style, e.g. `InfoBadgeStyle::Critical` for `CriticalDotInfoBadgeStyle`.
    pub fn kind(mut self, kind: InfoBadgeStyle) -> Self {
        self.kind = kind;
        self
    }

    /// `Background`, overriding the style's.
    pub fn background(mut self, colour: impl Into<Hsla>) -> Self {
        self.background = Some(colour.into());
        self
    }

    /// `Foreground`, overriding the style's.
    pub fn foreground(mut self, colour: impl Into<Hsla>) -> Self {
        self.foreground = Some(colour.into());
        self
    }
}

impl Default for InfoBadge {
    fn default() -> Self {
        Self::new()
    }
}

impl Styled for InfoBadge {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for InfoBadge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.winui();
        let background = self.background.unwrap_or_else(|| t.color(self.kind.background_key()));
        let foreground = self.foreground.unwrap_or_else(|| t.color(keys::INFO_BADGE_FOREGROUND));
        let (min, max) = (t.number(keys::INFO_BADGE_MIN_HEIGHT), t.number(keys::INFO_BADGE_MAX_HEIGHT));
        let mut root = div()
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .bg(background)
            .text_color(foreground);
        if self.value >= 0 {
            // the text sits in the template's 4px side margins and 2px bottom margin, MinWidth is the height
            let [left, top, right, bottom] = t.edges(keys::VALUE_INFO_BADGE_TEXT_MARGIN);
            let size = t.number(keys::INFO_BADGE_VALUE_FONT_SIZE);
            root = root
                .h(px(max))
                .min_w(px(max))
                .rounded(px(max / 2.))
                .pl(left)
                .pt(top)
                .pr(right)
                .pb(bottom)
                .font_family(t.font_family.clone())
                // the line centres in the full content box: a text box's own width is rounded up
                // to a whole pixel, which would sit the digits left of centre
                .child(div().flex_1().text_center().text_size(px(size)).line_height(px(size)).child(self.value.to_string()));
        } else if let Some(glyph) = self.icon {
            // InfoBadge::OnDisplayKindPropertiesChanged: a SymbolIconSource takes IconInfoBadgeIconMargin,
            // a FontIconSource IconInfoBadgeFontIconMargin; the Attention and Informational icon styles
            // add Padding 0,4,0,2. The Viewbox scales the square glyph to the height left over.
            let own = self.kind.icon_glyph() == Some(glyph.as_ref());
            let symbol = own && matches!(self.kind, InfoBadgeStyle::Success | InfoBadgeStyle::Caution | InfoBadgeStyle::Critical);
            let [left, top, right, bottom] =
                t.edges(if symbol { keys::ICON_INFO_BADGE_ICON_MARGIN } else { keys::ICON_INFO_BADGE_FONT_ICON_MARGIN }).map(f32::from);
            let (pad_top, pad_bottom) = if own && !symbol { (4., 2.) } else { (0., 0.) };
            let glyph_size = max - top - bottom - pad_top - pad_bottom;
            root = root
                .h(px(max))
                .min_w(px(max))
                .rounded(px(max / 2.))
                .pl(px(left))
                .pt(px(top + pad_top))
                .pr(px(right))
                .pb(px(bottom + pad_bottom))
                .child(
                    div()
                        .size(px(glyph_size))
                        .flex()
                        .items_center()
                        .justify_center()
                        .font_family(t.symbol_font())
                        .text_size(px(glyph_size))
                        .line_height(px(glyph_size))
                        .child(glyph),
                );
        } else {
            root = root.size(px(min)).rounded(px(min / 2.));
        }
        root.style().refine(&self.style);
        root
    }
}
