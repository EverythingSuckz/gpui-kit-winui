//! Dates as text and arithmetic in WinUI's calendar systems: Windows.Globalization
//! where there is one, the browser's `Intl` on the web, the Gregorian calendar in
//! English elsewhere. Dates cross this file as `jiff::civil::Date` (Gregorian).

use std::cell::RefCell;
use std::collections::HashMap;

use gpui_kit::SharedString;
use jiff::ToSpan as _;
use jiff::civil::{Date, Time, Weekday};

pub(crate) const DEFAULT_LANGUAGE: &str = "en-US";

/// Windows.Globalization.CalendarIdentifiers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CalendarIdentifier {
    #[default]
    Gregorian,
    Hebrew,
    Hijri,
    Japanese,
    Julian,
    Korean,
    Persian,
    Taiwan,
    Thai,
    UmAlQura,
}

impl CalendarIdentifier {
    pub const ALL: [Self; 10] = [
        Self::Gregorian,
        Self::Hebrew,
        Self::Hijri,
        Self::Japanese,
        Self::Julian,
        Self::Korean,
        Self::Persian,
        Self::Taiwan,
        Self::Thai,
        Self::UmAlQura,
    ];

    /// The identifier's Windows name, as XAML takes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Gregorian => "GregorianCalendar",
            Self::Hebrew => "HebrewCalendar",
            Self::Hijri => "HijriCalendar",
            Self::Japanese => "JapaneseCalendar",
            Self::Julian => "JulianCalendar",
            Self::Korean => "KoreanCalendar",
            Self::Persian => "PersianCalendar",
            Self::Taiwan => "TaiwanCalendar",
            Self::Thai => "ThaiCalendar",
            Self::UmAlQura => "UmAlQuraCalendar",
        }
    }
}

/// Windows.Globalization.ClockIdentifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClockIdentifier {
    TwelveHour,
    TwentyFourHour,
}

impl ClockIdentifier {
    /// The clock the user's settings ask for.
    pub fn user() -> Self {
        sys::user_clock()
    }

    /// The identifier's Windows name, as XAML takes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::TwelveHour => "12HourClock",
            Self::TwentyFourHour => "24HourClock",
        }
    }
}

/// A date's numbers in a calendar. `era` tells apart years that count from 1 again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct Fields {
    pub era: i32,
    pub year: i32,
    pub month: i32,
    pub day: i32,
}

/// `CalendarIdentifier` + language, as a WinUI control's `CalendarIdentifier` and
/// `Language` make one.
pub(crate) struct Calendar {
    pub language: SharedString,
    sys: sys::Calendar,
    /// Every string asked for, by format and date: a view asks for the same ones each frame.
    texts: RefCell<HashMap<(Text, Date), SharedString>>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Text {
    Day,
    Month(bool),
    Year,
    Weekday,
    Template(SharedString),
}

/// Strings kept before the cache starts over.
const TEXTS: usize = 2048;

impl Calendar {
    pub fn new(id: CalendarIdentifier, language: impl Into<SharedString>) -> Self {
        let language = language.into();
        Self { sys: sys::Calendar::new(id, &language), language, texts: RefCell::default() }
    }

    pub fn fields(&self, date: Date) -> Fields {
        self.sys.fields(date)
    }

    /// Clamped to the dates `jiff` and the calendar can hold, like the two below.
    pub fn add_days(&self, date: Date, days: i32) -> Date {
        date.saturating_add(days.days())
    }

    pub fn add_months(&self, date: Date, months: i32) -> Date {
        self.sys.add_months(date, months)
    }

    pub fn add_years(&self, date: Date, years: i32) -> Date {
        self.sys.add_years(date, years)
    }

    pub fn month_start(&self, date: Date) -> Date {
        self.sys.month_start(date)
    }

    pub fn year_start(&self, date: Date) -> Date {
        self.sys.year_start(date)
    }

    pub fn days_in_month(&self, date: Date) -> i32 {
        self.sys.days_in_month(date)
    }

