//! `cargo run -p xtask -- generate` regenerates, from the WinUI XAML in
//! `third_party/microsoft-ui-xaml`:
//! - `crates/winui/src/tokens/generated.rs`: theme resources (colours, sizes, glyphs)
//! - `crates/winui/src/templates/generated.rs`: control styles (parts, visual states, transitions)
//!
//! `progress` writes `docs/progress.svg` and the README's controls list from the gallery.

mod progress;
mod templates;

use std::collections::{BTreeMap, BTreeSet};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(crate) const XAML_NS: &str = "http://schemas.microsoft.com/winfx/2006/xaml";

// later files override earlier ones; generic_system.xaml holds the System* resources of generic.xaml
const SOURCES: &[&str] = &[
    "generic_system.xaml",
    "Common_themeresources_any.xaml",
    "Common_themeresources.xaml",
    "CornerRadius_themeresources.xaml",
    "AcrylicBrush_themeresources.xaml",
    "TextControlsCommon_themeresources.xaml",
    "Button_themeresources.xaml",
    "CheckBox_themeresources.xaml",
    "ToggleButton_themeresources.xaml",
    "RadioButton_themeresources.xaml",
    "ToggleSwitch_themeresources.xaml",
    "TextBox_themeresources.xaml",
    "ComboBox_themeresources.xaml",
    "ScrollBar_themeresources.xaml",
    "Expander_themeresources.xaml",
    "NavigationView_themeresources.xaml",
    "TitleBar_themeresources.xaml",
    "MenuFlyout_themeresources.xaml",
    "HyperlinkButton_themeresources.xaml",
    "RepeatButton_themeresources.xaml",
    "FlyoutPresenter_themeresources.xaml",
    "ToolTip_themeresources.xaml",
    "SplitButton_themeresources.xaml",
    "SplitButton.xaml",
    "Slider_themeresources.xaml",
    "RatingControl_themeresources.xaml",
    "RatingControl.xaml",
    "ColorPicker_themeresources.xaml",
    "ColorPicker.xaml",
    "ColorSpectrum.xaml",
    "ListViewItem_themeresources.xaml",
    "GridViewItem_themeresources.xaml",
    "ItemContainer_themeresources.xaml",
    "TreeView_themeresources.xaml",
    "FlipView_themeresources.xaml",
    "RefreshVisualizer_themeresources.xaml",
    "RefreshContainer_themeresources.xaml",
    "InfoBadge_themeresources.xaml",
    "InfoBadge.xaml",
    "InfoBar_themeresources.xaml",
    "InfoBar.xaml",
    "ProgressBar_themeresources.xaml",
    "ProgressBar.xaml",
    "PersonPicture_themeresources.xaml",
    "PersonPicture.xaml",
    "PipsPager_themeresources.xaml",
    "PipsPager.xaml",
    "BreadcrumbBar_themeresources.xaml",
    "BreadcrumbBar.xaml",
    "SelectorBar_themeresources.xaml",
    "SelectorBar.xaml",
    "CommandBar_themeresources.xaml",
    "AppBarButton_themeresources.xaml",
    "AppBarToggleButton_themeresources.xaml",
    "AppBarSeparator_themeresources.xaml",
    "AutoSuggestBox_themeresources.xaml",
    "CommandBarFlyout_themeresources.xaml",
    "CommandBarFlyout.xaml",
    "ContentDialog_themeresources.xaml",
    "PasswordBox_themeresources.xaml",
    "MenuBar_themeresources.xaml",
    "MenuBar.xaml",
    "MenuBarItem.xaml",
    "RadioMenuFlyoutItem_themeresources.xaml",
    "TabView_themeresources.xaml",
    "TabView.xaml",
    "TeachingTip_themeresources.xaml",
    "TeachingTip.xaml",
    "CalendarView_themeresources.xaml",
    "CalendarDatePicker_themeresources.xaml",
    "DateTimePickerFlyout_themeresources.xaml",
    "DatePicker_themeresources.xaml",
    "TimePicker_themeresources.xaml",
    "SplitView_themeresources.xaml",
    "PagerControl_themeresources.xaml",
    "PagerControl.xaml",
    "SwipeControl_themeresources.xaml",
    "SwipeControl.xaml",
    "Pivot_themeresources.xaml",
    "TabularSurfaces_themeresources.xaml",
    "SortIndicator_themeresources.xaml",
    "SortIndicator.xaml",
    "ResizeGripper_themeresources.xaml",
    "ResizeGripper.xaml",
    "TableView_themeresources.xaml",
    "TableView.xaml",
    "AnnotatedScrollBar_themeresources.xaml",
    "AnnotatedScrollBar.xaml",
    "ScrollView_themeresources.xaml",
    "ScrollView.xaml",
    "RichEditBox_themeresources.xaml",
];

