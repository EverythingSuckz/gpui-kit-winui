//! WinUI's CalendarView.

use gpui_kit::{AnyElement, App, Context, IntoElement, ParentElement, SharedString, Styled, WeakEntity, Window, px};
use gpui_kit_winui::{CalendarIdentifier, CalendarView, CalendarViewSelectionMode, CheckBox, ComboBox};

use crate::{Gallery, sample};
use gpui_kit_winui::zoom::div;

/// State the page's samples keep between frames.
pub(crate) struct State {
    group_label: bool,
    out_of_scope: bool,
    /// Indices into the three lists.
    mode: usize,
    identifier: usize,
    language: usize,
}

impl State {
    pub(crate) fn new(_window: &mut Window, _cx: &mut Context<Gallery>) -> Self {
        Self { group_label: true, out_of_scope: true, mode: 1, identifier: 0, language: 0 }
    }
}

const MODES: [(&str, CalendarViewSelectionMode); 3] = [
    ("None", CalendarViewSelectionMode::None),
    ("Single", CalendarViewSelectionMode::Single),
    ("Multiple", CalendarViewSelectionMode::Multiple),
];

/// WinUIGallery/Helpers/Language/LanguageList.cs
const LANGUAGES: &[(&str, &str)] = &[
    ("English", "en"),
    ("Arabic", "ar"),
    ("Afrikaans", "af"),
    ("Albanian", "sq"),
    ("Amharic", "am"),
    ("Armenian", "hy"),
    ("Assamese", "as"),
    ("Azerbaijani", "az"),
    ("Basque ", "eu"),
    ("Belarusian", "be"),
    ("Bangla", "bn"),
    ("Bosnian", "bs"),
    ("Bulgarian", "bg"),
    ("Catalan", "ca"),
    ("Chinese (Simplified)", "zh"),
    ("Croatian", "hr"),
    ("Czech", "cs"),
    ("Danish", "da"),
    ("Dari", "prs"),
    ("Dutch", "nl"),
    ("Estonian", "et"),
    ("Filipino", "fil"),
    ("Finnish", "fi"),
    ("French ", "fr"),
    ("Galician", "gl"),
    ("Georgian", "ka"),
    ("German", "de"),
    ("Greek", "el"),
    ("Gujarati", "gu"),
    ("Hausa", "ha"),
    ("Hebrew", "he"),
    ("Hindi", "hi"),
    ("Hungarian", "hu"),
    ("Icelandic", "is"),
    ("Indonesian", "id"),
    ("Irish", "ga"),
    ("isiXhosa", "xh"),
    ("isiZulu", "zu"),
    ("Italian", "it"),
    ("Japanese ", "ja"),
    ("Kannada", "kn"),
    ("Kazakh", "kk"),
    ("Khmer", "km"),
    ("Kinyarwanda", "rw"),
    ("KiSwahili", "sw"),
    ("Konkani", "kok"),
    ("Korean", "ko"),
    ("Lao", "lo"),
    ("Latvian", "lv"),
    ("Lithuanian", "lt"),
    ("Luxembourgish", "lb"),
    ("Macedonian", "mk"),
    ("Malay", "ms"),
    ("Malayalam", "ml"),
    ("Maltese", "mt"),
    ("Maori ", "mi"),
    ("Marathi", "mr"),
    ("Nepali", "ne"),
    ("Norwegian", "nb"),
    ("Odia", "or"),
    ("Persian", "fa"),
    ("Polish", "pl"),
    ("Portuguese", "pt"),
    ("Punjabi", "pa"),
    ("Quechua", "quz"),
    ("Romanian", "ro"),
    ("Russian", "ru"),
    ("Serbian (Latin)", "sr"),
    ("Sesotho sa Leboa", "nso"),
    ("Setswana", "tn"),
    ("Sinhala", "si"),
    ("Slovak ", "sk"),
    ("Slovenian", "sl"),
    ("Spanish", "es"),
    ("Swedish", "sv"),
    ("Tamil", "ta"),
    ("Telugu", "te"),
    ("Thai", "th"),
    ("Tigrinya", "ti"),
    ("Turkish", "tr"),
    ("Ukrainian", "uk"),
    ("Urdu", "ur"),
    ("Uzbek (Latin)", "uz"),
    ("Vietnamese", "vi"),
    ("Welsh", "cy"),
    ("Wolof", "wo"),
];