    pub fn months_in_year(&self, date: Date) -> i32 {
        self.sys.months_in_year(date)
    }

    /// `DayAsString`.
    pub fn day_text(&self, date: Date) -> SharedString {
        self.text(Text::Day, date)
    }

    /// `MonthAsFullString`.
    pub fn month_text(&self, date: Date) -> SharedString {
        self.text(Text::Month(true), date)
    }

    /// `MonthAsString`: "Jan".
    pub fn month_short_text(&self, date: Date) -> SharedString {
        self.text(Text::Month(false), date)
    }

    /// `YearAsString`.
    pub fn year_text(&self, date: Date) -> SharedString {
        self.text(Text::Year, date)
    }

    /// `DayOfWeekAsString(1)`, the shortest: "Su".
    pub fn weekday_short_text(&self, day: Weekday) -> SharedString {
        self.text(Text::Weekday, a_weekday(day))
    }

    /// A `DateTimeFormatter` template or pattern: "month year", "{day.integer} ({dayofweek.abbreviated})".
    pub fn format(&self, template: &str, date: Date) -> SharedString {
        self.text(Text::Template(template.to_string().into()), date)
    }

    /// Whether the language reads right to left.
    pub fn right_to_left(&self) -> bool {
        let tag = self.language.split('-').next().unwrap_or_default();
        ["ar", "dv", "fa", "he", "ks", "ku", "prs", "ps", "sd", "syr", "ug", "ur", "yi"].contains(&tag)
    }

    fn text(&self, what: Text, date: Date) -> SharedString {
        let key = (what, date);
        if let Some(text) = self.texts.borrow().get(&key) {
            return text.clone();
        }
        let text: SharedString = match &key.0 {
            Text::Day => self.sys.day(date),
            Text::Month(full) => self.sys.month(date, *full),
            Text::Year => self.sys.year(date),
            Text::Weekday => self.sys.weekday(date),
            Text::Template(template) => self.sys.format(template, date),
        }
        .into();
        let mut texts = self.texts.borrow_mut();
        if texts.len() >= TEXTS {
            texts.clear();
        }
        texts.insert(key, text.clone());
        text
    }
}

/// The user's own language and region, as a tag.
pub(crate) fn user_language() -> SharedString {
    static TAG: std::sync::OnceLock<SharedString> = std::sync::OnceLock::new();
    let read = || {
        let tag = SharedString::from(sys::user_language()?);
        // the web's fonts only have Latin letters
        let latin = |text: SharedString| text.chars().all(|c| c < '\u{250}');
        let shown = !cfg!(target_family = "wasm") || latin(Calendar::new(CalendarIdentifier::Gregorian, tag.clone()).month_text(today()));
        shown.then_some(tag)
    };
    TAG.get_or_init(|| read().unwrap_or_else(|| DEFAULT_LANGUAGE.into())).clone()
}

/// Has Windows load what it reads dates with, which takes it about 50ms the first time.
#[cfg(windows)]
pub(crate) fn warm_up() {
    let calendar = Calendar::new(CalendarIdentifier::Gregorian, user_language());
    calendar.month_text(today());
    calendar.format("shortdate", today());
}

/// Today where the user is.
pub(crate) fn today() -> Date {
    jiff::ZonedDateTime::now().date()
}

/// `hour` as the clock writes it: "3" or "15".
pub(crate) fn hour_text(hour: i8, clock: ClockIdentifier) -> String {
    match clock {
        ClockIdentifier::TwelveHour => ((hour + 11) % 12 + 1).to_string(),
        ClockIdentifier::TwentyFourHour => hour.to_string(),
    }
}

/// The names of the clock's two halves: "AM", "PM".
pub(crate) fn period_text(language: &str, time: Time) -> String {
    sys::period(language, time)
}

fn a_weekday(day: Weekday) -> Date {
    // 2023-01-01 was a Sunday
    Date::constant(2023, 1, 1 + day.to_sunday_zero_offset())
}

#[cfg(not(any(windows, target_family = "wasm")))]
mod english {
    //! The template parts WinUI's controls and samples use, in English.
    use jiff::civil::Date;