const THEMES: &[(&str, &str)] = &[("Default", "dark"), ("Light", "light"), ("HighContrast", "high_contrast")];

#[derive(Clone, Debug)]
pub(crate) enum Raw {
    Color(String),
    Brush { color: String, opacity: f32 },
    Alias(String),
    Gradient { stops: Vec<(f32, String)>, flipped: bool, extent: Option<f32> },
    Radius(String),
    Thickness(String),
    Double(String),
    Text(String),
}

#[derive(Clone, Debug)]
enum Src {
    Argb(u32),
    Accent(&'static str),
    System(String),
}

#[derive(Clone, Debug)]
enum Value {
    Paint(Src, f32),
    Gradient(Vec<(f32, Src, f32)>, bool, Option<f32>),
    Edges([f32; 4]),
    Radius([f32; 4]),
    Number(f32),
    Text(String),
}

#[derive(Default)]
pub(crate) struct Dicts {
    themes: BTreeMap<String, BTreeMap<String, Raw>>,
    global: BTreeMap<String, Raw>,
}

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("generate" | "tokens") => {
            let dicts = tokens();
            templates::generate(&root(), &dicts);
        }
        Some("progress") => progress::generate(),
        Some("extract-generic") => extract_generic(&std::env::args().nth(2).expect("path to dxaml/xcp/dxaml/themes/generic.xaml")),
        _ => {
            eprintln!("usage: cargo run -p xtask -- generate | progress | extract-generic <generic.xaml>");
            std::process::exit(2);
        }
    }
}

pub(crate) fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