/// The web build's font only has Latin glyphs; `sr` comes out in Cyrillic.
fn languages() -> impl Iterator<Item = (&'static str, &'static str)> {
    const LATIN: &str = "en af sq az eu bs ca hr cs da nl et fil fi fr gl de ha hu is id ga xh zu it rw sw lv lt lb ms mt mi nb \
                         pl pt quz ro nso tn sk sl es sv tr uz vi cy wo";
    let web = cfg!(target_family = "wasm");
    LANGUAGES.iter().copied().filter(move |(_, code)| !web || LATIN.split_whitespace().any(|l| l == *code))
}

fn update(this: &WeakEntity<Gallery>, cx: &mut App, f: impl FnOnce(&mut State)) {
    this.update(cx, |g, cx| {
        f(&mut g.calendar_view);
        cx.notify();
    })
    .ok();
}

impl Gallery {
    pub(crate) fn calendar_view_samples(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let this = cx.entity().downgrade();
        let state = &self.calendar_view;
        let (group_label, out_of_scope) = (state.group_label, state.out_of_scope);
        let (mode_name, mode) = MODES[state.mode];
        let identifier = CalendarIdentifier::ALL[state.identifier];
        let language = languages().nth(state.language).map_or("en", |(_, code)| code);

        let flag = |b: bool| if b { "True" } else { "False" }.to_string();
        let subs = [
            ("SelectionMode", mode_name.to_string()),
            ("IsGroupLabelVisible", flag(group_label)),
            ("IsOutOfScopeEnabled", flag(out_of_scope)),
            ("Language", language.to_string()),
            ("CalendarIdentifier", identifier.name().to_string()),
            ("RustGroupLabel", group_label.to_string()),
            ("RustOutOfScope", out_of_scope.to_string()),
            ("RustIdentifier", identifier.name().trim_end_matches("Calendar").to_string()),
        ];

        let check = |id: &'static str, checked: bool, set: fn(&mut State, bool)| {
            let this = this.clone();
            CheckBox::new(id).label(id).checked(checked).on_click(move |on, _, cx| {
                let on = *on;
                update(&this, cx, |s| set(s, on))
            })
        };
        let combo = |id: &'static str, items: Vec<SharedString>, selected: usize, set: fn(&mut State, usize)| {
            let this = this.clone();
            let combo = ComboBox::new(id).header(id).items(items).selected_index(Some(selected)).on_change(move |i: &usize, _, cx| {
                let i = *i;
                update(&this, cx, |s| set(s, i))
            });
            div().mt(px(10.)).child(combo)
        };
        let options = div()
            .flex()
            .flex_col()
            .items_start()
            .mt(px(-5.))
            .child(check("IsGroupLabelVisible", group_label, |s, on| s.group_label = on))
            .child(check("IsOutOfScopeEnabled", out_of_scope, |s, on| s.out_of_scope = on))
            .child(combo("SelectionMode", MODES.iter().map(|(name, _)| (*name).into()).collect(), state.mode, |s, i| s.mode = i))
            .child(combo(
                "CalendarIdentifier",
                CalendarIdentifier::ALL.iter().map(|c| c.name().into()).collect(),
                state.identifier,
                |s, i| s.identifier = i,
            ))
            .child(combo("Language", languages().map(|(name, _)| name.into()).collect(), state.language, |s, i| s.language = i));

        let calendar = CalendarView::new("Control1")
            .selection_mode(mode)
            .group_label_visible(group_label)
            .out_of_scope_enabled(out_of_scope)
            .language(language)
            .calendar_identifier(identifier);

        vec![self.example(
            "calendar-view",
            sample(include_str!("../../samples/BasicCalendarView.txt"), &subs),
            // VerticalAlignment="Top"
            div().flex_1().flex().items_start().child(calendar),
            None,
            Some(options.into_any_element()),
            cx,
        )]
    }
}
