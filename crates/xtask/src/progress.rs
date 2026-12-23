//! `cargo run -p xtask -- progress`: from the gallery's catalog, the pages that have
//! samples and the ones gpui can't support, writes `docs/progress.svg` and the
//! controls list in `README.md`.

use std::fmt::Write as _;

use crate::root;

#[derive(PartialEq)]
enum Status {
    Done,
    Todo,
    Unsupported,
}

struct Group {
    id: String,
    title: String,
    items: Vec<(String, Status)>,
}

const START: &str = "<!-- controls -->";
const END: &str = "<!-- /controls -->";

pub fn generate() {
    let gallery = root().join("crates/gallery/src");
    let read = |f: &str| std::fs::read_to_string(gallery.join(f)).unwrap_or_else(|e| panic!("{f}: {e}"));
    let main = read("main.rs");
    let more = read("more_pages.rs");

    let samples = between(&main, "let samples = match id.as_ref() {", "\n        };");
    let unsupported = between(&more, "Some(match id {", "\n}");
    let (done, unsupported) = (arm_names(samples), arm_names(unsupported));

    let mut groups: Vec<Group> = Vec::new();
    for line in read("catalog.rs").lines() {
        let line = line.trim();
        if line.starts_with("Group {") {
            groups.push(Group { id: field(line, "id"), title: field(line, "title"), items: Vec::new() });
        } else if line.starts_with("Item {") {
            let id = field(line, "id");
            let status = if done.contains(&id) {
                Status::Done
            } else if unsupported.contains(&id) {
                Status::Unsupported
            } else {
                Status::Todo
            };
            groups.last_mut().expect("an item before any group").items.push((field(line, "title"), status));
        }
    }

    let count = |s: &dyn Fn(&Status) -> bool| groups.iter().flat_map(|g| &g.items).filter(|(_, st)| s(st)).count();
    let (done_n, portable_n) = (count(&|s| *s == Status::Done), count(&|s| *s != Status::Unsupported));

    std::fs::write(root().join("docs/progress.svg"), svg(&groups, done_n, portable_n)).unwrap();

    let readme_path = root().join("README.md");
    let readme = std::fs::read_to_string(&readme_path).unwrap();
    let (Some(a), Some(b)) = (readme.find(START), readme.find(END)) else {
        panic!("README.md needs {START} and {END} markers");
    };
    let updated = format!("{}{START}\n{}{}", &readme[..a], list(&groups), &readme[b..]);
    std::fs::write(readme_path, updated).unwrap();
    println!("{done_n} of {portable_n} controls ported");
}

fn between<'a>(text: &'a str, from: &str, to: &str) -> &'a str {
    let a = text.find(from).unwrap_or_else(|| panic!("`{from}` not found")) + from.len();
    let b = a + text[a..].find(to).unwrap_or_else(|| panic!("`{to}` not found"));
    &text[a..b]
}

// the page ids a match's arms name; message strings have spaces, so they drop out
fn arm_names(block: &str) -> Vec<String> {
    let mut names = Vec::new();
    for line in block.lines().map(str::trim).filter(|l| l.starts_with('"') || l.starts_with('|')) {
        let pattern = line.split("=>").next().unwrap();
        for (i, part) in pattern.split('"').enumerate() {
            if i % 2 == 1 && !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric()) {
                names.push(part.to_string());
            }
        }
    }
    names
}

fn field(line: &str, name: &str) -> String {
    let key = format!("{name}: \"");
    let a = line.find(&key).unwrap_or_else(|| panic!("no {name} in {line}")) + key.len();
    line[a..a + line[a..].find('"').unwrap()].to_string()
}

