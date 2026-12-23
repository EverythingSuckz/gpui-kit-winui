//! What a TableView shows, in order: WinUI's shaping pipeline (filter, sort,
//! group, nest) over plain indices and keys.

use std::collections::{HashMap, HashSet};

use gpui_kit::SharedString;

/// Which rows are expanded: a default, and the ones that differ from it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Expansion {
    default: bool,
    except: HashSet<SharedString>,
}

impl Expansion {
    pub fn new(default: bool) -> Self {
        Self { default, except: HashSet::new() }
    }

    pub fn is_expanded(&self, key: &SharedString) -> bool {
        self.default != self.except.contains(key)
    }

    pub fn set(&mut self, key: &SharedString, expanded: bool) {
        if expanded == self.default {
            self.except.remove(key);
        } else {
            self.except.insert(key.clone());
        }
    }

    pub fn set_all(&mut self, expanded: bool) {
        *self = Self::new(expanded);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum RowKind {
    /// A group's header, over this many items.
    Group { count: usize },
    /// Item `index`. `level` counts from 1 in a nested table and is 0 in a flat one.
    Item { index: usize, level: usize },
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    pub key: SharedString,
    pub kind: RowKind,
    pub expandable: bool,
    pub expanded: bool,
    /// The row this one is nested in.
    pub parent: Option<usize>,
}

impl Row {
    pub fn item(&self) -> Option<usize> {
        match self.kind {
            RowKind::Item { index, .. } => Some(index),
            RowKind::Group { .. } => None,
        }
    }

    pub fn level(&self) -> usize {
        match self.kind {
            RowKind::Item { level, .. } => level,
            RowKind::Group { .. } => 0,
        }
    }
}

/// The key a group's header row goes by, apart from any item's.
pub(super) fn group_row_key(group: &str) -> SharedString {
    format!("\u{1}{group}").into()
}

/// The name of the group a header row's key stands for.
pub(super) fn group_name(key: &SharedString) -> SharedString {
    key.strip_prefix('\u{1}').unwrap_or(key).to_string().into()
}

/// Everything the rows come from. Lists are by item index.
pub(super) struct Source<'a> {
    pub keys: &'a [SharedString],
    /// The items the filter lets through; `None` without a filter.
    pub passes: Option<&'a [bool]>,
    /// The item indices, sorted.
    pub order: &'a [usize],
    pub groups: Option<&'a [SharedString]>,
    pub parents: Option<&'a [Option<SharedString>]>,
    pub open_groups: &'a Expansion,
    pub open_rows: &'a Expansion,
}

/// The rows to show. Groups come in the order their first item does; a nested
/// item goes in its root's group, under its parent. Filtering a nested table
/// keeps the ancestors of what matches, and holds them open.
pub(super) fn rows(source: &Source) -> Vec<Row> {
    let nest = Nest::new(source);
    let roots: Vec<usize> = source.order.iter().copied().filter(|&i| nest.is_root(i) && nest.kept[i]).collect();
    let mut out = Vec::with_capacity(roots.len());
    let Some(groups) = source.groups else {
        for root in roots {
            nest.push(root, 1, None, source, &mut out);
        }
        return out;
    };
    let mut names: Vec<&SharedString> = Vec::new();
    let mut members: HashMap<&SharedString, Vec<usize>> = HashMap::new();
    for root in roots {
        members
            .entry(&groups[root])
            .or_insert_with(|| {
                names.push(&groups[root]);
                Vec::new()
            })
            .push(root);
    }
    for name in names {
        let members = &members[name];
        let key = group_row_key(name);
        let expanded = source.open_groups.is_expanded(&key);
        let parent = out.len();
        out.push(Row { key, kind: RowKind::Group { count: members.len() }, expandable: true, expanded, parent: None });
        if expanded {
            for &root in members {
                nest.push(root, 1, Some(parent), source, &mut out);
            }
        }
    }
    out
}

/// Who is under whom.
struct Nest {
    nested: bool,
    parent: Vec<Option<usize>>,
    children: Vec<Vec<usize>>,
    /// Items that pass the filter or have a descendant that does.
    kept: Vec<bool>,
}

impl Nest {
    fn new(source: &Source) -> Self {
        let count = source.keys.len();
        let mut kept = source.passes.map_or_else(|| vec![true; count], <[bool]>::to_vec);
        let Some(parents) = source.parents else {
            return Self { nested: false, parent: vec![None; count], children: Vec::new(), kept };
        };
        let index: HashMap<&SharedString, usize> = source.keys.iter().enumerate().map(|(i, k)| (k, i)).collect();
        // an item whose parent isn't there is a root
        let parent: Vec<Option<usize>> = parents.iter().map(|p| p.as_ref().and_then(|p| index.get(p).copied())).collect();
        let mut children = vec![Vec::new(); count];
        for &i in source.order {
            if let Some(p) = parent[i] {
                children[p].push(i);
            }
        }
        for i in 0..count {
            if source.passes.is_some_and(|passes| passes[i]) {
                let mut at = parent[i];
                while let Some(p) = at.filter(|&p| !kept[p]) {
                    kept[p] = true;
                    at = parent[p];
                }
            }
        }
        Self { nested: true, parent, children, kept }
    }

