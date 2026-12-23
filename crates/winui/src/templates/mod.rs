//! WinUI control styles as data, generated from microsoft-ui-xaml.
//!
//! A [`Template`] is a WinUI `Style`: its property setters, the parts of its
//! `ControlTemplate`, the visual states that restyle those parts, and the
//! property transitions that animate between them. Controls lay their parts
//! out by hand and ask a [`Look`] what each part looks like in the current
//! state, so colours, sizes and timings always come from WinUI itself.
//!
//! Anything the generated data gets wrong, or that an app wants different,
//! is overridden without forking the control:
//! - per instance, with the control's `override_part` builder;
//! - for every instance, with [`override_style`];
//! - wholesale, by writing a control from scratch against [`Look`] and [`Template`].

mod generated;

pub use generated::styles;

use std::collections::HashMap;

use gpui_kit::{App, Global, Hsla, Pixels, SharedString, px};

use crate::tokens::{WinUiTheme, Resource, Stroke};
use crate::visual::Ease;

/// A property value as written in the XAML.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    /// `{ThemeResource Key}` / `{StaticResource Key}`.
    Res(&'static str),
    /// `{TemplateBinding Property}`: the control's own property.
    Bind(&'static str),
    /// A literal, as written.
    Lit(&'static str),
    /// A markup extension the generator doesn't understand; never resolves.
    Unsupported(&'static str),
}

/// A named element of a control template.
#[derive(Debug)]
pub struct Part {
    pub name: &'static str,
    /// The XAML element type, e.g. `ContentPresenter`, `Rectangle`.
    pub kind: &'static str,
    /// Index of the parent part in [`Template::parts`].
    pub parent: Option<u16>,
    pub props: &'static [(&'static str, Value)],
}

/// A property a visual state sets, `at_ms` after the state is entered.
#[derive(Debug)]
pub struct Set {
    pub part: &'static str,
    pub prop: &'static str,
    pub value: Value,
    pub at_ms: u32,
}

#[derive(Debug)]
pub struct KeyFrame {
    pub kind: &'static str,
    pub at_ms: u32,
    pub value: Value,
    pub spline: Option<[f32; 4]>,
}

/// A storyboard animation (`DoubleAnimation`, `ColorAnimationUsingKeyFrames`,
/// theme animations, ...).
#[derive(Debug)]
pub struct Anim {
    pub kind: &'static str,
    pub part: &'static str,
    pub prop: &'static str,
    pub from: Option<Value>,
    pub to: Option<Value>,
    pub begin_ms: u32,
    pub duration_ms: Option<u32>,
    pub frames: &'static [KeyFrame],
}

#[derive(Debug)]
pub struct State {
    pub name: &'static str,
    pub sets: &'static [Set],
    pub anims: &'static [Anim],
}

#[derive(Debug)]
pub struct VisualTransition {
    pub from: Option<&'static str>,
    pub to: Option<&'static str>,
    pub duration_ms: Option<u32>,
    pub anims: &'static [Anim],
}

/// A set of mutually exclusive states (`CommonStates`, `CheckStates`, ...).
#[derive(Debug)]
pub struct Group {
    pub name: &'static str,
    pub states: &'static [State],
    pub transitions: &'static [VisualTransition],
}

/// An implicit property animation, like `ContentPresenter.BackgroundTransition`.
#[derive(Debug)]
pub struct Transition {
    pub part: &'static str,
    pub prop: &'static str,
    pub kind: &'static str,
    pub duration_ms: u32,
}

/// A WinUI `Style` with its `ControlTemplate`.
#[derive(Debug)]
pub struct Template {
    pub name: &'static str,
    pub target: &'static str,
    pub based_on: Option<&'static str>,
    pub setters: &'static [(&'static str, Value)],
    pub parts: &'static [Part],
    pub groups: &'static [Group],
    pub transitions: &'static [Transition],
}