    pub fn format(template: &str, date: Date) -> String {
        if !template.contains('{') {
            let has = |part: &str| template.split_whitespace().any(|p| p == part);
            return match (has("month") || has("month.full"), has("day"), has("year")) {
                (true, true, true) => date.strftime("%B %-d, %Y"),
                (true, false, true) => date.strftime("%B %Y"),
                (true, true, false) => date.strftime("%B %-d"),
                (true, false, false) => date.strftime("%B"),
                (false, true, _) => date.strftime("%-d"),
                (false, false, true) => date.strftime("%Y"),
                _ => date.strftime("%-m/%-d/%Y"),
            }
            .to_string();
        }
        let format = template
            .replace("{day.integer}", "%-d")
            .replace("{day.integer(2)}", "%d")
            .replace("{dayofweek.full}", "%A")
            .replace("{dayofweek.abbreviated}", "%a")
            .replace("{month.full}", "%B")
            .replace("{month.abbreviated}", "%b")
            .replace("{month.integer}", "%-m")
            .replace("{month.integer(2)}", "%m")
            .replace("{year.full}", "%Y")
            .replace("{year.abbreviated(2)}", "%y");
        date.strftime(&format).to_string()
    }
}

#[cfg(windows)]
mod sys {
    use std::cell::RefCell;
    use std::collections::HashMap;

    use jiff::civil::{Date, Time};
    use windows::Foundation::DateTime;
    use windows::Globalization::DateTimeFormatting::DateTimeFormatter;
    use windows::Globalization::{self as wg};
    use windows::System::UserProfile::GlobalizationPreferences;
    use windows::core::{HSTRING, Result};
    use windows_collections::IIterable;

    use super::{CalendarIdentifier, ClockIdentifier, DEFAULT_LANGUAGE, Fields};

    const UTC: &str = "Etc/UTC";
    const DAY: i64 = 864_000_000_000;
    // DateTime counts 100ns from here
    const EPOCH: Date = Date::constant(1601, 1, 1);

    /// Noon, so no rounding can reach a neighbouring day.
    fn to_windows(date: Date) -> DateTime {
        DateTime { UniversalTime: date.duration_since(EPOCH).as_hours() * DAY / 24 + DAY / 2 }
    }

    fn from_windows(at: DateTime) -> Date {
        let days = at.UniversalTime.div_euclid(DAY);
        EPOCH.saturating_add(jiff::Span::new().days(days))
    }

    fn languages(language: &str) -> IIterable<HSTRING> {
        vec![HSTRING::from(language), HSTRING::from(DEFAULT_LANGUAGE)].into()
    }

    pub struct Calendar {
        id: CalendarIdentifier,
        language: String,
        calendar: wg::Calendar,
        formatters: RefCell<HashMap<String, Option<DateTimeFormatter>>>,
    }

    impl Calendar {
        pub fn new(id: CalendarIdentifier, language: &str) -> Self {
            let make = |language: &str, id: CalendarIdentifier| {
                wg::Calendar::CreateCalendarWithTimeZone(&languages(language), &id.name().into(), &"24HourClock".into(), &UTC.into())
            };
            let calendar = make(language, id)
                .or_else(|_| make(DEFAULT_LANGUAGE, id))
                .expect("Windows has the calendars it names");
            Self { id, language: language.to_string(), calendar, formatters: RefCell::default() }
        }

        /// `read` with the calendar on `date`.
        fn at<T>(&self, date: Date, read: impl FnOnce(&wg::Calendar) -> Result<T>) -> Result<T> {
            self.calendar.SetDateTime(to_windows(date))?;
            read(&self.calendar)
        }

