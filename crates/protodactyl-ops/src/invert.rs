use std::collections::{BTreeMap, BTreeSet};

use protodactyl_model::{Node, Project, Screen};
use serde_json::{Map, Value};

use crate::op::Op;

fn put_for(project: &Project, path: &str) -> Option<Op> {
    match path {
        "protodactyl.json" => Some(Op::ManifestPut {
            manifest: project.manifest.clone(),
        }),
        "tokens.json" => Some(Op::TokensPut {
            tokens: project.tokens.to_json(),
        }),
        "flows.json" => Some(Op::FlowsPut {
            flows: project.flows.clone(),
        }),
        _ => {
            if let Some(id) = path
                .strip_prefix("components/")
                .and_then(|rest| rest.strip_suffix(".json"))
            {
                return project
                    .components
                    .get(id)
                    .map(|component| Op::ComponentPut {
                        component: component.clone(),
                    });
            }
            let id = path
                .strip_prefix("screens/")
                .and_then(|rest| rest.strip_suffix(".json"))?;
            project.screens.get(id).map(|screen| Op::ScreenPut {
                screen: screen.clone(),
            })
        }
    }
}

fn rank(path: &str) -> u8 {
    match path {
        "protodactyl.json" => 0,
        "tokens.json" => 1,
        _ if path.starts_with("components/") => 2,
        _ if path.starts_with("screens/") => 3,
        _ => 4,
    }
}

pub fn invert(before: &Project, after: &Project) -> Vec<Op> {
    let old: BTreeMap<String, Vec<u8>> = before.files();
    let new: BTreeMap<String, Vec<u8>> = after.files();
    let mut restore: Vec<&String> = old
        .iter()
        .filter(|(path, bytes)| new.get(*path) != Some(*bytes))
        .map(|(path, _)| path)
        .collect();
    restore.sort_by_key(|path| (rank(path), (*path).clone()));
    let mut ops: Vec<Op> = restore
        .into_iter()
        .filter_map(|path| put_for(before, path))
        .collect();
    let created = |prefix: &str| -> Vec<String> {
        new.keys()
            .filter(|path| !old.contains_key(*path))
            .filter_map(|path| {
                path.strip_prefix(prefix)
                    .and_then(|rest| rest.strip_suffix(".json"))
                    .map(str::to_string)
            })
            .collect()
    };
    ops.extend(
        created("screens/")
            .into_iter()
            .map(|id| Op::ScreenRm { id, cascade: false }),
    );
    ops.extend(
        created("components/")
            .into_iter()
            .map(|id| Op::ComponentRm { id }),
    );
    ops
}

struct Slot {
    parent: Option<String>,
    index: usize,
    fields: Map<String, Value>,
}

fn flatten(node: &Node, parent: Option<&str>, index: usize, out: &mut BTreeMap<String, Slot>) {
    let mut fields = match serde_json::to_value(node) {
        Ok(Value::Object(map)) => map,
        _ => Map::new(),
    };
    fields.remove("children");
    out.insert(
        node.id.as_str().to_string(),
        Slot {
            parent: parent.map(str::to_string),
            index,
            fields,
        },
    );
    for (i, child) in node.children.iter().enumerate() {
        flatten(child, Some(node.id.as_str()), i, out);
    }
}

fn slots(screen: &Screen) -> BTreeMap<String, Slot> {
    let mut out = BTreeMap::new();
    flatten(&screen.root, None, 0, &mut out);
    out
}

fn screen_shell(screen: &Screen) -> Option<Map<String, Value>> {
    let Value::Object(mut map) = serde_json::to_value(screen).ok()? else {
        return None;
    };
    map.remove("root");
    map.remove("annotations");
    Some(map)
}

const SETTABLE_SHELL: [&str; 5] = ["name", "device", "mode", "notes", "statusBar"];

