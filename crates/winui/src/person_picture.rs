use gpui_kit::{
    App, FontWeight, ImageSource, IntoElement, ObjectFit, ParentElement as _, Pixels, Refineable as _, RenderOnce, SharedString,
    StyleRefinement, Styled, StyledImage as _, Window, img, px,
};

use crate::ActiveWinUiTheme as _;
use crate::tokens::keys;
use crate::zoom::div;

/// Segoe Fluent Icons "Contact" and "People".
const CONTACT_GLYPH: &str = "\u{e77b}";
const GROUP_GLYPH: &str = "\u{e716}";
// the initials are 42% of the control, the badge 50% of it and its text 60% of the badge
const INITIALS_RATIO: f32 = 0.42;
const BADGE_RATIO: f32 = 0.5;
const BADGE_TEXT_RATIO: f32 = 0.6;

/// A WinUI 3 PersonPicture: a circle showing a photo, the initials of a name
/// or the contact glyph, with an optional badge on its top right.
#[derive(IntoElement)]
pub struct PersonPicture {
    diameter: Pixels,
    picture: Option<ImageSource>,
    display_name: Option<SharedString>,
    initials: Option<SharedString>,
    group: bool,
    badge_number: i32,
    badge_glyph: Option<SharedString>,
    badge_image: Option<ImageSource>,
    style: StyleRefinement,
}

impl PersonPicture {
    pub fn new() -> Self {
        Self {
            diameter: px(96.),
            picture: None,
            display_name: None,
            initials: None,
            group: false,
            badge_number: 0,
            badge_glyph: None,
            badge_image: None,
            style: StyleRefinement::default(),
        }
    }

    /// `Width` and `Height`: the picture is a circle of this diameter.
    pub fn diameter(mut self, diameter: Pixels) -> Self {
        self.diameter = diameter;
        self
    }

    /// `ProfilePicture`, drawn UniformToFill.
    pub fn picture(mut self, picture: impl Into<ImageSource>) -> Self {
        self.picture = Some(picture.into());
        self
    }

    /// `DisplayName`: the initials are derived from it when `initials` is not set.
    pub fn display_name(mut self, name: impl Into<SharedString>) -> Self {
        self.display_name = Some(name.into());
        self
    }

    /// `Initials`: shown as given.
    pub fn initials(mut self, initials: impl Into<SharedString>) -> Self {
        self.initials = Some(initials.into());
        self
    }

    /// `IsGroup`: the People glyph, whatever the photo and initials.
    pub fn group(mut self, group: bool) -> Self {
        self.group = group;
        self
    }

    /// `BadgeNumber`: shown as 1 to 99, then "99+"; 0 hides the badge.
    pub fn badge_number(mut self, number: i32) -> Self {
        self.badge_number = number;
        self
    }

    /// `BadgeGlyph`: a Segoe Fluent Icons code point, shown when there's no number or image.
    pub fn badge_glyph(mut self, glyph: impl Into<SharedString>) -> Self {
        self.badge_glyph = Some(glyph.into());
        self
    }

    /// `BadgeImageSource`: fills the badge and takes precedence over the number and glyph.
    pub fn badge_image(mut self, image: impl Into<ImageSource>) -> Self {
        self.badge_image = Some(image.into());
        self
    }
}

impl Default for PersonPicture {
    fn default() -> Self {
        Self::new()
    }
}

impl Styled for PersonPicture {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for PersonPicture {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let t = cx.winui();
        let diameter = f32::from(self.diameter);
        let font_size = px((diameter * INITIALS_RATIO).max(1.));
        let fill = t.color(keys::PERSON_PICTURE_ELLIPSE_FILL_THEME_BRUSH);
        let stroke = t.color(keys::PERSON_PICTURE_ELLIPSE_FILL_STROKE_BRUSH);
        let stroke_width = t.number(keys::PERSON_PICTURE_ELLIPSE_STROKE_THICKNESS);
        let foreground = t.color(keys::PERSON_PICTURE_FOREGROUND_THEME_BRUSH);
        let text_font = t.font_family.clone();
        let symbol_font = t.symbol_font();
        let badge_margin = t.edges(keys::PERSON_PICTURE_BADGE_GRID_MARGIN);
        let badge_fill = t.color(keys::PERSON_PICTURE_ELLIPSE_BADGE_FILL_THEME_BRUSH);
        let badge_foreground = t.color(keys::PERSON_PICTURE_ELLIPSE_BADGE_FOREGROUND_THEME_BRUSH);