        /// The date `go` leaves the calendar on, or `date` when that's outside the calendar.
        fn moved(&self, date: Date, go: impl FnOnce(&wg::Calendar) -> Result<()>) -> Date {
            self.at(date, |c| go(c).and_then(|_| c.GetDateTime())).map_or(date, from_windows)
        }

        pub fn fields(&self, date: Date) -> Fields {
            self.at(date, |c| Ok(Fields { era: c.Era()?, year: c.Year()?, month: c.Month()?, day: c.Day()? }))
                .unwrap_or(Fields { era: 0, year: date.year().into(), month: date.month().into(), day: date.day().into() })
        }

        pub fn add_months(&self, date: Date, months: i32) -> Date {
            self.moved(date, |c| c.AddMonths(months))
        }

        pub fn add_years(&self, date: Date, years: i32) -> Date {
            self.moved(date, |c| c.AddYears(years))
        }

        pub fn month_start(&self, date: Date) -> Date {
            self.moved(date, |c| c.SetDay(c.FirstDayInThisMonth()?))
        }

        pub fn year_start(&self, date: Date) -> Date {
            self.moved(date, |c| {
                c.SetDay(c.FirstDayInThisMonth()?)?;
                c.SetMonth(c.FirstMonthInThisYear()?)?;
                c.SetDay(c.FirstDayInThisMonth()?)
            })
        }

        pub fn days_in_month(&self, date: Date) -> i32 {
            self.at(date, |c| c.NumberOfDaysInThisMonth()).unwrap_or(30)
        }

        pub fn months_in_year(&self, date: Date) -> i32 {
            self.at(date, |c| c.NumberOfMonthsInThisYear()).unwrap_or(12)
        }

        fn string(&self, date: Date, read: impl FnOnce(&wg::Calendar) -> Result<HSTRING>) -> String {
            self.at(date, read).map(|s| s.to_string()).unwrap_or_default()
        }

        pub fn day(&self, date: Date) -> String {
            self.string(date, |c| c.DayAsString())
        }

        pub fn month(&self, date: Date, full: bool) -> String {
            self.string(date, |c| if full { c.MonthAsFullString() } else { c.MonthAsString(3) })
        }

        pub fn year(&self, date: Date) -> String {
            self.string(date, |c| c.YearAsString())
        }

        pub fn weekday(&self, date: Date) -> String {
            self.string(date, |c| c.DayOfWeekAsString(1))
        }

        pub fn format(&self, template: &str, date: Date) -> String {
            let mut formatters = self.formatters.borrow_mut();
            let formatter = formatters.entry(template.to_string()).or_insert_with(|| {
                DateTimeFormatter::CreateDateTimeFormatterContext(
                    &template.into(),
                    &languages(&self.language),
                    &"ZZ".into(),
                    &self.id.name().into(),
                    &"24HourClock".into(),
                )
                .ok()
            });
            let text = formatter.as_ref().and_then(|f| f.FormatUsingTimeZone(to_windows(date), &UTC.into()).ok());
            // left-to-right marks change nothing here; the right-to-left ones do
            text.map(|s| s.to_string().replace('\u{200e}', "")).unwrap_or_default()
        }
    }

    pub fn period(language: &str, time: Time) -> String {
        let read = || {
            let c = wg::Calendar::CreateCalendarWithTimeZone(
                &languages(language),
                &CalendarIdentifier::Gregorian.name().into(),
                &ClockIdentifier::TwelveHour.name().into(),
                &UTC.into(),
            )?;
            c.SetDateTime(DateTime { UniversalTime: i64::from(time.hour()) * DAY / 24 })?;
            c.PeriodAsFullString()
        };
        read().map_or_else(|_| if time.hour() < 12 { "AM" } else { "PM" }.to_string(), |s| s.to_string())
    }

    pub fn user_clock() -> ClockIdentifier {
        let clock = GlobalizationPreferences::Clocks().and_then(|c| c.GetAt(0));
        match clock {
            Ok(clock) if clock == ClockIdentifier::TwentyFourHour.name() => ClockIdentifier::TwentyFourHour,
            _ => ClockIdentifier::TwelveHour,
        }
    }

