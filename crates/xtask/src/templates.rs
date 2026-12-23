//! Control styles: each `Style`'s setters, and its `ControlTemplate` flattened
//! into named parts, visual states and property transitions. Values stay
//! symbolic (resource keys, template bindings) so they resolve against the
//! active theme at run time.

use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use roxmltree::Node;

use crate::{Dicts, Raw, XAML_NS, lookup, screaming};

const SOURCES: &[&str] = &[
    "Button_themeresources.xaml",
    "CheckBox_themeresources.xaml",
    "ToggleButton_themeresources.xaml",
    "RadioButton_themeresources.xaml",
    "ToggleSwitch_themeresources.xaml",
    "TextBox_themeresources.xaml",
    "ComboBox_themeresources.xaml",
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

#[derive(Debug)]
enum Val {
    Res(String),
    Bind(String),
    Lit(String),
    Unsupported(String),
}

struct Part {
    name: String,
    kind: String,
    parent: Option<usize>,
    props: Vec<(String, Val)>,
}

struct Set {
    part: String,
    prop: String,
    value: Val,
    at_ms: u32,
}

struct KeyFrame {
    at_ms: u32,
    value: Val,
    spline: Option<[f32; 4]>,
    kind: String,
}

struct Anim {
    kind: String,
    part: String,
    prop: String,
    from: Option<Val>,
    to: Option<Val>,
    begin_ms: u32,
    duration_ms: Option<u32>,
    frames: Vec<KeyFrame>,
}

struct State {
    name: String,
    sets: Vec<Set>,
    anims: Vec<Anim>,
}

struct VisualTransition {
    from: Option<String>,
    to: Option<String>,
    duration_ms: Option<u32>,
    anims: Vec<Anim>,
}

struct Group {
    name: String,
    states: Vec<State>,
    transitions: Vec<VisualTransition>,
}

struct Transition {
    part: String,
    prop: String,
    kind: String,
    duration_ms: u32,
}

struct Style {
    name: String,
    target: String,
    based_on: Option<String>,
    setters: Vec<(String, Val)>,
    parts: Vec<Part>,
    groups: Vec<Group>,
    transitions: Vec<Transition>,
}

struct Ctx<'a> {
    dicts: &'a Dicts,
    skipped: Vec<String>,
}

