//! Prints a template's parts, states and animations: `cargo run --example dump_templates -- DefaultToggleSwitchStyle`
use gpui_kit_winui::templates::Template;

fn main() {
    for name in std::env::args().skip(1) {
        let t = Template::get(&name).expect("no such template");
        println!("== {} ({})", t.name, t.target);
        for (p, v) in t.setters {
            println!("  set {p} = {v:?}");
        }
        for (i, p) in t.parts.iter().enumerate() {
            let props: Vec<String> = p
                .props
                .iter()
                .filter(|(k, _)| !k.starts_with("Automation") && *k != "ContentTemplate" && *k != "ContentTransitions")
                .map(|(k, v)| format!("{k}={v:?}"))
                .collect();
            println!("  [{i}] {} <{}> parent={:?} {}", p.name, p.kind, p.parent, props.join(" "));
        }
        for g in t.groups {
            println!("  group {}", g.name);
            for tr in g.transitions {
                println!("    transition {:?}->{:?} {:?}ms anims={}", tr.from, tr.to, tr.duration_ms, tr.anims.len());
                for a in tr.anims {
                    println!("      anim {} {}.{} to={:?} dur={:?} frames={:?}", a.kind, a.part, a.prop, a.to, a.duration_ms, a.frames);
                }
            }
            for s in g.states {
                println!("    state {}", s.name);
                for set in s.sets {
                    println!("      {}.{} = {:?}{}", set.part, set.prop, set.value, if set.at_ms > 0 { format!(" @{}ms", set.at_ms) } else { String::new() });
                }
                for a in s.anims {
                    println!("      anim {} {}.{} from={:?} to={:?} begin={} dur={:?} frames={:?}", a.kind, a.part, a.prop, a.from, a.to, a.begin_ms, a.duration_ms, a.frames);
                }
            }
        }
        for t in t.transitions {
            println!("  transition {}.{} {} {}ms", t.part, t.prop, t.kind, t.duration_ms);
        }
    }
}