    pub fn user_language() -> Option<String> {
        let tag = GlobalizationPreferences::Languages().and_then(|l| l.GetAt(0));
        tag.ok().map(|t| t.to_string())
    }
}

#[cfg(not(windows))]
mod sys {
    use jiff::ToSpan as _;
    use jiff::civil::{Date, Time};

    use super::{CalendarIdentifier, ClockIdentifier, Fields};

    pub struct Calendar {
        #[cfg(target_family = "wasm")]
        intl: super::intl::Intl,
        #[cfg(not(target_family = "wasm"))]
        _id: CalendarIdentifier,
    }

    // months and years are found by walking: only `fields` knows the calendar
    impl Calendar {
        pub fn new(id: CalendarIdentifier, language: &str) -> Self {
            #[cfg(target_family = "wasm")]
            return Self { intl: super::intl::Intl::new(id, language) };
            #[cfg(not(target_family = "wasm"))]
            {
                _ = language;
                Self { _id: id }
            }
        }

        pub fn fields(&self, date: Date) -> Fields {
            #[cfg(target_family = "wasm")]
            if let Some(fields) = self.intl.fields(date) {
                return fields;
            }
            Fields { era: 0, year: date.year().into(), month: date.month().into(), day: date.day().into() }
        }

        pub fn month_start(&self, date: Date) -> Date {
            date.saturating_sub((self.fields(date).day - 1).days())
        }

        fn next_month(&self, start: Date) -> Date {
            let next = start.saturating_add(27.days());
            (1..=5).map(|n| next.saturating_add(n.days())).find(|d| self.fields(*d).day == 1).unwrap_or(next)
        }

        fn previous_month(&self, start: Date) -> Date {
            self.month_start(start.saturating_sub(1.days()))
        }

        pub fn days_in_month(&self, date: Date) -> i32 {
            let start = self.month_start(date);
            (self.next_month(start) - start).get_days()
        }

        /// `day` of the month starting at `start`, or its last one.
        fn day_of(&self, start: Date, day: i32) -> Date {
            start.saturating_add((day.min(self.days_in_month(start)) - 1).days())
        }

        pub fn add_months(&self, date: Date, months: i32) -> Date {
            let mut start = self.month_start(date);
            for _ in 0..months.unsigned_abs() {
                start = if months > 0 { self.next_month(start) } else { self.previous_month(start) };
            }
            self.day_of(start, self.fields(date).day)
        }

        fn same_year(&self, a: Date, b: Date) -> bool {
            let (a, b) = (self.fields(a), self.fields(b));
            (a.era, a.year) == (b.era, b.year)
        }

        pub fn year_start(&self, date: Date) -> Date {
            let mut start = self.month_start(date);
            loop {
                let before = self.previous_month(start);
                if before == start || !self.same_year(before, date) {
                    return start;
                }
                start = before;
            }
        }

        fn next_year(&self, start: Date) -> Date {
            let mut at = start;
            loop {
                let next = self.next_month(at);
                if next == at || !self.same_year(next, start) {
                    return next;
                }
                at = next;
            }
        }

        pub fn months_in_year(&self, date: Date) -> i32 {
            let mut at = self.year_start(date);
            let mut months = 0;
            loop {
                months += 1;
                let next = self.next_month(at);
                if next == at || !self.same_year(next, date) {
                    return months;
                }
                at = next;
            }
        }

        pub fn add_years(&self, date: Date, years: i32) -> Date {
            let from = self.fields(date);
            let mut start = self.year_start(date);
            for _ in 0..years.unsigned_abs() {
                start = if years > 0 { self.next_year(start) } else { self.year_start(start.saturating_sub(1.days())) };
            }
            let month = self.add_months(start, (from.month - 1).min(self.months_in_year(start) - 1));
            self.day_of(month, from.day)
        }