fn narrow_shell(id: &str, before: &Screen, after: &Screen, current: &Screen) -> Option<Option<Op>> {
    let (b, a, c) = (
        screen_shell(before)?,
        screen_shell(after)?,
        screen_shell(current)?,
    );
    let keys: BTreeSet<&String> = b.keys().chain(a.keys()).collect();
    let mut set = BTreeMap::new();
    for key in keys {
        let (bv, av) = (b.get(key), a.get(key));
        if bv == av {
            continue;
        }
        if !SETTABLE_SHELL.contains(&key.as_str()) {
            return None;
        }
        let cv = c.get(key);
        if cv == bv {
            continue;
        }
        if cv != av {
            return None;
        }
        set.insert(key.clone(), bv.cloned().unwrap_or(Value::Null));
    }
    Some((!set.is_empty()).then(|| Op::ScreenSet {
        screen: id.to_string(),
        set,
    }))
}

fn note_texts(screen: &Screen) -> BTreeMap<&str, Vec<&str>> {
    let mut out: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for note in &screen.annotations {
        out.entry(note.target.as_str())
            .or_default()
            .push(note.text.as_str());
    }
    out
}

struct NoteOps {
    removes: Vec<Op>,
    adds: Vec<(String, String)>,
}

fn narrow_notes(id: &str, before: &Screen, after: &Screen, current: &Screen) -> Option<NoteOps> {
    let (b, a, c) = (note_texts(before), note_texts(after), note_texts(current));
    let targets: BTreeSet<&str> = b.keys().chain(a.keys()).copied().collect();
    let none: Vec<&str> = Vec::new();
    let mut out = NoteOps {
        removes: Vec::new(),
        adds: Vec::new(),
    };
    for target in targets {
        let (bv, av, cv) = (
            b.get(target).unwrap_or(&none),
            a.get(target).unwrap_or(&none),
            c.get(target).unwrap_or(&none),
        );
        if bv == av || cv == bv {
            continue;
        }
        let mut gone: Vec<Option<&str>> = bv.iter().map(|text| Some(*text)).collect();
        let mut added: Vec<&str> = Vec::new();
        for text in av {
            match gone.iter().position(|slot| *slot == Some(*text)) {
                Some(at) => gone[at] = None,
                None => added.push(text),
            }
        }
        let mut kept: Vec<&str> = cv.clone();
        for text in added {
            let at = kept.iter().position(|kept_text| *kept_text == text)?;
            kept.remove(at);
        }
        kept.extend(gone.into_iter().flatten());
        if &kept == cv {
            continue;
        }
        if !cv.is_empty() {
            out.removes.push(Op::AnnotationRm {
                screen: id.to_string(),
                target: target.to_string(),
            });
        }
        for text in kept {
            out.adds.push((target.to_string(), text.to_string()));
        }
    }
    Some(out)
}

#[derive(Default)]
struct Restore {
    set: BTreeMap<String, Value>,
    unset: Vec<String>,
}

fn restore_fields(
    path: &str,
    before: Option<&Value>,
    after: Option<&Value>,
    current: Option<&Value>,
    out: &mut Restore,
) -> Option<()> {
    if before == after || current == before {
        return Some(());
    }
    if let (Some(Value::Object(b)), Some(Value::Object(a)), Some(Value::Object(c))) =
        (before, after, current)
    {
        let keys: BTreeSet<&String> = b.keys().chain(a.keys()).chain(c.keys()).collect();
        if keys.iter().all(|key| !key.contains('.')) {
            for key in keys {
                let sub = if path.is_empty() {
                    key.to_string()
                } else {
                    format!("{path}.{key}")
                };
                restore_fields(&sub, b.get(key), a.get(key), c.get(key), out)?;
            }
            return Some(());
        }
    }
    if current != after {
        return None;
    }
    match before {
        Some(value) => {
            out.set.insert(path.to_string(), value.clone());
        }
        None => out.unset.push(path.to_string()),
    }
    Some(())
}

fn children_of(slots: &BTreeMap<String, Slot>, parent: &str) -> Vec<String> {
    let mut kids: Vec<(&usize, &String)> = slots
        .iter()
        .filter(|(_, slot)| slot.parent.as_deref() == Some(parent))
        .map(|(id, slot)| (&slot.index, id))
        .collect();
    kids.sort();
    kids.into_iter().map(|(_, id)| id.clone()).collect()
}