pub(crate) fn generate(root: &Path, dicts: &Dicts) {
    let dir = root.join("third_party/microsoft-ui-xaml");
    let mut ctx = Ctx { dicts, skipped: Vec::new() };
    let mut styles = Vec::new();
    let mut defaults = Vec::new();
    for file in SOURCES {
        let text = std::fs::read_to_string(dir.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        let text = text.trim_start_matches('\u{feff}');
        let doc = roxmltree::Document::parse(text).unwrap_or_else(|e| panic!("{file}: {e}"));
        for node in doc.root_element().children().filter(|n| n.tag_name().name() == "Style") {
            // controls:SplitButton names the same type as SplitButton
            let target = node.attribute("TargetType").unwrap_or("").rsplit(':').next().unwrap_or("").to_string();
            let based_on = node.attribute("BasedOn").map(|b| match val(b) {
                Val::Res(k) => k,
                other => panic!("BasedOn {other:?}"),
            });
            // TabView.xaml keys some styles by x:Name
            match node.attribute((XAML_NS, "Key")).or_else(|| node.attribute((XAML_NS, "Name"))) {
                Some(key) => styles.push(read_style(&mut ctx, node, key, target, based_on)),
                // an implicit style names the default style of its target type
                None => match based_on {
                    Some(based_on) => defaults.push((target, based_on)),
                    // or is it (MenuFlyoutSeparator): name it as WinUI's keyed defaults are
                    None => {
                        let key = format!("Default{target}Style");
                        defaults.push((target.clone(), key.clone()));
                        styles.push(read_style(&mut ctx, node, &key, target, None));
                    }
                },
            }
        }
    }

    let mut out = String::new();
    let source = std::fs::read_to_string(dir.join("SOURCE.txt")).unwrap_or_default();
    writeln!(out, "// @generated by `cargo run -p xtask -- generate`. do not edit.").unwrap();
    for line in source.lines() {
        writeln!(out, "// {line}").unwrap();
    }
    writeln!(out, "#![allow(unused_imports)]").unwrap();
    writeln!(
        out,
        "\nuse super::Value::*;\nuse super::{{Anim, Group, KeyFrame, Part, Set, State, Template, Transition, VisualTransition}};\n"
    )
    .unwrap();
    writeln!(out, "pub(super) static TEMPLATES: &[Template] = &[").unwrap();
    for style in &styles {
        emit_style(&mut out, style);
    }
    writeln!(out, "];\n").unwrap();
    writeln!(out, "/// The default style of each control type, as its implicit style names it.").unwrap();
    writeln!(out, "pub(super) static DEFAULT_STYLES: &[(&str, &str)] = &[").unwrap();
    for (target, style) in &defaults {
        writeln!(out, "    ({target:?}, {style:?}),").unwrap();
    }
    writeln!(out, "];\n").unwrap();
    writeln!(out, "/// Style names, as in WinUI.\npub mod styles {{").unwrap();
    for style in &styles {
        writeln!(out, "    pub const {}: &str = {:?};", screaming(&style.name), style.name).unwrap();
    }
    writeln!(out, "}}").unwrap();

    let target = root.join("crates/winui/src/templates/generated.rs");
    std::fs::write(&target, out).unwrap();
    let _ = Command::new("rustfmt").arg("--edition=2024").arg(&target).status();
    println!("wrote {} styles to {}", styles.len(), target.display());
    for skipped in &ctx.skipped {
        println!("  skipped: {skipped}");
    }
}

fn read_style(ctx: &mut Ctx, node: Node, name: &str, target: String, based_on: Option<String>) -> Style {
    let mut style =
        Style { name: name.into(), target, based_on, setters: vec![], parts: vec![], groups: vec![], transitions: vec![] };
    for setter in node.children().filter(|n| n.tag_name().name() == "Setter") {
        let prop = setter.attribute("Property").unwrap();
        if prop == "Template" {
            let template = setter
                .descendants()
                .find(|n| n.tag_name().name() == "ControlTemplate")
                .expect("Template setter without a ControlTemplate");
            for root in elements(template) {
                read_part(ctx, &mut style, root, None);
            }
        } else if let Some(value) = setter.attribute("Value") {
            style.setters.push((prop.into(), val(value)));
        } else {
            ctx.skipped.push(format!("{name}: setter {prop} with an element value"));
        }
    }
    style
}

fn elements<'a, 'i>(node: Node<'a, 'i>) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children().filter(|n| n.is_element())
}