        let initials = match self.initials.filter(|s| !s.is_empty()) {
            Some(initials) => initials,
            None => initials_from_name(self.display_name.as_deref().unwrap_or("")).into(),
        };
        // group mode hides the photo: WinUI only binds it in the Photo state
        let picture = if self.group { None } else { self.picture };
        let (text, symbol) = if self.group {
            (Some(GROUP_GLYPH.into()), true)
        } else if !initials.is_empty() {
            (Some(initials), false)
        } else if picture.is_some() {
            (None, false)
        } else {
            (Some(CONTACT_GLYPH.into()), true)
        };

        let mut circle = div()
            .relative()
            .size_full()
            .rounded_full()
            .bg(fill)
            .border(px(stroke_width))
            .border_color(stroke)
            .flex()
            .items_center()
            .justify_center();
        if let Some(text) = text {
            let font = if symbol { symbol_font.clone() } else { text_font.clone() };
            circle = circle.child(
                div()
                    .font_family(font)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(font_size)
                    .line_height(font_size)
                    .text_color(foreground)
                    .child(text),
            );
        }
        if let Some(picture) = picture {
            circle = circle.child(img(picture).absolute().top_0().left_0().size_full().rounded_full().object_fit(ObjectFit::Cover));
        }

        let badge_diameter = diameter * BADGE_RATIO;
        let badge_text = px((badge_diameter * BADGE_TEXT_RATIO).max(1.));
        let badge_content = if let Some(image) = self.badge_image {
            Some(img(image).size_full().rounded_full().object_fit(ObjectFit::Cover).into_any_element())
        } else if self.badge_number != 0 {
            (self.badge_number > 0).then(|| {
                let label = if self.badge_number <= 99 { self.badge_number.to_string() } else { "99+".to_string() };
                div()
                    .font_family(text_font.clone())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(badge_text)
                    .line_height(badge_text)
                    .text_color(badge_foreground)
                    .child(label)
                    .into_any_element()
            })
        } else {
            self.badge_glyph.filter(|g| !g.is_empty()).map(|glyph| {
                div()
                    .font_family(symbol_font)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(badge_text)
                    .line_height(badge_text)
                    .text_color(badge_foreground)
                    .child(glyph)
                    .into_any_element()
            })
        };

        let mut root = div().relative().flex_none().size(self.diameter).child(circle);
        if let Some(content) = badge_content {
            root = root.child(
                div()
                    .absolute()
                    .top(badge_margin[1])
                    .right(badge_margin[2])
                    .size(px(badge_diameter))
                    .rounded_full()
                    .bg(badge_fill)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(content)
                    ,
            );
        }
        root.style().refine(&self.style);
        root
    }
}

/// WinUI's InitialsGenerator for a display name: the first letter of the
/// first and last words, or of the only word. Names whose first characters
/// are in a script WinUI doesn't abbreviate (CJK, Greek...) get none, so the
/// control shows the contact glyph.
fn initials_from_name(name: &str) -> String {
    let head: Vec<char> = name.chars().take(3).collect();
    let abbreviated = head.iter().any(|c| is_standard(*c));
    let blocked = head.iter().any(|c| c.is_alphabetic() && !is_standard(*c));
    if !abbreviated || blocked {
        return String::new();
    }
    let name = strip_trailing_brackets(name);
    let words: Vec<&str> = name.split(' ').filter(|w| !w.is_empty()).collect();
    match words.as_slice() {
        [] => String::new(),
        [only] => first_character(only),
        [first, .., last] => first_character(first) + &first_character(last),
    }
}

/// Basic and Latin extended letters, combining marks and Cyrillic: the blocks WinUI's Standard set covers.
fn is_standard(c: char) -> bool {
    matches!(c as u32, 0x0000..=0x024F | 0x0300..=0x036F | 0x0400..=0x052F | 0x1E00..=0x1EFF)
}

/// The name without a final "(...)", "{...}" or "[...]" (John Smith (OSG)).
fn strip_trailing_brackets(name: &str) -> &str {
    for (open, close) in [('{', '}'), ('(', ')'), ('[', ']')] {
        if name.ends_with(close) {
            return match name.rfind(open) {
                Some(start) => &name[..start],
                None => name,
            };
        }
    }
    name
}

/// The word's first letter with its combining marks, skipping leading ASCII punctuation, upper-cased.
fn first_character(word: &str) -> String {
    let chars: Vec<char> = word.chars().collect();
    let is_punctuation = |c: char| matches!(c as u32, 0x21..=0x2F | 0x3A..=0x40 | 0x7B..=0x7E);
    let start = chars.iter().position(|c| !is_punctuation(*c)).unwrap_or(0);
    let mut end = start + 1;
    while end < chars.len() && matches!(chars[end] as u32, 0x0300..=0x036F) {
        end += 1;
    }
    chars.get(start..end).unwrap_or_default().iter().collect::<String>().to_uppercase()
}