pub(crate) fn read_sources(dir: &Path) -> Dicts {
    let mut dicts = Dicts::default();
    for file in SOURCES {
        let text = std::fs::read_to_string(dir.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        // the files start with a BOM, which roxmltree rejects
        let text = text.trim_start_matches('\u{feff}');
        let doc = roxmltree::Document::parse(text).unwrap_or_else(|e| panic!("{file}: {e}"));
        read_dictionary(doc.root_element(), &mut dicts);
    }
    dicts
}

fn tokens() -> Dicts {
    let root = root();
    let dir = root.join("third_party/microsoft-ui-xaml");
    let dicts = read_sources(&dir);

    let mut out = String::new();
    let source = std::fs::read_to_string(dir.join("SOURCE.txt")).unwrap_or_default();
    writeln!(out, "// @generated by `cargo run -p xtask -- tokens`. do not edit.").unwrap();
    for line in source.lines() {
        writeln!(out, "// {line}").unwrap();
    }
    writeln!(out, "\nuse super::{{AccentShade, Gradient, Paint, Resource, Source, SystemColor}};\n").unwrap();

    let mut all_keys = BTreeSet::new();
    let mut unresolved = 0;
    for (xaml, name) in THEMES {
        let mut keys: BTreeSet<&String> = dicts.global.keys().collect();
        keys.extend(dicts.themes.get(*xaml).map(|t| t.keys()).into_iter().flatten());
        let table = name.to_uppercase();
        let mut entries = Vec::new();
        for key in keys {
            match resolve_key(&dicts, xaml, key, 0) {
                Some(value) => {
                    entries.push(format!("    ({key:?}, {}),", emit(&value)));
                    all_keys.insert(key.clone());
                }
                None => {
                    unresolved += 1;
                    if std::env::var_os("XTASK_VERBOSE").is_some() {
                        println!("  unresolved in {xaml}: {key}");
                    }
                }
            }
        }
        // open addressing, laid out here so a lookup is one hash and usually one compare
        let names: Vec<&str> = entries.iter().map(|e| e.split('"').nth(1).unwrap()).collect();
        let mut slots = vec![u16::MAX; (names.len() * 2).next_power_of_two()];
        let mask = slots.len() - 1;
        for (i, key) in names.iter().enumerate() {
            let mut at = fnv1a(key) as usize & mask;
            while slots[at] != u16::MAX {
                at = (at + 1) & mask;
            }
            slots[at] = i as u16;
        }
        writeln!(out, "pub(super) fn {name}(key: &str) -> Option<Resource> {{\n    find({table}, &{table}_SLOTS, key)\n}}\n").unwrap();
        writeln!(out, "#[rustfmt::skip]\nstatic {table}: &[(&str, Resource)] = &[\n{}\n];\n", entries.join("\n")).unwrap();
        let rows: Vec<String> = slots.chunks(24).map(|c| format!("    {},", c.iter().map(|s| s.to_string()).collect::<Vec<_>>().join(", "))).collect();
        writeln!(out, "#[rustfmt::skip]\nstatic {table}_SLOTS: [u16; {}] = [\n{}\n];\n", slots.len(), rows.join("\n")).unwrap();
    }
    writeln!(
        out,
        "fn find(table: &[(&str, Resource)], slots: &[u16], key: &str) -> Option<Resource> {{
    let mask = slots.len() - 1;
    let mut at = fnv1a(key) as usize & mask;
    loop {{
        let (k, value) = table.get(slots[at] as usize)?;
        if *k == key {{
            return Some(*value);
        }}
        at = (at + 1) & mask;
    }}
}}

// must match the xtask's fnv1a, which laid out the slots
fn fnv1a(key: &str) -> u64 {{
    key.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}}
"
    )
    .unwrap();

    writeln!(out, "/// Resource keys, named as in WinUI.\npub mod keys {{").unwrap();
    for key in &all_keys {
        writeln!(out, "    pub const {}: &str = {key:?};", screaming(key)).unwrap();
    }
    writeln!(out, "}}").unwrap();

    let target = root.join("crates/winui/src/tokens/generated.rs");
    std::fs::write(&target, out).unwrap();
    let _ = Command::new("rustfmt").arg("--edition=2024").arg(&target).status();
    println!("wrote {} keys to {} ({unresolved} theme entries skipped: unsupported types)", all_keys.len(), target.display());
    dicts
}

