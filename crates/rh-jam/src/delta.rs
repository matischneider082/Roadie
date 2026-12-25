//! Small differences between two versions of a JSON document.
//!
//! The document guests keep is `{ "project": Project, "view": GuestView }`. Edits are applied in
//! order, each to the result of the one before.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

/// One change. `path` leads from the top of the document to a place in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Edit {
    /// Put this value there, whether or not there was one.
    Set {
        path: Vec<Step>,
        #[cfg_attr(feature = "ts", ts(type = "unknown"))]
        value: Value,
    },
    /// Take a key out of an object.
    Remove { path: Vec<Step> },
    /// In the list at `path`, take out `remove` items from index `at` on and put `insert` there.
    Splice {
        path: Vec<Step>,
        at: u32,
        remove: u32,
        #[cfg_attr(feature = "ts", ts(type = "Array<unknown>"))]
        insert: Vec<Value>,
    },
}

/// A key of an object or an index into a list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(untagged)]
pub enum Step {
    Index(u32),
    Key(String),
}

impl From<&str> for Step {
    fn from(key: &str) -> Self {
        Step::Key(key.to_owned())
    }
}

/// An edit does not fit the document, so the two sides no longer have the same one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Misfit;

/// The edits that turn `old` into `new`.
pub fn between(old: &Value, new: &Value) -> Vec<Edit> {
    let mut diff = Diff::default();
    diff.value(old, new);
    diff.edits
}

/// Carry out edits. After [`Misfit`] the document is not to be trusted: fetch it anew.
pub fn apply(doc: &mut Value, edits: &[Edit]) -> Result<(), Misfit> {
    edits.iter().try_for_each(|edit| apply_one(doc, edit))
}

fn apply_one(doc: &mut Value, edit: &Edit) -> Result<(), Misfit> {
    match edit {
        Edit::Set { path, value } => match path.split_last() {
            None => *doc = value.clone(),
            Some((last, parents)) => match (find(doc, parents)?, last) {
                (Value::Object(map), Step::Key(key)) => {
                    map.insert(key.clone(), value.clone());
                }
                (Value::Array(list), Step::Index(i)) => {
                    *list.get_mut(*i as usize).ok_or(Misfit)? = value.clone();
                }
                _ => return Err(Misfit),
            },
        },
        Edit::Remove { path } => {
            let (Step::Key(key), parents) = path.split_last().ok_or(Misfit)? else {
                return Err(Misfit);
            };
            let map = find(doc, parents)?.as_object_mut().ok_or(Misfit)?;
            map.remove(key).ok_or(Misfit)?;
        }
        Edit::Splice {
            path,
            at,
            remove,
            insert,
        } => {
            let list = find(doc, path)?.as_array_mut().ok_or(Misfit)?;
            let (at, remove) = (*at as usize, *remove as usize);
            let end = at.checked_add(remove).filter(|end| *end <= list.len());
            list.splice(at..end.ok_or(Misfit)?, insert.iter().cloned());
        }
    }
    Ok(())
}

fn find<'a>(doc: &'a mut Value, path: &[Step]) -> Result<&'a mut Value, Misfit> {
    path.iter().try_fold(doc, |place, step| {
        let next = match (place, step) {
            (Value::Object(map), Step::Key(key)) => map.get_mut(key),
            (Value::Array(list), Step::Index(i)) => list.get_mut(*i as usize),
            _ => None,
        };
        next.ok_or(Misfit)
    })
}

/// Collects edits while walking down two versions side by side.
#[derive(Default)]
pub(crate) struct Diff {
    path: Vec<Step>,
    pub edits: Vec<Edit>,
}

impl Diff {
    /// Do something one step further down.
    pub fn at(&mut self, step: impl Into<Step>, what: impl FnOnce(&mut Self)) {
        self.path.push(step.into());
        what(self);
        self.path.pop();
    }

    pub fn value(&mut self, old: &Value, new: &Value) {
        match (old, new) {
            _ if old == new => {}
            (Value::Object(old), Value::Object(new)) => self.object(old, new),
            (Value::Array(old), Value::Array(new)) => {
                self.list(old, new, id_of, Value::clone, Self::value)
            }
            _ => self.edits.push(Edit::Set {
                path: self.path.clone(),
                value: new.clone(),
            }),
        }
    }

    fn object(&mut self, old: &Map<String, Value>, new: &Map<String, Value>) {
        for key in old.keys().filter(|key| !new.contains_key(*key)) {
            self.at(key.as_str(), |diff| {
                let path = diff.path.clone();
                diff.edits.push(Edit::Remove { path })
            });
        }
        for (key, value) in new {
            self.at(key.as_str(), |diff| match old.get(key) {
                Some(before) => diff.value(before, value),
                None => diff.edits.push(Edit::Set {
                    path: diff.path.clone(),
                    value: value.clone(),
                }),
            });
        }
    }