    fn is_root(&self, item: usize) -> bool {
        self.parent[item].is_none()
    }

    fn push(&self, item: usize, level: usize, parent: Option<usize>, source: &Source, out: &mut Vec<Row>) {
        let key = source.keys[item].clone();
        let expandable = self.nested && self.children[item].iter().any(|&c| self.kept[c]);
        let expanded = expandable && (source.passes.is_some() || source.open_rows.is_expanded(&key));
        let at = out.len();
        let kind = RowKind::Item { index: item, level: if self.nested { level } else { 0 } };
        out.push(Row { key, kind, expandable, expanded, parent });
        if expanded {
            for &child in self.children[item].iter().filter(|&&c| self.kept[c]) {
                self.push(child, level + 1, Some(at), source, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &str) -> SharedString {
        v.to_string().into()
    }

    fn shown(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|r| match r.kind {
                RowKind::Group { count } => format!("[{} {count}]", group_name(&r.key)),
                RowKind::Item { level, .. } => format!("{}{}", "-".repeat(level), r.key),
            })
            .collect()
    }

    #[test]
    fn groups_keep_the_order_of_their_first_items() {
        let keys = ["1", "2", "3", "4"].map(s);
        let groups = ["b", "a", "b", "a"].map(s);
        let mut open = Expansion::new(true);
        open.set(&group_row_key("a"), false);
        let rows = rows(&Source {
            keys: &keys,
            passes: None,
            order: &[3, 2, 1, 0],
            groups: Some(&groups),
            parents: None,
            open_groups: &open,
            open_rows: &Expansion::new(false),
        });
        assert_eq!(shown(&rows), ["[a 2]", "[b 2]", "3", "1"]);
        assert_eq!(rows[2].parent, Some(1));
    }

    #[test]
    fn a_filter_keeps_and_opens_the_ancestors_of_a_match() {
        let keys = ["docs", "projects", "plan", "notes", "music"].map(s);
        let parents = [None, Some(s("docs")), Some(s("projects")), Some(s("docs")), None];
        let closed = Expansion::new(false);
        let mut source = Source {
            keys: &keys,
            passes: None,
            order: &[0, 1, 2, 3, 4],
            groups: None,
            parents: Some(&parents),
            open_groups: &closed,
            open_rows: &closed,
        };
        assert_eq!(shown(&rows(&source)), ["-docs", "-music"]);
        source.passes = Some(&[false, false, true, false, false]);
        assert_eq!(shown(&rows(&source)), ["-docs", "--projects", "---plan"]);
    }

    #[test]
    fn a_missing_parent_makes_a_root_and_a_loop_ends() {
        let keys = ["a", "b", "c"].map(s);
        let parents = [Some(s("gone")), Some(s("c")), Some(s("b"))];
        let open = Expansion::new(true);
        let rows = rows(&Source {
            keys: &keys,
            passes: Some(&[true, true, true]),
            order: &[0, 1, 2],
            groups: None,
            parents: Some(&parents),
            open_groups: &open,
            open_rows: &open,
        });
        assert_eq!(shown(&rows), ["-a"]);
    }
}