/// Copies the `System*` theme resources out of WinUI's 2 MB generic.xaml.
fn extract_generic(path: &str) {
    let text = std::fs::read_to_string(path).unwrap();
    let text = text.trim_start_matches('\u{feff}');
    let doc = roxmltree::Document::parse(text).unwrap();
    let mut out = String::from(
        "<!-- Copyright (c) Microsoft Corporation. Licensed under the MIT License. -->\n\
         <!-- System* theme resources, and the ones the vendored controls use, extracted from dxaml/xcp/dxaml/themes/generic.xaml by the xtask extract-generic command -->\n\
         <ResourceDictionary xmlns:x=\"http://schemas.microsoft.com/winfx/2006/xaml\" xmlns=\"http://schemas.microsoft.com/winfx/2006/xaml/presentation\">\n  <ResourceDictionary.ThemeDictionaries>\n",
    );
    let themes = doc.root_element().children().find(|n| n.tag_name().name() == "ResourceDictionary.ThemeDictionaries").unwrap();
    // resources the vendored control XAML refers to but doesn't define; the
    // control files' own definitions are newer than the framework's
    let dir = root().join("third_party/microsoft-ui-xaml");
    let sources: Vec<String> = SOURCES
        .iter()
        .filter(|f| **f != "generic_system.xaml")
        .map(|f| std::fs::read_to_string(dir.join(f)).unwrap())
        .collect();
    let (mut top_level, mut themed) = (HashSet::new(), HashSet::new());
    for text in &sources {
        let doc = roxmltree::Document::parse(text.trim_start_matches('\u{feff}')).unwrap();
        for node in doc.root_element().children().filter(|n| n.is_element()) {
            if node.tag_name().name() == "ResourceDictionary.ThemeDictionaries" {
                for theme in node.children().filter(|n| n.is_element()) {
                    let name = theme.attribute((XAML_NS, "Key")).unwrap_or("").to_string();
                    for entry in theme.children().filter(|n| n.is_element()) {
                        if let Some(key) = entry.attribute((XAML_NS, "Key")) {
                            themed.insert((name.clone(), key.to_string()));
                        }
                    }
                }
            } else if let Some(key) = node.attribute((XAML_NS, "Key")) {
                top_level.insert(key.to_string());
            }
        }
    }
    let all = sources.concat();
    let referenced = |theme: &str, key: &str| {
        let used = all.contains(&format!("Resource {key}}}")) || all.contains(&format!("ResourceKey=\"{key}\""));
        used && !top_level.contains(key) && !themed.contains(&(theme.to_string(), key.to_string()))
    };
    let mut count = 0;
    for theme in themes.children().filter(|n| n.is_element()) {
        let name = theme.attribute((XAML_NS, "Key")).unwrap();
        writeln!(out, "    <ResourceDictionary x:Key=\"{name}\">").unwrap();
        for entry in theme.children().filter(|n| n.is_element()) {
            let key = entry.attribute((XAML_NS, "Key")).unwrap_or("");
            let tag = entry.tag_name().name();
            // System* colours, plus the framework fonts and font size control styles refer to
            let keep = (key.starts_with("System") && matches!(tag, "Color" | "SolidColorBrush" | "StaticResource"))
                || tag == "FontFamily"
                || (tag == "Double" && key.ends_with("ThemeFontSize"))
                || (!key.is_empty() && referenced(name, key));
            if keep {
                writeln!(out, "      {}", &text[entry.range()]).unwrap();
                count += 1;
            }
        }
        writeln!(out, "    </ResourceDictionary>").unwrap();
    }
    out.push_str("  </ResourceDictionary.ThemeDictionaries>\n</ResourceDictionary>\n");
    let target = root().join("third_party/microsoft-ui-xaml/generic_system.xaml");
    std::fs::write(&target, out).unwrap();
    println!("wrote {count} entries to {}", target.display());
}

fn read_dictionary(node: roxmltree::Node, dicts: &mut Dicts) {
    for child in node.children().filter(|n| n.is_element()) {
        let tag = child.tag_name().name();
        if tag == "ResourceDictionary.ThemeDictionaries" {
            for theme in child.children().filter(|n| n.is_element()) {
                let Some(name) = theme.attribute((XAML_NS, "Key")) else { continue };
                let entries = dicts.themes.entry(name.to_string()).or_default();
                for entry in theme.children().filter(|n| n.is_element()) {
                    if let Some((key, raw)) = read_entry(entry) {
                        entries.insert(key, raw);
                    }
                }
            }
        } else if let Some((key, raw)) = read_entry(child) {
            dicts.global.insert(key, raw);
        }
    }
}

