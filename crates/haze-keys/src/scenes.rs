//! Everything one song on a stage needs, called up at once, and the order of the songs.

use crate::sounds::Sound;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Scene {
    pub name: String,
    /// None: the voice of the panel
    pub sound: Option<Sound>,
    /// name of the rhythm; it starts by itself when `drums`
    pub rhythm: String,
    pub drums: bool,
    pub bpm: i32,
    pub transpose: i32,
    /// for the player, in big letters: the style, the key, the first chord
    pub note: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct List {
    pub name: String,
    pub scenes: Vec<Scene>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub lists: Vec<List>,
    pub list: usize,
    #[serde(skip)]
    pub path: Option<PathBuf>,
    /// lists as they were before each change
    #[serde(skip)]
    before: Vec<(Vec<List>, usize)>,
}

impl Book {
    /// The chosen list; a book always has one.
    pub fn list(&self) -> &List {
        const NONE: &List = &List {
            name: String::new(),
            scenes: vec![],
        };
        self.lists.get(self.list).unwrap_or(NONE)
    }

    /// Change the chosen list, so that it can be undone.
    pub fn change(&mut self, f: impl FnOnce(&mut List)) {
        self.keep();
        if self.lists.is_empty() {
            self.lists.push(List::default());
        }
        self.list = self.list.min(self.lists.len() - 1);
        f(&mut self.lists[self.list]);
    }

    pub fn add_list(&mut self, name: String) {
        self.keep();
        self.lists.push(List {
            name,
            scenes: vec![],
        });
        self.list = self.lists.len() - 1;
    }

    pub fn remove_list(&mut self) {
        if self.list < self.lists.len() {
            self.keep();
            self.lists.remove(self.list);
            self.list = self.list.saturating_sub(1);
        }
    }

    fn keep(&mut self) {
        self.before.push((self.lists.clone(), self.list));
        if self.before.len() > 50 {
            self.before.remove(0);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.before.is_empty()
    }

    pub fn undo(&mut self) {
        if let Some((lists, list)) = self.before.pop() {
            (self.lists, self.list) = (lists, list);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_are_taken_back_one_by_one() {
        let mut b = Book::default();
        assert!(b.list().scenes.is_empty() && !b.can_undo());
        b.change(|l| l.scenes.push(Scene::default()));
        b.add_list("Wedding".into());
        assert_eq!((b.lists.len(), b.list), (2, 1));
        b.remove_list();
        assert_eq!((b.lists.len(), b.list), (1, 0));
        b.undo();
        assert_eq!(b.list().name, "Wedding");
        b.undo();
        b.undo();
        assert!(b.lists.is_empty() && !b.can_undo());
        b.undo();
        let old: Book = serde_json::from_str(r#"{"lists":[{"scenes":[{"bpm":90}]}]}"#).unwrap();
        assert_eq!(old.list().scenes[0].bpm, 90);
    }
}