impl Template {
    pub fn get(name: &str) -> Option<&'static Template> {
        generated::TEMPLATES.iter().find(|t| t.name == name)
    }

    /// The style WinUI applies to `target` (`"Button"`, `"CheckBox"`) by default.
    pub fn default_for(target: &str) -> Option<&'static Template> {
        let name = generated::DEFAULT_STYLES.iter().find(|(t, _)| *t == target)?.1;
        Self::get(name)
    }

    pub fn all() -> &'static [Template] {
        generated::TEMPLATES
    }

    pub fn part(&self, name: &str) -> Option<&'static Part> {
        self.parts.iter().find(|p| p.name == name)
    }

    pub fn state(&self, name: &str) -> Option<&'static State> {
        self.groups.iter().flat_map(|g| g.states).find(|s| s.name == name)
    }

    /// The duration of the implicit transition on `part.prop`, if it has one.
    pub fn transition(&self, part: &str, prop: &str) -> Option<u32> {
        self.transitions.iter().find(|t| t.part == part && t.prop == prop).map(|t| t.duration_ms)
    }

    /// A style property, with XAML's precedence: this style, its `BasedOn`
    /// chain, then the control type's default style, which still applies
    /// underneath an explicit style.
    fn setter(&self, prop: &str) -> Option<Value> {
        self.own_setter(prop).or_else(|| {
            Template::default_for(self.target).filter(|d| d.name != self.name).and_then(|d| d.own_setter(prop))
        })
    }

    fn own_setter(&self, prop: &str) -> Option<Value> {
        self.setters
            .iter()
            .find(|(p, _)| *p == prop)
            .map(|(_, v)| *v)
            .or_else(|| self.based_on.and_then(Template::get).and_then(|base| base.own_setter(prop)))
    }
}

/// A replacement for one property of one part.
#[derive(Clone, Debug, PartialEq)]
pub enum Override {
    /// Read a different theme resource, so the value still follows the theme.
    Resource(SharedString),
    Color(Hsla),
    Number(f32),
    Text(SharedString),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct OverrideKey {
    state: Option<SharedString>,
    part: SharedString,
    prop: SharedString,
}

/// Property overrides for a template. `state: None` applies in every state
/// and beats the template's own state setters; a named state beats that.
/// Use the part name [`CONTROL`] for the control's own properties, the ones
/// parts reach through `{TemplateBinding}`.
#[derive(Clone, Debug, Default)]
pub struct Overrides {
    values: HashMap<OverrideKey, Override>,
}

/// Part name for a control's own properties (`Background`, `Padding`, ...).
pub const CONTROL: &str = "";

impl Overrides {
    pub fn set(
        &mut self,
        state: Option<&str>,
        part: impl Into<SharedString>,
        prop: impl Into<SharedString>,
        value: Override,
    ) -> &mut Self {
        let key = OverrideKey { state: state.map(|s| s.to_string().into()), part: part.into(), prop: prop.into() };
        self.values.insert(key, value);
        self
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }

    fn get(&self, state: Option<&str>, part: &str, prop: &str) -> Option<&Override> {
        if self.values.is_empty() {
            return None;
        }
        let key = OverrideKey { state: state.map(|s| s.to_string().into()), part: part.to_string().into(), prop: prop.to_string().into() };
        self.values.get(&key)
    }
}

#[derive(Default)]
struct GlobalOverrides(HashMap<&'static str, Overrides>);

impl Global for GlobalOverrides {}

/// Changes a style for every control that uses it, e.g. to make all accent
/// buttons pill-shaped:
///
/// ```ignore
/// override_style(styles::ACCENT_BUTTON_STYLE, cx, |o| {
///     o.set(None, CONTROL, "CornerRadius", Override::Number(16.));
/// });
/// ```
pub fn override_style(style: &'static str, cx: &mut App, f: impl FnOnce(&mut Overrides)) {
    let globals = cx.default_global::<GlobalOverrides>();
    f(globals.0.entry(style).or_default());
    cx.refresh_windows();
}

/// A resolved value: a theme resource, or a literal from the XAML or an override.
#[derive(Clone, Debug, PartialEq)]
pub enum Resolved {
    Resource(SharedString),
    Literal(&'static str),
    Override(Override),
}

/// What a template looks like in a given set of active states.
///
/// It copies what it needs from the app, so controls can keep reading it
/// while they update their own state.
pub struct Look<'a> {
    pub template: &'static Template,
    pub theme: WinUiTheme,
    states: Vec<&'static str>,
    instance: Option<&'a Overrides>,
    global: Option<Overrides>,
}

impl<'a> Look<'a> {
    pub fn new(template: &'static Template, states: &[&str], instance: Option<&'a Overrides>, cx: &App) -> Self {
        // keep only states the template has; later groups win, as in XAML
        let states = states.iter().filter_map(|s| template.state(s).map(|st| st.name)).collect();
        let global = cx.try_global::<GlobalOverrides>().and_then(|g| g.0.get(template.name)).cloned();
        Self { template, theme: WinUiTheme::global(cx).clone(), states, instance, global }
    }

    pub fn states(&self) -> &[&'static str] {
        &self.states
    }

    fn overridden(&self, part: &str, prop: &str) -> Option<Override> {
        for overrides in [self.instance, self.global.as_ref()].into_iter().flatten() {
            for state in self.states.iter().rev() {
                if let Some(o) = overrides.get(Some(state), part, prop) {
                    return Some(o.clone());
                }
            }
            if let Some(o) = overrides.get(None, part, prop) {
                return Some(o.clone());
            }
        }
        None
    }

    /// The value of `part.prop`: overrides, then the active states' setters,
    /// then the part's own value, following `{TemplateBinding}` to the style.
    pub fn value(&self, part: &str, prop: &str) -> Option<Resolved> {
        if let Some(o) = self.overridden(part, prop) {
            return Some(Resolved::Override(o));
        }
        for state in self.states.iter().rev() {
            let state = self.template.state(state)?;
            if let Some(set) = state.sets.iter().rev().find(|s| s.part == part && s.prop == prop) {
                return self.resolve(set.value);
            }
            // a storyboard animation holds its final value while the state is active
            if let Some(value) = animation(state, part, prop).and_then(|a| a.to.or_else(|| a.frames.last().map(|f| f.value))) {
                return self.resolve(value);
            }
        }
        let own = if part == CONTROL {
            self.template.setter(prop)
        } else {
            self.template.part(part)?.props.iter().find(|(p, _)| *p == prop).map(|(_, v)| *v)
        };
        self.resolve(own?)
    }

    fn resolve(&self, value: Value) -> Option<Resolved> {
        match value {
            Value::Res(key) => Some(Resolved::Resource(key.into())),
            Value::Lit(text) => Some(Resolved::Literal(text)),
            Value::Bind(prop) => self.value(CONTROL, prop),
            Value::Unsupported(_) => None,
        }
    }

    fn resource(&self, part: &str, prop: &str) -> Option<Result<Resource, Resolved>> {
        Some(match self.value(part, prop)? {
            Resolved::Resource(key) => Ok(self.theme.resource(&key)?),
            other => Err(other),
        })
    }

    /// How long the active states take to animate `part.prop` to its value,
    /// and with what curve. Zero when they set it outright.
    pub fn timing(&self, part: &str, prop: &str) -> (u32, Ease) {
        for state in self.states.iter().rev() {
            let Some(state) = self.template.state(state) else { continue };
            if state.sets.iter().any(|s| s.part == part && s.prop == prop) {
                return (0, Ease::Linear);
            }
            if let Some(a) = animation(state, part, prop) {
                let last = a.frames.last();
                let ms = a.begin_ms + last.map(|f| f.at_ms).or(a.duration_ms).unwrap_or(0);
                let ease = last.and_then(|f| f.spline).map(Ease::Bezier).unwrap_or(Ease::Linear);
                return (ms, ease);
            }
        }
        (0, Ease::Linear)
    }

    /// `Opacity`, which XAML defaults to 1.
    pub fn opacity(&self, part: &str) -> f32 {
        self.number(part, "Opacity").unwrap_or(1.)
    }

    pub fn color(&self, part: &str, prop: &str) -> Hsla {
        self.stroke(part, prop).color
    }

    /// A brush as a [`Stroke`]: gradient borders keep their elevation edge.
    pub fn stroke(&self, part: &str, prop: &str) -> Stroke {
        let color = match self.resource(part, prop) {
            Some(Ok(Resource::Paint(paint))) => self.theme.paint(paint),
            Some(Ok(Resource::Gradient(_))) => {
                let Some(Resolved::Resource(key)) = self.value(part, prop) else { unreachable!() };
                return self.theme.stroke(&key);
            }
            Some(Err(Resolved::Override(Override::Color(c)))) => c,
            Some(Err(Resolved::Override(Override::Resource(key)))) => return self.theme.stroke(&key),
            Some(Err(Resolved::Literal(text))) => parse_color(text).unwrap_or_default(),
            _ => Hsla::transparent_black(),
        };
        Stroke { color, edge: color, edge_at_bottom: false }
    }

    pub fn number(&self, part: &str, prop: &str) -> Option<f32> {
        match self.resource(part, prop)? {
            Ok(Resource::Number(n)) => Some(n),
            Ok(Resource::Radius(r) | Resource::Edges(r)) => Some(r[0]),
            Err(Resolved::Override(Override::Number(n))) => Some(n),
            Err(Resolved::Override(Override::Resource(key))) => match self.theme.resource(&key)? {
                Resource::Number(n) => Some(n),
                Resource::Radius(r) | Resource::Edges(r) => Some(r[0]),
                _ => None,
            },
            Err(Resolved::Literal(text)) => text.trim().parse().ok(),
            _ => None,
        }
    }

    pub fn px(&self, part: &str, prop: &str) -> Pixels {
        px(self.number(part, prop).unwrap_or(0.))
    }

    /// A thickness as left, top, right, bottom.
    pub fn edges(&self, part: &str, prop: &str) -> [Pixels; 4] {
        let raw = match self.resource(part, prop) {
            Some(Ok(Resource::Edges(e))) => Some(e),
            Some(Ok(Resource::Number(n))) | Some(Err(Resolved::Override(Override::Number(n)))) => Some([n; 4]),
            Some(Err(Resolved::Override(Override::Resource(key)))) => match self.theme.resource(&key) {
                Some(Resource::Edges(e)) => Some(e),
                _ => None,
            },
            Some(Err(Resolved::Literal(text))) => parse_edges(text),
            Some(Err(Resolved::Override(Override::Text(text)))) => parse_edges(&text),
            _ => None,
        };
        raw.unwrap_or([0.; 4]).map(px)
    }

    pub fn text(&self, part: &str, prop: &str) -> Option<SharedString> {
        match self.resource(part, prop)? {
            Ok(Resource::Text(t)) => Some(t.into()),
            Err(Resolved::Literal(t)) => Some(t.into()),
            Err(Resolved::Override(Override::Text(t))) => Some(t),
            Err(Resolved::Override(Override::Resource(key))) => match self.theme.resource(&key)? {
                Resource::Text(t) => Some(t.into()),
                _ => None,
            },
            _ => None,
        }
    }
}

/// The animation of `part.prop` in `state`, including `ColorAnimation`s that
/// target a brush's colour (`Fill.Color`).
fn animation(state: &'static State, part: &str, prop: &str) -> Option<&'static Anim> {
    state
        .anims
        .iter()
        .rev()
        .find(|a| a.part == part && (a.prop == prop || a.prop.strip_suffix(".Color") == Some(prop)))
}

fn parse_color(text: &str) -> Option<Hsla> {
    let text = text.trim();
    if text == "Transparent" {
        return Some(Hsla::transparent_black());
    }
    let hex = text.strip_prefix('#')?;
    let n = u32::from_str_radix(hex, 16).ok()?;
    let argb = if hex.len() == 6 { 0xff00_0000 | n } else { n };
    Some(
        gpui_kit::Rgba {
            r: ((argb >> 16) & 0xff) as f32 / 255.,
            g: ((argb >> 8) & 0xff) as f32 / 255.,
            b: (argb & 0xff) as f32 / 255.,
            a: (argb >> 24) as f32 / 255.,
        }
        .into(),
    )
}

/// XAML thickness: `1`, `h,v` or `l,t,r,b`.
fn parse_edges(text: &str) -> Option<[f32; 4]> {
    let n: Vec<f32> = text.split(',').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    match n[..] {
        [a] => Some([a; 4]),
        [h, v] => Some([h, v, h, v]),
        [l, t, r, b] => Some([l, t, r, b]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::{AccentPalette, SystemColors, ThemeVariant};

    #[test]
    fn states_only_target_parts_their_template_has() {
        for t in Template::all() {
            for state in t.groups.iter().flat_map(|g| g.states) {
                for set in state.sets {
                    assert!(t.part(set.part).is_some(), "{}.{}: no part {}", t.name, state.name, set.part);
                }
            }
        }
    }

    #[test]
    fn every_resource_a_state_sets_resolves_in_every_theme() {
        // not in the vendored XAML, or not a number the generator reads
        let elsewhere = [
            "CalendarDatePickerLeftHeaderMargin",
            "CalendarDatePickerLeftHeaderMaxWidth",
            "DateTimeFlyoutBorderThickness",
            "PivotHeaderItemCharacterSpacing",
            "TableViewDefaultGroupHeaderContentTemplate",
            "TextStyleLargeFontSize",
        ];
        let mut missing = Vec::new();
        for variant in [ThemeVariant::Light, ThemeVariant::Dark, ThemeVariant::HighContrast] {
            let theme = WinUiTheme {
                variant,
                accent: AccentPalette::WINDOWS_DEFAULT,
                system: SystemColors::HIGH_CONTRAST_BLACK,
                font_family: "Segoe UI".into(),
                resources: Default::default(),
            };
            for t in Template::all() {
                let values = t.groups.iter().flat_map(|g| g.states).flat_map(|s| s.sets).map(|s| s.value);
                let objects = ["ContextFlyout", "ItemInfo", "SelectionFlyout", "SystemBackdrop"];
                let setters = t.setters.iter().filter(|(p, _)| !objects.contains(p)).map(|(_, v)| *v);
                for value in values.chain(setters) {
                    if let Value::Res(key) = value
                        // a style of another control, not a resource
                        && !key.ends_with("Style")
                        // weights have no token
                        && !key.ends_with("FontWeight")
                        && !elsewhere.contains(&key)
                        && theme.resource(key).is_none()
                    {
                        missing.push(format!("{variant:?} {}: {key}", t.name));
                    }
                }
            }
        }
        assert!(missing.is_empty(), "{missing:#?}");
    }

    #[test]
    fn controls_get_winui_defaults() {
        assert_eq!(Template::default_for("Button").unwrap().name, styles::DEFAULT_BUTTON_STYLE);
        assert_eq!(Template::default_for("CheckBox").unwrap().name, styles::DEFAULT_CHECK_BOX_STYLE);
        let button = Template::get(styles::DEFAULT_BUTTON_STYLE).unwrap();
        assert_eq!(button.transition("ContentPresenter", "Background"), Some(83));
    }
}

#[cfg(test)]
mod precedence_tests {
    use super::*;

    #[test]
    fn explicit_styles_fall_back_to_the_default_style() {
        // AccentButtonStyle sets colours only; padding and font size come from DefaultButtonStyle
        let accent = Template::get(styles::ACCENT_BUTTON_STYLE).unwrap();
        assert_eq!(accent.setter("Padding"), Some(Value::Res("ButtonPadding")));
        assert_eq!(accent.setter("FontSize"), Some(Value::Res("ControlContentThemeFontSize")));
        assert_eq!(accent.setter("Background"), Some(Value::Res("AccentButtonBackground")));
    }

    #[test]
    fn storyboards_give_values_and_timings() {
        let switch = Template::get(styles::DEFAULT_TOGGLE_SWITCH_STYLE).unwrap();
        let hover = switch.state("PointerOver").unwrap();
        let frame = animation(hover, "SwitchKnobOff", "Width").unwrap().frames.last().unwrap();
        assert_eq!((frame.at_ms, frame.value, frame.spline), (83, Value::Lit("14"), Some([0., 0., 0., 1.])));
        assert!(animation(hover, "OuterBorder", "Fill").is_some());
        let radio = Template::get(styles::DEFAULT_RADIO_BUTTON_STYLE).unwrap();
        let checked = radio.state("Checked").unwrap();
        assert_eq!(animation(checked, "CheckGlyph", "Opacity").unwrap().to, Some(Value::Lit("1")));
    }
}