fn read_entry(node: roxmltree::Node) -> Option<(String, Raw)> {
    let key = node.attribute((XAML_NS, "Key"))?.to_string();
    let text = || node.text().unwrap_or("").trim().to_string();
    let raw = match node.tag_name().name() {
        "Color" => Raw::Color(text()),
        "SolidColorBrush" => Raw::Brush {
            color: node.attribute("Color")?.to_string(),
            opacity: node.attribute("Opacity").map_or(1., |o| o.parse().unwrap()),
        },
        "StaticResource" => Raw::Alias(node.attribute("ResourceKey")?.to_string()),
        // gpui can't blur what's behind a window; WinUI shows the fallback colour
        // too whenever transparency effects are off
        "AcrylicBrush" => Raw::Brush { color: node.attribute("FallbackColor")?.to_string(), opacity: 1. },
        "LinearGradientBrush" => {
            let stops = node
                .descendants()
                .filter(|n| n.tag_name().name() == "GradientStop")
                .map(|n| (n.attribute("Offset").unwrap().parse().unwrap(), n.attribute("Color").unwrap().to_string()))
                .collect();
            let flipped = node
                .descendants()
                .any(|n| n.tag_name().name() == "ScaleTransform" && n.attribute("ScaleY") == Some("-1"));
            // "Absolute" gradients end a fixed number of pixels in; that's the elevation edge
            let extent = (node.attribute("MappingMode") == Some("Absolute"))
                .then(|| node.attribute("EndPoint").and_then(|p| p.split(',').nth(1)).and_then(|y| y.trim().parse().ok()))
                .flatten();
            Raw::Gradient { stops, flipped, extent }
        }
        "CornerRadius" => Raw::Radius(text()),
        "Thickness" => Raw::Thickness(text()),
        "Double" | "GridLength" => Raw::Double(text()),
        // x:String holds glyphs and animation timings; the rest are names and enums
        "String" | "FontFamily" | "BackgroundSizing" | "Boolean" => Raw::Text(node.text().unwrap_or("").trim().to_string()),
        _ => return None,
    };
    Some((key, raw))
}

pub(crate) fn lookup<'a>(dicts: &'a Dicts, theme: &str, key: &str) -> Option<&'a Raw> {
    dicts.themes.get(theme).and_then(|t| t.get(key)).or_else(|| dicts.global.get(key))
}