        #[cfg(target_family = "wasm")]
        pub fn day(&self, date: Date) -> String {
            self.fields(date).day.to_string()
        }

        #[cfg(target_family = "wasm")]
        pub fn month(&self, date: Date, full: bool) -> String {
            self.intl.part(date, "month", if full { "long" } else { "short" })
        }

        #[cfg(target_family = "wasm")]
        pub fn year(&self, date: Date) -> String {
            self.intl.year(date)
        }

        #[cfg(target_family = "wasm")]
        pub fn weekday(&self, date: Date) -> String {
            let text = self.intl.part(date, "weekday", "short");
            // Windows' shortest name has two letters
            text.chars().take(2).collect()
        }

        #[cfg(target_family = "wasm")]
        pub fn format(&self, template: &str, date: Date) -> String {
            self.intl.format(template, date)
        }

        #[cfg(not(target_family = "wasm"))]
        pub fn day(&self, date: Date) -> String {
            date.day().to_string()
        }

        #[cfg(not(target_family = "wasm"))]
        pub fn month(&self, date: Date, full: bool) -> String {
            date.strftime(if full { "%B" } else { "%b" }).to_string()
        }

        #[cfg(not(target_family = "wasm"))]
        pub fn year(&self, date: Date) -> String {
            date.year().to_string()
        }

        #[cfg(not(target_family = "wasm"))]
        pub fn weekday(&self, date: Date) -> String {
            date.strftime("%A").to_string()[..2].to_string()
        }

        #[cfg(not(target_family = "wasm"))]
        pub fn format(&self, template: &str, date: Date) -> String {
            super::english::format(template, date)
        }
    }

    pub fn period(_language: &str, time: Time) -> String {
        if time.hour() < 12 { "AM" } else { "PM" }.to_string()
    }

    pub fn user_clock() -> ClockIdentifier {
        #[cfg(target_family = "wasm")]
        if super::intl::hour12() == Some(false) {
            return ClockIdentifier::TwentyFourHour;
        }
        ClockIdentifier::TwelveHour
    }

    pub fn user_language() -> Option<String> {
        #[cfg(target_family = "wasm")]
        return super::intl::locale();
        #[cfg(not(target_family = "wasm"))]
        None
    }
}

#[cfg(target_family = "wasm")]
mod intl {
    //! `Intl.DateTimeFormat`, every date passed as noon UTC.
    use jiff::civil::Date;
    use js_sys::{Array, Function, Intl::DateTimeFormat, Object, Reflect};
    use wasm_bindgen::{JsCast as _, JsValue};

    use super::{CalendarIdentifier, Fields};

    pub struct Intl {
        locale: String,
        numbers: DateTimeFormat,
        gregorian: bool,
    }

    fn formatter(locale: &str, options: &[(&str, &str)]) -> DateTimeFormat {
        let object = Object::new();
        for (key, value) in options.iter().chain(&[("timeZone", "UTC")]) {
            _ = Reflect::set(&object, &(*key).into(), &(*value).into());
        }
        DateTimeFormat::new(&Array::of1(&locale.into()), &object)
    }

    fn js_date(date: Date) -> JsValue {
        let days = date.duration_since(Date::constant(1970, 1, 1)).as_hours() / 24;
        js_sys::Date::new(&JsValue::from_f64((days as f64 + 0.5) * 86_400_000.)).into()
    }

    fn parts(formatter: &DateTimeFormat, date: Date) -> Vec<(String, String)> {
        let get = |object: &JsValue, key: &str| Reflect::get(object, &key.into()).ok()?.as_string();
        let call = || {
            let call = Reflect::get(formatter, &"formatToParts".into()).ok()?.dyn_into::<Function>().ok()?;
            call.call1(formatter, &js_date(date)).ok()?.dyn_into::<Array>().ok()
        };
        call().map_or(Vec::new(), |list| list.iter().filter_map(|p| Some((get(&p, "type")?, get(&p, "value")?))).collect())
    }

