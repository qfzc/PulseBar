//! Per-field history. Owned by a single editor, never persisted or logged.
use std::collections::VecDeque;

const LIMIT: usize = 32;
const MAX_BYTES: usize = 4096;

#[derive(Default, Clone)]
pub struct History {
    past: VecDeque<String>,
    future: Vec<String>,
}
impl History {
    pub fn edit(&mut self, old: &str, new: &str) {
        if old == new {
            return;
        }
        self.future.clear();
        if old.len() > MAX_BYTES || new.len() > MAX_BYTES {
            self.past.clear();
            return;
        }
        if self.past.len() == LIMIT {
            self.past.pop_front();
        }
        self.past.push_back(old.to_owned());
    }
    pub fn apply(&mut self, value: &mut String, redo: bool) -> bool {
        if redo {
            let Some(next) = self.future.pop() else {
                return false;
            };
            self.past.push_back(std::mem::replace(value, next));
        } else {
            let Some(last) = self.past.pop_back() else {
                return false;
            };
            self.future.push(std::mem::replace(value, last));
        }
        true
    }
}

#[test]
fn history_bounded_and_branching() {
    let mut h = History::default();
    let mut v = String::new();
    for i in 1..=100 {
        let next = i.to_string();
        h.edit(&v, &next);
        v = next;
    }
    for _ in 0..LIMIT {
        assert!(h.apply(&mut v, false));
    }
    assert!(!h.apply(&mut v, false));
    assert_eq!(v, "68");
    assert!(h.apply(&mut v, true));
    assert_eq!(v, "69");
    h.edit(&v, "中文");
    v = "中文".into();
    assert!(!h.apply(&mut v, true));
    assert!(h.apply(&mut v, false));
    assert_eq!(v, "69");
    assert!(h.apply(&mut v, true));
    assert_eq!(v, "中文");
    h.edit(&v, &"x".repeat(MAX_BYTES + 1));
    assert!(!h.apply(&mut v, false));
}
