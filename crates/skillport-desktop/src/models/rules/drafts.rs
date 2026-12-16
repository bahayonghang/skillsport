//! Session-only drafts. A save acknowledges the submitted body, never later edits.
use std::collections::HashMap;

#[derive(Clone)]
pub(crate) struct Draft {
    pub body: String,
    pub base: String,
    pub revision: String,
}

impl Draft {
    pub fn dirty(&self) -> bool {
        self.body != self.base
    }
}

#[derive(Default)]
pub(crate) struct Drafts(HashMap<String, Draft>);
impl Drafts {
    pub fn dirty(&self, name: &str) -> bool {
        self.get(name).is_some_and(Draft::dirty)
    }
    pub fn discard(&mut self, name: &str) {
        self.0.remove(name);
    }

    pub fn get(&self, name: &str) -> Option<&Draft> {
        self.0.get(name)
    }

    pub fn edit(&mut self, name: &str, base: &str, revision: &str, body: String) {
        if let Some(d) = self.0.get_mut(name) {
            d.body = body;
        } else {
            self.0.insert(
                name.into(),
                Draft {
                    body,
                    base: base.into(),
                    revision: revision.into(),
                },
            );
        }
    }
    pub fn saved(&mut self, name: &str, sent: &str, body: &str, revision: &str) {
        if let Some(d) = self.0.get_mut(name) {
            if d.body == sent {
                self.0.remove(name);
            } else {
                d.base = body.into();
                d.revision = revision.into();
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discard_only_affects_the_selected_file_and_a_successful_save_clears_dirty() {
        let mut drafts = Drafts::default();
        drafts.edit("a", "old", "1", "change".into());
        drafts.edit("b", "old", "1", "new".into());
        drafts.discard("a");
        assert!(!drafts.dirty("a"));
        assert!(drafts.dirty("b"));
        let sent = drafts.get("b").unwrap().clone();
        drafts.saved("b", &sent.body, "new", "2");
        assert!(drafts.get("b").is_none());
    }

    #[test]
    fn saving_pins_revision_and_keeps_later_edits() {
        let mut drafts = Drafts::default();
        drafts.edit("a.md", "initial", "v1", "first".into());
        let sent = drafts.get("a.md").unwrap().clone();
        drafts.edit("a.md", "external", "v2", "later".into());
        assert_eq!(drafts.get("a.md").unwrap().revision, "v1");
        drafts.saved("a.md", &sent.body, "first", "v3");
        let next = drafts.get("a.md").unwrap();
        assert_eq!(
            (&*next.body, &*next.base, &*next.revision),
            ("later", "first", "v3")
        );
        assert!(next.dirty());
    }
}