    fn part_of(parts: &[(String, String)], kinds: &[&str]) -> Option<String> {
        kinds.iter().find_map(|kind| parts.iter().find(|(k, _)| k == kind)).map(|(_, v)| v.clone())
    }

    impl Intl {
        pub fn new(id: CalendarIdentifier, language: &str) -> Self {
            let calendar = match id {
                // Intl has no Julian calendar, and Korean years are Gregorian ones
                CalendarIdentifier::Gregorian | CalendarIdentifier::Julian | CalendarIdentifier::Korean => "gregory",
                CalendarIdentifier::Hebrew => "hebrew",
                CalendarIdentifier::Hijri => "islamic-civil",
                CalendarIdentifier::Japanese => "japanese",
                CalendarIdentifier::Persian => "persian",
                CalendarIdentifier::Taiwan => "roc",
                CalendarIdentifier::Thai => "buddhist",
                CalendarIdentifier::UmAlQura => "islamic-umalqura",
            };
            Self {
                locale: format!("{language}-u-ca-{calendar}-nu-latn"),
                numbers: formatter(
                    &format!("en-US-u-ca-{calendar}-nu-latn"),
                    &[("era", "short"), ("year", "numeric"), ("month", "numeric"), ("day", "numeric")],
                ),
                gregorian: calendar == "gregory",
            }
        }

        pub fn fields(&self, date: Date) -> Option<Fields> {
            if self.gregorian {
                return None;
            }
            let parts = parts(&self.numbers, date);
            let number = |kinds: &[&str]| part_of(&parts, kinds)?.parse::<i32>().ok();
            // Hebrew months have names only: count them by hashing the name
            let month = number(&["month"]).or_else(|| Some(part_of(&parts, &["month"])?.bytes().fold(0, |h, b| h * 31 % 9973 + i32::from(b))));
            let era = part_of(&parts, &["era"]).map_or(0, |e| e.bytes().fold(0, |h, b| h * 31 % 9973 + i32::from(b)));
            Some(Fields { era, year: number(&["year", "relatedYear"])?, month: month?, day: number(&["day"])? })
        }

        pub fn part(&self, date: Date, kind: &str, style: &str) -> String {
            part_of(&parts(&formatter(&self.locale, &[(kind, style)]), date), &[kind]).unwrap_or_default()
        }

        pub fn year(&self, date: Date) -> String {
            part_of(&parts(&formatter(&self.locale, &[("year", "numeric")]), date), &["year", "relatedYear"]).unwrap_or_default()
        }

        pub fn format(&self, template: &str, date: Date) -> String {
            if template.contains('{') {
                return self.pattern(template, date);
            }
            let mut options = Vec::new();
            for part in template.split_whitespace() {
                match part {
                    "month" | "month.full" => options.push(("month", "long")),
                    "month.abbreviated" => options.push(("month", "short")),
                    "day" => options.push(("day", "numeric")),
                    "year" | "year.full" => options.push(("year", "numeric")),
                    "dayofweek" | "dayofweek.full" => options.push(("weekday", "long")),
                    "dayofweek.abbreviated" => options.push(("weekday", "short")),
                    _ => {}
                }
            }
            if options.is_empty() {
                options = vec![("year", "numeric"), ("month", "numeric"), ("day", "numeric")];
            }
            parts(&formatter(&self.locale, &options), date).into_iter().map(|(_, text)| text).collect()
        }

        fn pattern(&self, pattern: &str, date: Date) -> String {
            let mut out = String::new();
            let mut rest = pattern;
            while let Some((before, field)) = rest.split_once('{') {
                let Some((field, after)) = field.split_once('}') else {
                    break;
                };
                out += before;
                out += &match field {
                    "day.integer" => self.part(date, "day", "numeric"),
                    "day.integer(2)" => self.part(date, "day", "2-digit"),
                    "dayofweek.full" => self.part(date, "weekday", "long"),
                    "dayofweek.abbreviated" => self.part(date, "weekday", "short"),
                    "month.full" => self.part(date, "month", "long"),
                    "month.abbreviated" => self.part(date, "month", "short"),
                    "month.integer" => self.part(date, "month", "numeric"),
                    "month.integer(2)" => self.part(date, "month", "2-digit"),
                    "year.full" => self.year(date),
                    "year.abbreviated(2)" => self.part(date, "year", "2-digit"),
                    _ => String::new(),
                };
                rest = after;
            }
            out + rest
        }
    }