fn read_part(ctx: &mut Ctx, style: &mut Style, node: Node, parent: Option<usize>) {
    let kind = node.tag_name().name().to_string();
    let index = style.parts.len();
    let name = node.attribute((XAML_NS, "Name")).map_or_else(|| format!("{kind}#{index}"), str::to_string);
    let props = node
        .attributes()
        .filter(|a| a.namespace() != Some(XAML_NS) && !a.name().starts_with("xmlns"))
        .map(|a| (a.name().to_string(), val(a.value())))
        .collect();
    style.parts.push(Part { name: name.clone(), kind: kind.clone(), parent, props });

    for child in elements(node) {
        let tag = child.tag_name().name();
        match tag.split_once('.') {
            None => read_part(ctx, style, child, Some(index)),
            Some((_, "VisualStateGroups")) => {
                for group in elements(child) {
                    style.groups.push(read_group(ctx, &style.name, group));
                }
            }
            Some((_, prop)) if prop.ends_with("Transition") => {
                for transition in elements(child) {
                    let duration = transition.attribute("Duration").and_then(|d| duration_ms(ctx.dicts, d)).unwrap_or(0);
                    style.transitions.push(Transition {
                        part: name.clone(),
                        prop: prop.trim_end_matches("Transition").into(),
                        kind: transition.tag_name().name().into(),
                        duration_ms: duration,
                    });
                }
            }
            // template-local resources (TextBox's delete button style, ...) aren't parts
            Some((_, "Resources")) => ctx.skipped.push(format!("{}: {} resources", style.name, name)),
            Some((_, prop @ ("ColumnDefinitions" | "RowDefinitions"))) => {
                let sizes: Vec<&str> =
                    elements(child).map(|d| d.attribute("Width").or(d.attribute("Height")).unwrap_or("*")).collect();
                style.parts[index].props.push((prop.into(), Val::Lit(sizes.join(","))));
                // states resize named columns (ColorPicker's RgbTextLabelColumn, ...)
                for definition in elements(child).filter(|d| d.attribute((XAML_NS, "Name")).is_some()) {
                    read_part(ctx, style, definition, Some(index));
                }
            }
            // element-valued properties (an icon's fallback source, ...) become child parts
            Some((_, prop)) => {
                for value in elements(child) {
                    let at = style.parts.len();
                    read_part(ctx, style, value, Some(index));
                    style.parts[at].props.push(("$slot".into(), Val::Lit(prop.into())));
                }
            }
        }
    }
}

fn read_group(ctx: &mut Ctx, style: &str, node: Node) -> Group {
    let mut group =
        Group { name: node.attribute((XAML_NS, "Name")).unwrap_or("").into(), states: vec![], transitions: vec![] };
    for child in elements(node) {
        match child.tag_name().name() {
            "VisualState" => group.states.push(read_state(ctx, style, child)),
            "VisualStateGroup.Transitions" => {
                for t in elements(child) {
                    group.transitions.push(VisualTransition {
                        from: t.attribute("From").map(Into::into),
                        to: t.attribute("To").map(Into::into),
                        duration_ms: t.attribute("GeneratedDuration").and_then(|d| duration_ms(ctx.dicts, d)),
                        anims: elements(t)
                            .filter(|n| n.tag_name().name() == "Storyboard")
                            .flat_map(|sb| read_storyboard(ctx, style, sb).1)
                            .collect(),
                    });
                }
            }
            other => ctx.skipped.push(format!("{style}: {other} in a visual state group")),
        }
    }
    group
}

fn read_state(ctx: &mut Ctx, style: &str, node: Node) -> State {
    let mut state = State { name: node.attribute((XAML_NS, "Name")).unwrap_or("").into(), sets: vec![], anims: vec![] };
    for child in elements(node) {
        match child.tag_name().name() {
            "Storyboard" => {
                let (sets, anims) = read_storyboard(ctx, style, child);
                state.sets.extend(sets);
                state.anims.extend(anims);
            }
            "VisualState.Setters" => {
                for setter in elements(child) {
                    let target = setter.attribute("Target").unwrap();
                    let (part, prop) = target.split_once('.').unwrap();
                    state.sets.push(Set {
                        part: part.into(),
                        prop: property_path(prop),
                        value: val(setter.attribute("Value").unwrap_or("")),
                        at_ms: 0,
                    });
                }
            }
            "VisualState.StateTriggers" => {}
            other => ctx.skipped.push(format!("{style}: {other} in a visual state")),
        }
    }
    state
}