fn anchor(
    slots: &BTreeMap<String, Slot>,
    other: &BTreeMap<String, Slot>,
    key: &str,
) -> Option<(String, Vec<String>)> {
    let parent = slots.get(key)?.parent.clone()?;
    let preceding = children_of(slots, &parent)
        .into_iter()
        .take_while(|kid| kid != key)
        .filter(|kid| other.contains_key(kid))
        .collect();
    Some((parent, preceding))
}

fn narrow_screen(
    id: &str,
    before: &Screen,
    after: &Screen,
    current: &Screen,
    ops: &mut Vec<Op>,
) -> Option<()> {
    let shell = narrow_shell(id, before, after, current)?;
    let notes = narrow_notes(id, before, after, current)?;
    ops.extend(notes.removes);
    ops.extend(shell);
    let b = slots(before);
    let a = slots(after);
    let c = slots(current);
    let screen = id.to_string();

    let removed: Vec<&String> = b.keys().filter(|key| !a.contains_key(*key)).collect();
    let added: Vec<&String> = a.keys().filter(|key| !b.contains_key(*key)).collect();

    let common: Vec<&String> = b.keys().filter(|key| a.contains_key(*key)).collect();

    let mut placements: Vec<(String, usize, String, Option<Node>)> = Vec::new();
    for key in &removed {
        let slot = &b[*key];
        let parent = slot.parent.as_deref()?;
        if a.contains_key(parent) {
            let node = before.root.find(key)?;
            if node.walk().any(|n| a.contains_key(n.id.as_str())) {
                return None;
            }
            if c.contains_key(*key) || !c.contains_key(parent) {
                return None;
            }
            placements.push((
                parent.to_string(),
                slot.index,
                (*key).clone(),
                Some(node.clone()),
            ));
        }
    }
    for key in &common {
        let (bs, as_) = (&b[*key], &a[*key]);
        if bs.parent != as_.parent {
            let cs = c.get(*key)?;
            if cs.parent == bs.parent {
                continue;
            }
            if cs.parent != as_.parent {
                return None;
            }
            let parent = bs.parent.as_deref()?;
            if !c.contains_key(parent) && !removed.iter().any(|r| r.as_str() == parent) {
                return None;
            }
            placements.push((parent.to_string(), bs.index, (*key).clone(), None));
        }
    }
    placements.sort_by(|x, y| (&x.0, x.1).cmp(&(&y.0, y.1)));
    let moved_back: BTreeSet<String> = placements
        .iter()
        .filter(|p| p.3.is_none())
        .map(|p| p.2.clone())
        .collect();

    let mut lists: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (parent, index, key, node) in placements {
        let preceding: Vec<String> = children_of(&b, &parent).into_iter().take(index).collect();
        if node.is_none() {
            let old = c.get(&key)?.parent.clone()?;
            let list = lists
                .entry(old.clone())
                .or_insert_with(|| children_of(&c, &old));
            list.retain(|kid| kid != &key);
        }
        let list = lists
            .entry(parent.clone())
            .or_insert_with(|| children_of(&c, &parent));
        let at = preceding
            .iter()
            .rev()
            .find_map(|kid| list.iter().position(|s| s == kid))
            .map_or(0, |pos| pos + 1);
        list.insert(at, key.clone());
        ops.push(match node {
            Some(node) => Op::NodeAdd {
                screen: screen.clone(),
                parent,
                node,
                index: Some(at),
            },
            None => Op::NodeMv {
                screen: screen.clone(),
                id: key,
                parent,
                index: Some(at),
            },
        });
    }

    let stable: BTreeSet<&String> = common
        .iter()
        .copied()
        .filter(|key| {
            b[*key].parent == a[*key].parent
                && c.get(*key).map(|s| &s.parent) == Some(&b[*key].parent)
        })
        .collect();
    let parents: BTreeSet<&String> = stable
        .iter()
        .filter_map(|key| b[*key].parent.as_ref())
        .collect();
    for parent in parents {
        let order = |map: &BTreeMap<String, Slot>| -> Vec<String> {
            children_of(map, parent)
                .into_iter()
                .filter(|kid| stable.contains(kid))
                .collect()
        };
        let want = order(&b);
        if want == order(&a) {
            continue;
        }
        if order(&a) != order(&c) {
            return None;
        }
        let mut sim = lists
            .entry(parent.clone())
            .or_insert_with(|| children_of(&c, parent))
            .clone();
        for (k, kid) in want.iter().enumerate() {
            let positions: Vec<usize> = sim
                .iter()
                .enumerate()
                .filter(|(_, s)| stable.contains(s))
                .map(|(i, _)| i)
                .collect();
            let target = positions[k];
            if &sim[target] == kid {
                continue;
            }
            let from = sim.iter().position(|s| s == kid)?;
            let moved = sim.remove(from);
            sim.insert(target, moved);
            ops.push(Op::NodeMv {
                screen: screen.clone(),
                id: kid.clone(),
                parent: parent.clone(),
                index: Some(target),
            });
        }
        lists.insert(parent.clone(), sim);
    }

    for key in &common {
        let (bs, as_) = (&b[*key], &a[*key]);
        if bs.fields == as_.fields {
            continue;
        }
        let cs = c.get(*key)?;
        let (bv, av, cv) = (
            Value::Object(bs.fields.clone()),
            Value::Object(as_.fields.clone()),
            Value::Object(cs.fields.clone()),
        );
        let mut out = Restore::default();
        restore_fields("", Some(&bv), Some(&av), Some(&cv), &mut out)?;
        let Restore { set, unset } = out;
        if !set.is_empty() {
            ops.push(Op::NodeSet {
                screen: screen.clone(),
                id: (*key).clone(),
                set,
            });
        }
        if !unset.is_empty() {
            ops.push(Op::NodeUnset {
                screen: screen.clone(),
                id: (*key).clone(),
                keys: unset,
            });
        }
    }

    let (after_notes, current_notes) = (note_texts(after), note_texts(current));
    for key in &added {
        let slot = &a[*key];
        let parent = slot.parent.as_deref()?;
        if a.contains_key(parent) && !b.contains_key(parent) {
            continue;
        }
        if c.contains_key(*key) {
            if anchor(&a, &c, key) != anchor(&c, &a, key) {
                return None;
            }
            let mut stack: Vec<String> = vec![(*key).clone()];
            while let Some(node) = stack.pop() {
                if node != **key && moved_back.contains(&node) {
                    continue;
                }
                if !added.iter().any(|x| **x == node) {
                    return None;
                }
                let (seen_after, seen_now) = (a.get(&node)?, c.get(&node)?);
                if seen_after.fields != seen_now.fields
                    || children_of(&a, &node) != children_of(&c, &node)
                    || after_notes.get(node.as_str()) != current_notes.get(node.as_str())
                {
                    return None;
                }
                stack.extend(children_of(&c, &node));
            }
            ops.push(Op::NodeRm {
                screen: screen.clone(),
                id: (*key).clone(),
                cascade: false,
            });
        }
    }
    for (target, text) in notes.adds {
        if !c.contains_key(&target) && !removed.iter().any(|r| **r == target) {
            return None;
        }
        ops.push(Op::AnnotationAdd {
            screen: screen.clone(),
            target,
            text,
        });
    }
    Some(())
}

pub fn narrow_inverse(before: &Project, after: &Project, current: &Project) -> Option<Vec<Op>> {
    let old = before.files();
    let new = after.files();
    let paths: BTreeSet<&String> = old.keys().chain(new.keys()).collect();
    let mut ops = Vec::new();
    for path in paths {
        if old.get(path) == new.get(path) {
            continue;
        }
        let id = path
            .strip_prefix("screens/")
            .and_then(|rest| rest.strip_suffix(".json"))?;
        narrow_screen(
            id,
            before.screens.get(id)?,
            after.screens.get(id)?,
            current.screens.get(id)?,
            &mut ops,
        )?;
    }
    Some(ops)
}