    pub fn locale() -> Option<String> {
        let options = formatter("default", &[]).resolved_options();
        Reflect::get(&options, &"locale".into()).ok()?.as_string()
    }

    pub fn hour12() -> Option<bool> {
        let options = formatter("default", &[("hour", "numeric")]).resolved_options();
        Reflect::get(&options, &"hour12".into()).ok()?.as_bool()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: Date = Date::constant(2026, 12, 22);

    #[test]
    fn a_gregorian_date_reads_and_moves() {
        let c = Calendar::new(CalendarIdentifier::Gregorian, DEFAULT_LANGUAGE);
        assert_eq!(c.fields(DAY), Fields { era: c.fields(DAY).era, year: 2026, month: 12, day: 22 });
        assert_eq!(c.day_text(DAY), "22");
        assert_eq!(c.month_text(DAY), "December");
        assert_eq!(c.month_short_text(DAY), "Dec");
        assert_eq!(c.year_text(DAY), "2026");
        assert_eq!(c.weekday_short_text(Weekday::Sunday), "Su");
        assert_eq!(c.format("month year", DAY), "December 2026");
        assert_eq!(c.format("{day.integer} ({dayofweek.abbreviated})", DAY), "22 (Tue)");
        assert_eq!(c.month_start(DAY), Date::constant(2026, 12, 1));
        assert_eq!(c.year_start(DAY), Date::constant(2026, 1, 1));
        assert_eq!((c.days_in_month(DAY), c.months_in_year(DAY)), (31, 12));
        assert_eq!(c.add_months(Date::constant(2027, 1, 31), 1), Date::constant(2027, 2, 28));
        assert_eq!(c.add_years(Date::constant(2024, 2, 29), 1), Date::constant(2025, 2, 28));
        assert_eq!(c.add_days(DAY, 10), Date::constant(2027, 1, 1));
        assert_eq!(c.add_months(Date::constant(1900, 3, 1), -1), Date::constant(1900, 2, 1));
    }

    #[cfg(windows)]
    #[test]
    fn every_calendar_walks_its_months() {
        for id in CalendarIdentifier::ALL {
            let c = Calendar::new(id, DEFAULT_LANGUAGE);
            let mut at = c.month_start(DAY);
            for _ in 0..30 {
                let next = c.month_start(c.add_months(at, 1));
                assert_eq!((next - at).get_days(), c.days_in_month(at), "{id:?} {at}");
                assert_eq!(c.fields(next).day, 1, "{id:?} {next}");
                assert!(!c.month_text(at).is_empty() && !c.year_text(at).is_empty());
                at = next;
            }
            eprintln!("{id:?}: {} | {} | {}", c.format("month year", DAY), c.day_text(DAY), c.format("year", DAY));
        }
        let c = Calendar::new(CalendarIdentifier::Gregorian, "fr-FR");
        assert_eq!(c.month_text(DAY), "décembre");
    }

    #[test]
    fn the_clock_has_two_halves() {
        let at = |hour| Time::constant(hour, 0, 0, 0);
        assert_eq!((period_text(DEFAULT_LANGUAGE, at(3)), period_text(DEFAULT_LANGUAGE, at(15))), ("AM".into(), "PM".into()));
        let hours = [0, 1, 12, 13].map(|h| hour_text(h, ClockIdentifier::TwelveHour));
        assert_eq!(hours, ["12", "1", "12", "1"]);
        assert_eq!(hour_text(13, ClockIdentifier::TwentyFourHour), "13");
    }
}