fn read_storyboard(ctx: &mut Ctx, style: &str, node: Node) -> (Vec<Set>, Vec<Anim>) {
    let mut sets = Vec::new();
    let mut anims = Vec::new();
    for anim in elements(node) {
        let kind = anim.tag_name().name();
        let part = anim.attribute("Storyboard.TargetName").unwrap_or("").to_string();
        let prop = anim.attribute("Storyboard.TargetProperty").map(property_path).unwrap_or_default();
        if kind == "ObjectAnimationUsingKeyFrames" {
            // discrete object frames are plain property sets at a time offset
            for frame in elements(anim) {
                // <DiscreteObjectKeyFrame.Value><Visibility>Visible</Visibility></...>
                let element_value = || {
                    let holder = elements(frame).find(|n| n.tag_name().name().ends_with(".Value"))?;
                    let value = elements(holder).next()?;
                    Some(Val::Lit(value.text()?.trim().to_string()))
                };
                let value = frame.attribute("Value").map(val).or_else(element_value).unwrap_or_else(|| {
                    ctx.skipped.push(format!("{style}: element-valued key frame on {part}.{prop}"));
                    Val::Unsupported(String::new())
                });
                let at_ms = frame.attribute("KeyTime").and_then(|k| duration_ms(ctx.dicts, k)).unwrap_or(0);
                sets.push(Set { part: part.clone(), prop: prop.clone(), value, at_ms });
            }
            continue;
        }
        let frames = elements(anim)
            .map(|frame| KeyFrame {
                at_ms: frame.attribute("KeyTime").and_then(|k| duration_ms(ctx.dicts, k)).unwrap_or(0),
                value: val(frame.attribute("Value").unwrap_or("")),
                spline: frame.attribute("KeySpline").and_then(|s| spline(ctx.dicts, s)),
                kind: frame.tag_name().name().into(),
            })
            .collect();
        anims.push(Anim {
            kind: kind.into(),
            part,
            prop,
            from: anim.attribute("From").map(val),
            to: anim.attribute("To").map(val),
            begin_ms: anim.attribute("BeginTime").and_then(|b| duration_ms(ctx.dicts, b)).unwrap_or(0),
            duration_ms: anim.attribute("Duration").and_then(|d| duration_ms(ctx.dicts, d)),
            frames,
        });
    }
    (sets, anims)
}

/// `(Border.Background).(SolidColorBrush.Color)` → `Background.Color`;
/// `(controls:AnimatedIcon.State)` keeps its owner → `AnimatedIcon.State`.
fn property_path(path: &str) -> String {
    if !path.contains('(') {
        return path.to_string();
    }
    let segments: Vec<&str> = path.split(['(', ')']).map(|s| s.trim_matches('.')).filter(|s| !s.is_empty()).collect();
    if let [single] = segments[..] {
        return single.rsplit_once(':').map_or(single, |(_, s)| s).to_string();
    }
    segments.iter().map(|s| s.rsplit('.').next().unwrap()).collect::<Vec<_>>().join(".")
}

fn val(text: &str) -> Val {
    let text = text.trim();
    let Some(inner) = text.strip_prefix('{').and_then(|t| t.strip_suffix('}')) else {
        return Val::Lit(text.into());
    };
    let (ext, arg) = inner.split_once(' ').unwrap_or((inner, ""));
    let arg = arg.trim();
    match ext {
        "ThemeResource" | "StaticResource" => Val::Res(arg.into()),
        "TemplateBinding" => Val::Bind(arg.into()),
        "Binding" if arg.contains("TemplatedParent") && !arg.starts_with("TemplateSettings") => {
            Val::Bind(arg.split(',').next().unwrap().trim().into())
        }
        _ => Val::Unsupported(text.into()),
    }
}