    /// Two versions of a list. Items with ids are followed wherever they go; without ids, the
    /// longest unchanged beginning and end stay.
    pub fn list<T: PartialEq>(
        &mut self,
        old: &[T],
        new: &[T],
        id: impl Fn(&T) -> Option<u64>,
        json: impl Fn(&T) -> Value,
        mut changed: impl FnMut(&mut Self, &T, &T),
    ) {
        let stay = match (ids(old, &id), ids(new, &id)) {
            (Some(old), Some(new)) => staying(&old, &new),
            _ => aligned(old, new),
        };
        self.take_out(old.len(), &stay);
        self.put_in(new, &stay, json);
        for (before, after) in stay {
            if old[before] != new[after] {
                self.at(Step::Index(after as u32), |diff| {
                    changed(diff, &old[before], &new[after])
                });
            }
        }
    }

    /// Remove what does not stay, from the back so that indices remain valid.
    fn take_out(&mut self, len: usize, stay: &[(usize, usize)]) {
        let mut end = len;
        for (kept, _) in stay.iter().rev() {
            self.splice(kept + 1, end - kept - 1, vec![]);
            end = *kept;
        }
        self.splice(0, end, vec![]);
    }

    /// Only what stays is left. Insert the rest, from the front.
    fn put_in<T>(&mut self, new: &[T], stay: &[(usize, usize)], json: impl Fn(&T) -> Value) {
        let mut from = 0;
        for after in stay.iter().map(|s| s.1).chain([new.len()]) {
            self.splice(from, 0, new[from..after].iter().map(&json).collect());
            from = after + 1;
        }
    }

    fn splice(&mut self, at: usize, remove: usize, insert: Vec<Value>) {
        if remove > 0 || !insert.is_empty() {
            self.edits.push(Edit::Splice {
                path: self.path.clone(),
                at: at as u32,
                remove: remove as u32,
                insert,
            });
        }
    }
}

fn id_of(value: &Value) -> Option<u64> {
    value.get("id")?.as_u64()
}

/// The ids of a list, if every item has one of its own.
fn ids<T>(list: &[T], id: &impl Fn(&T) -> Option<u64>) -> Option<Vec<u64>> {
    let ids: Vec<u64> = list.iter().map(id).collect::<Option<_>>()?;
    let mut seen = HashSet::new();
    ids.iter().all(|id| seen.insert(*id)).then_some(ids)
}

/// Pairs of old and new positions of the most items that can stay where they are while others move
/// around them: the longest rising run of old positions, read in the new order.
fn staying(old: &[u64], new: &[u64]) -> Vec<(usize, usize)> {
    let place: HashMap<u64, usize> = old.iter().enumerate().map(|(i, id)| (*id, i)).collect();
    // `ends[n]` is the pair that ends the best run of length n + 1.
    let mut ends: Vec<usize> = vec![];
    let mut pairs: Vec<(usize, usize, Option<usize>)> = vec![];
    for (after, id) in new.iter().enumerate() {
        let Some(&before) = place.get(id) else {
            continue;
        };
        let length = ends.partition_point(|&end| pairs[end].0 < before);
        pairs.push((before, after, length.checked_sub(1).map(|i| ends[i])));
        match ends.get_mut(length) {
            Some(end) => *end = pairs.len() - 1,
            None => ends.push(pairs.len() - 1),
        }
    }
    let mut run = vec![];
    let mut next = ends.last().copied();
    while let Some(i) = next {
        let (before, after, previous) = pairs[i];
        run.push((before, after));
        next = previous;
    }
    run.reverse();
    run
}