fn resolve_key(dicts: &Dicts, theme: &str, key: &str, depth: u8) -> Option<Value> {
    assert!(depth < 32, "reference cycle at {key}");
    if let Some(shade) = accent_shade(key) {
        return Some(Value::Paint(Src::Accent(shade), 1.));
    }
    // SystemColor*Color, and the SystemColor*ColorBrush brushes the framework adds for them
    if let Some(name) =
        key.strip_prefix("SystemColor").and_then(|k| k.strip_suffix("ColorBrush").or_else(|| k.strip_suffix("Color")))
    {
        return Some(Value::Paint(Src::System(name.to_string()), 1.));
    }
    let raw = lookup(dicts, theme, key)?;
    // high contrast fills plain colour keys with a #FF0000 placeholder; the real
    // value is on the matching brush
    if theme == "HighContrast" && matches!(raw, Raw::Color(v) if v.eq_ignore_ascii_case("#FF0000")) {
        let brush = format!("{key}Brush");
        return dicts.themes[theme].contains_key(&brush).then(|| resolve_key(dicts, theme, &brush, depth + 1)).flatten();
    }
    match raw {
        Raw::Color(text) => resolve_value(dicts, theme, text, depth + 1),
        Raw::Brush { color, opacity } => match resolve_value(dicts, theme, color, depth + 1)? {
            Value::Paint(src, inner) => Some(Value::Paint(src, inner * opacity)),
            _ => None,
        },
        Raw::Alias(target) => resolve_key(dicts, theme, target, depth + 1),
        Raw::Gradient { stops, flipped, extent } => {
            let stops = stops
                .iter()
                .map(|(offset, color)| match resolve_value(dicts, theme, color, depth + 1)? {
                    Value::Paint(src, opacity) => Some((*offset, src, opacity)),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            Some(Value::Gradient(stops, *flipped, *extent))
        }
        Raw::Radius(text) => Some(Value::Radius(four(text)?)),
        Raw::Thickness(text) => Some(Value::Edges(four(text)?)),
        Raw::Double(text) => text.parse().ok().map(Value::Number),
        Raw::Text(text) => Some(Value::Text(text.clone())),
    }
}

fn resolve_value(dicts: &Dicts, theme: &str, value: &str, depth: u8) -> Option<Value> {
    let value = value.trim();
    if let Some(hex) = value.strip_prefix('#') {
        let n = u32::from_str_radix(hex, 16).ok()?;
        let argb = match hex.len() {
            6 => 0xff00_0000 | n,
            8 => n,
            _ => return None,
        };
        return Some(Value::Paint(Src::Argb(argb), 1.));
    }
    match value {
        "Transparent" => return Some(Value::Paint(Src::Argb(0x00ff_ffff), 1.)),
        "White" => return Some(Value::Paint(Src::Argb(0xffff_ffff), 1.)),
        "Black" => return Some(Value::Paint(Src::Argb(0xff00_0000), 1.)),
        _ => {}
    }
    let inner = value.strip_prefix('{')?.strip_suffix('}')?;
    let key = inner.strip_prefix("ThemeResource ").or_else(|| inner.strip_prefix("StaticResource "))?;
    resolve_key(dicts, theme, key.trim(), depth)
}

fn accent_shade(key: &str) -> Option<&'static str> {
    Some(match key {
        "SystemAccentColor" => "Base",
        "SystemAccentColorLight1" => "Light1",
        "SystemAccentColorLight2" => "Light2",
        "SystemAccentColorLight3" => "Light3",
        "SystemAccentColorDark1" => "Dark1",
        "SystemAccentColorDark2" => "Dark2",
        "SystemAccentColorDark3" => "Dark3",
        _ => return None,
    })
}

fn four(text: &str) -> Option<[f32; 4]> {
    let parts: Vec<f32> = text.split(',').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    match parts[..] {
        [a] => Some([a; 4]),
        [h, v] => Some([h, v, h, v]),
        [a, b, c, d] => Some([a, b, c, d]),
        _ => None,
    }
}

fn emit_paint(src: &Src, opacity: f32) -> String {
    let src = match src {
        Src::Argb(argb) => format!("Source::Argb(0x{argb:08x})"),
        Src::Accent(shade) => format!("Source::Accent(AccentShade::{shade})"),
        Src::System(name) => format!("Source::System(SystemColor::{name})"),
    };
    format!("Paint {{ source: {src}, opacity: {opacity:?} }}")
}

// the generated tokens' slot hash; generated.rs has a copy
fn fnv1a(key: &str) -> u64 {
    key.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

fn emit(value: &Value) -> String {
    match value {
        Value::Paint(src, opacity) => format!("Resource::Paint({})", emit_paint(src, *opacity)),
        Value::Gradient(stops, flipped, extent) => {
            let stops: Vec<String> =
                stops.iter().map(|(offset, src, opacity)| format!("({offset:?}, {})", emit_paint(src, *opacity))).collect();
            format!(
                "Resource::Gradient(Gradient {{ stops: &[{}], flipped: {flipped}, extent: {extent:?} }})",
                stops.join(", ")
            )
        }
        Value::Edges(e) => format!("Resource::Edges([{:?}, {:?}, {:?}, {:?}])", e[0], e[1], e[2], e[3]),
        Value::Radius(r) => format!("Resource::Radius([{:?}, {:?}, {:?}, {:?}])", r[0], r[1], r[2], r[3]),
        Value::Number(n) => format!("Resource::Number({n:?})"),
        Value::Text(t) => format!("Resource::Text({t:?})"),
    }
}

pub(crate) fn screaming(key: &str) -> String {
    let mut out = String::new();
    let mut prev: Option<char> = None;
    for c in key.chars() {
        if c.is_ascii_uppercase() && prev.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit()) {
            out.push('_');
        }
        out.push(c.to_ascii_uppercase());
        prev = Some(c);
    }
    out
}