fn list(groups: &[Group]) -> String {
    let mut out = String::from(
        "<details><summary><b>All controls</b></summary>\n\n\
         Generated from the gallery with `cargo run -p xtask -- progress`. \
         \"Not ported\" ones need something gpui doesn't have, like a web engine or media playback, or gpui already has its own way to do them.\n\n",
    );
    for g in groups {
        let done = g.items.iter().filter(|(_, s)| *s == Status::Done).count();
        let portable = g.items.iter().filter(|(_, s)| *s != Status::Unsupported).count();
        writeln!(out, "<details><summary><b>{}</b> &nbsp;{done} / {portable}</summary>\n", g.title).unwrap();
        writeln!(out, "| Control | Status |\n|---|---|").unwrap();
        for (title, status) in &g.items {
            let s = match status {
                Status::Done => "✅ Done",
                Status::Todo => "TODO",
                Status::Unsupported => "Not ported",
            };
            writeln!(out, "| {title} | {s} |").unwrap();
        }
        out.push_str("\n</details>\n");
    }
    out.push_str("\n</details>\n");
    out
}

fn svg(groups: &[Group], done: usize, portable: usize) -> String {
    const LABEL: f32 = 190.;
    const BLOCK: f32 = 14.;
    const GAP: f32 = 4.;
    const ROW: f32 = 24.;
    const TOP: f32 = 52.;
    let rows: Vec<&Group> = groups.iter().filter(|g| g.items.iter().any(|(_, s)| *s != Status::Unsupported)).collect();
    let width = 720.;
    let height = TOP + rows.len() as f32 * ROW + 4.;
    let percent = (done as f32 * 100. / portable.max(1) as f32).round();

    let mut s = String::new();
    writeln!(s, r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 {width} {height}">"#).unwrap();
    // an <img> follows the OS colour scheme, not GitHub's, so one palette must read on both
    s.push_str(
        "<style>text{font-family:'Segoe UI',-apple-system,Helvetica,Arial,sans-serif;fill:#8c959f}\
         .h{font-size:16px;font-weight:600}.l{font-size:13px}.n{font-size:12px}\
         .d,.i{fill:#2B8AE0}.t{fill:#8c959f;fill-opacity:.35}</style>\n",
    );
    writeln!(s, r#"<text class="h" x="0" y="22">{done} of {portable} controls ported ({percent}%)</text>"#).unwrap();
    for (r, g) in rows.iter().enumerate() {
        let y = TOP + r as f32 * ROW;
        // Fluent UI System Icons (MIT, see xtask/icons/LICENSE) stand in for the gallery's Segoe glyphs
        let icon = std::fs::read_to_string(root().join(format!("crates/xtask/icons/{}.svg", g.id)))
            .unwrap_or_else(|e| panic!("icon for {}: {e}", g.id));
        writeln!(s, r#"<g class="i" transform="translate(0 {}) scale(0.8)">"#, y - 1.).unwrap();
        for d in icon.split("d=\"").skip(1) {
            writeln!(s, r#"<path d="{}"/>"#, &d[..d.find('"').unwrap()]).unwrap();
        }
        s.push_str("</g>\n");
        writeln!(s, r#"<text class="l" x="24" y="{}">{}</text>"#, y + 11., g.title.replace('&', "&amp;")).unwrap();
        let mut x = LABEL;
        let (mut d, mut p) = (0, 0);
        // done first, so each row fills from the left
        let mut items: Vec<_> = g.items.iter().filter(|(_, s)| *s != Status::Unsupported).collect();
        items.sort_by_key(|(_, s)| *s != Status::Done);
        for (title, status) in items {
            let class = if *status == Status::Done { "d" } else { "t" };
            writeln!(s, r#"<rect class="{class}" x="{x}" y="{y}" width="{BLOCK}" height="{BLOCK}" rx="3"><title>{title}</title></rect>"#).unwrap();
            x += BLOCK + GAP;
            p += 1;
            d += (*status == Status::Done) as usize;
        }
        writeln!(s, r#"<text class="n" x="{}" y="{}">{d} / {p}</text>"#, x + 6., y + 11.).unwrap();
    }
    s.push_str("</svg>\n");
    s
}