/// Without ids: the same beginning and the same end stay, and if as many items are in between
/// before and after, they are the same items, changed.
fn aligned<T: PartialEq>(old: &[T], new: &[T]) -> Vec<(usize, usize)> {
    if old.len() == new.len() {
        return (0..old.len()).map(|i| (i, i)).collect();
    }
    let shorter = old.len().min(new.len());
    let front = (0..shorter).take_while(|&i| old[i] == new[i]).count();
    let back = (1..=shorter - front)
        .take_while(|&i| old[old.len() - i] == new[new.len() - i])
        .count();
    let tail = (1..=back).rev().map(|i| (old.len() - i, new.len() - i));
    (0..front).map(|i| (i, i)).chain(tail).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dice::Dice;
    use serde_json::json;

    fn follows(old: &Value, new: &Value) -> Vec<Edit> {
        let edits = between(old, new);
        // Over the wire and back, as in real life.
        let text = serde_json::to_string(&edits).unwrap();
        let edits: Vec<Edit> = serde_json::from_str(&text).unwrap();
        let mut doc = old.clone();
        assert_eq!(apply(&mut doc, &edits), Ok(()), "{old} to {new}: {edits:?}");
        assert_eq!(&doc, new, "from {old} with {edits:?}");
        edits
    }

    #[test]
    fn nothing_changed_means_nothing_to_send() {
        let doc = json!({ "a": [1, { "id": 3, "b": null }], "c": "d" });
        assert_eq!(between(&doc, &doc), vec![]);
    }

    #[test]
    fn one_new_note_among_thousands_is_one_small_edit() {
        let note = |id: u32| json!({ "id": id, "start": id * 7, "key": 60 });
        let mut notes: Vec<Value> = (0..2000).map(note).collect();
        let old = json!({ "notes": notes });
        notes.insert(700, note(9000));
        let edits = follows(&old, &json!({ "notes": notes }));
        assert!(
            matches!(&edits[..], [Edit::Splice { at: 700, remove: 0, insert, .. }] if insert.len() == 1)
        );
    }

    #[test]
    fn an_item_that_moves_is_the_only_one_sent() {
        let old = json!([{ "id": 1 }, { "id": 2 }, { "id": 3 }, { "id": 4 }]);
        let new = json!([{ "id": 2 }, { "id": 3 }, { "id": 4 }, { "id": 1, "x": 5 }]);
        let edits = follows(&old, &new);
        assert_eq!(edits.len(), 2, "{edits:?}");
    }

    #[test]
    fn a_changed_field_travels_alone() {
        let old = json!({ "tracks": [{ "id": 4, "mix": { "volume": 0.8, "pan": 0.0 }, "name": "Bass" }] });
        let mut new = old.clone();
        new["tracks"][0]["mix"]["volume"] = json!(0.5);
        let edits = follows(&old, &new);
        let path = ["tracks", "0", "mix", "volume"].map(|s| match s.parse() {
            Ok(i) => Step::Index(i),
            Err(_) => Step::from(s),
        });
        assert_eq!(
            edits,
            [Edit::Set {
                path: path.to_vec(),
                value: json!(0.5)
            }]
        );
    }

    #[test]
    fn edits_that_do_not_fit_are_noticed_and_never_panic() {
        let bad = [
            json!({ "op": "set", "path": ["a", "b", "c"], "value": 1 }),
            json!({ "op": "set", "path": ["l", 9], "value": 1 }),
            json!({ "op": "set", "path": ["l", "x"], "value": 1 }),
            json!({ "op": "remove", "path": [] }),
            json!({ "op": "remove", "path": ["nothing"] }),
            json!({ "op": "splice", "path": ["l"], "at": 2, "remove": 1, "insert": [] }),
            json!({ "op": "splice", "path": ["l"], "at": 4294967295u32, "remove": 4294967295u32, "insert": [] }),
            json!({ "op": "splice", "path": ["a"], "at": 0, "remove": 0, "insert": [1] }),
        ];
        for edit in bad {
            let edit: Edit = serde_json::from_value(edit).unwrap();
            let mut doc = json!({ "a": {}, "l": [1, 2] });
            assert_eq!(
                apply(&mut doc, std::slice::from_ref(&edit)),
                Err(Misfit),
                "{edit:?}"
            );
        }
    }

    #[test]
    fn any_two_documents_can_be_bridged() {
        let mut dice = Dice::new(1);
        for _ in 0..4000 {
            let old = document(&mut dice, 3);
            let new = if dice.one_in(4) {
                document(&mut dice, 3)
            } else {
                shaken(&mut dice, &old)
            };
            follows(&old, &new);
        }
    }

    fn document(dice: &mut Dice, depth: u32) -> Value {
        match dice.below(if depth == 0 { 3 } else { 6 }) {
            0 => Value::Null,
            1 => json!(dice.below(4)),
            2 => json!("text"),
            3 => {
                let keys = ["a", "b", "c", "id"];
                let pick = |_| {
                    (
                        keys[dice.below(4) as usize].to_owned(),
                        document(dice, depth - 1),
                    )
                };
                Value::Object((0..3).map(pick).collect())
            }
            4 => (0..dice.below(5))
                .map(|_| document(dice, depth - 1))
                .collect(),
            _ => {
                let item = |i| json!({ "id": i, "v": document(dice, depth - 1) });
                let mut list: Vec<Value> = (0..5).map(item).collect();
                dice.shuffle(&mut list);
                list.truncate(dice.below(6) as usize);
                Value::Array(list)
            }
        }
    }

    /// The same document with a few things changed.
    fn shaken(dice: &mut Dice, value: &Value) -> Value {
        match value {
            _ if dice.one_in(12) => document(dice, 1),
            Value::Array(list) => {
                let mut list: Vec<Value> = list.iter().map(|v| shaken(dice, v)).collect();
                if dice.one_in(3) {
                    dice.shuffle(&mut list);
                }
                if dice.one_in(3) {
                    list.pop();
                }
                Value::Array(list)
            }
            Value::Object(map) => {
                let field = |(k, v): (&String, &Value)| (k.clone(), shaken(dice, v));
                Value::Object(map.iter().map(field).collect())
            }
            other => other.clone(),
        }
    }
}