fn text_resource(dicts: &Dicts, value: &str) -> Option<String> {
    match val(value) {
        Val::Lit(t) => Some(t),
        Val::Res(key) => match lookup(dicts, "Default", &key)? {
            Raw::Text(t) | Raw::Double(t) => Some(t.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// `0:0:0.083`, `00:00:00.167` or a resource holding one → milliseconds.
fn duration_ms(dicts: &Dicts, value: &str) -> Option<u32> {
    let text = text_resource(dicts, value)?;
    let mut seconds = 0.;
    for part in text.split(':') {
        seconds = seconds * 60. + part.trim().parse::<f64>().ok()?;
    }
    Some((seconds * 1000.).round() as u32)
}

fn spline(dicts: &Dicts, value: &str) -> Option<[f32; 4]> {
    let text = text_resource(dicts, value)?;
    let n: Vec<f32> = text.split([',', ' ']).filter(|s| !s.is_empty()).map(|s| s.parse().ok()).collect::<Option<_>>()?;
    n.try_into().ok()
}

fn emit_val(v: &Val) -> String {
    match v {
        Val::Res(k) => format!("Res({k:?})"),
        Val::Bind(p) => format!("Bind({p:?})"),
        Val::Lit(l) => format!("Lit({l:?})"),
        Val::Unsupported(u) => format!("Unsupported({u:?})"),
    }
}

fn emit_opt(v: &Option<Val>) -> String {
    v.as_ref().map_or("None".into(), |v| format!("Some({})", emit_val(v)))
}

fn emit_anim(out: &mut String, a: &Anim) {
    write!(
        out,
        "Anim {{ kind: {:?}, part: {:?}, prop: {:?}, from: {}, to: {}, begin_ms: {}, duration_ms: {:?}, frames: &[",
        a.kind,
        a.part,
        a.prop,
        emit_opt(&a.from),
        emit_opt(&a.to),
        a.begin_ms,
        a.duration_ms
    )
    .unwrap();
    for f in &a.frames {
        write!(
            out,
            "KeyFrame {{ kind: {:?}, at_ms: {}, value: {}, spline: {:?} }},",
            f.kind,
            f.at_ms,
            emit_val(&f.value),
            f.spline
        )
        .unwrap();
    }
    write!(out, "] }},").unwrap();
}

fn emit_style(out: &mut String, s: &Style) {
    write!(out, "Template {{ name: {:?}, target: {:?}, based_on: {:?}, setters: &[", s.name, s.target, s.based_on).unwrap();
    for (prop, v) in &s.setters {
        write!(out, "({prop:?}, {}),", emit_val(v)).unwrap();
    }
    write!(out, "], parts: &[").unwrap();
    for p in &s.parts {
        write!(out, "Part {{ name: {:?}, kind: {:?}, parent: {:?}, props: &[", p.name, p.kind, p.parent).unwrap();
        for (prop, v) in &p.props {
            write!(out, "({prop:?}, {}),", emit_val(v)).unwrap();
        }
        write!(out, "] }},").unwrap();
    }
    write!(out, "], groups: &[").unwrap();
    for g in &s.groups {
        write!(out, "Group {{ name: {:?}, states: &[", g.name).unwrap();
        for st in &g.states {
            write!(out, "State {{ name: {:?}, sets: &[", st.name).unwrap();
            for set in &st.sets {
                write!(
                    out,
                    "Set {{ part: {:?}, prop: {:?}, value: {}, at_ms: {} }},",
                    set.part,
                    set.prop,
                    emit_val(&set.value),
                    set.at_ms
                )
                .unwrap();
            }
            write!(out, "], anims: &[").unwrap();
            for a in &st.anims {
                emit_anim(out, a);
            }
            write!(out, "] }},").unwrap();
        }
        write!(out, "], transitions: &[").unwrap();
        for t in &g.transitions {
            write!(out, "VisualTransition {{ from: {:?}, to: {:?}, duration_ms: {:?}, anims: &[", t.from, t.to, t.duration_ms)
                .unwrap();
            for a in &t.anims {
                emit_anim(out, a);
            }
            write!(out, "] }},").unwrap();
        }
        write!(out, "] }},").unwrap();
    }
    write!(out, "], transitions: &[").unwrap();
    for t in &s.transitions {
        write!(
            out,
            "Transition {{ part: {:?}, prop: {:?}, kind: {:?}, duration_ms: {} }},",
            t.part, t.prop, t.kind, t.duration_ms
        )
        .unwrap();
    }
    writeln!(out, "] }},").unwrap();
}
