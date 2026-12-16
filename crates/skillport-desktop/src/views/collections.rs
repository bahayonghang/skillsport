//! Selection and dialog rules shared by the Collections page and skill inspector.
pub fn selection<'a>(
    ids: impl IntoIterator<Item = &'a str>,
    preferred: Option<&str>,
) -> Option<&'a str> {
    let mut ids = ids.into_iter();
    let first = ids.next()?;
    preferred
        .and_then(|key| ids.find(|id| *id == key))
        .or(Some(first))
}

/// A detail result belongs only to the load that started it, including A → B → A.
pub struct Pane<T> {
    id: Option<String>,
    serial: u64,
    result: Option<Result<T, ()>>,
}

impl<T> Default for Pane<T> {
    fn default() -> Self {
        Self {
            id: None,
            serial: 0,
            result: None,
        }
    }
}

impl<T> Pane<T> {
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }
    pub fn select(&mut self, id: Option<&str>) -> u64 {
        self.serial += 1;
        self.id = id.map(str::to_owned);
        self.result = None;
        self.serial
    }
    pub fn refresh_member(&mut self, id: &str) -> Option<u64> {
        (self.id() == Some(id)).then(|| self.select(Some(id)))
    }
    pub fn loading(&self) -> bool {
        self.id.is_some() && self.result.is_none()
    }
    pub fn data(&self) -> Option<&T> {
        self.result.as_ref()?.as_ref().ok()
    }
    pub fn failed(&self) -> bool {
        matches!(self.result, Some(Err(())))
    }
    pub fn finish(&mut self, serial: u64, result: Result<T, ()>) -> bool {
        if serial != self.serial || !self.loading() {
            return false;
        }
        self.result = Some(result);
        true
    }
}

pub struct Choice {
    pub id: String,
    pub name: String,
    pub description: String,
    pub locked: bool,
    pub detected: bool,
}

impl Choice {
    pub fn new(id: &str, name: &str, description: &str, locked: bool) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            description: description.into(),
            locked,
            detected: true,
        }
    }
}

pub fn filter(rows: &[Choice], query: &str, exclude_locked: bool) -> Vec<usize> {
    let query = query.trim().to_lowercase();
    rows.iter()
        .enumerate()
        .filter_map(|(i, row)| {
            if exclude_locked && row.locked {
                return None;
            }
            (query.is_empty()
                || row.name.to_lowercase().contains(&query)
                || row.description.to_lowercase().contains(&query))
            .then_some(i)
        })
        .collect()
}

/// Locked rows (existing memberships) never count as pending additions.
#[derive(Default)]
pub struct Picks(std::collections::BTreeSet<String>);

impl Picks {
    pub fn checked(&self, row: &Choice) -> bool {
        row.locked || self.0.contains(&row.id)
    }
    pub fn toggle(&mut self, row: &Choice) {
        if !row.locked && !self.0.remove(&row.id) {
            self.0.insert(row.id.clone());
        }
    }
    pub fn clear(&mut self) {
        self.0.clear();
    }
    pub fn select_all(&mut self, rows: &[Choice], shown: &[usize]) {
        self.0 = shown
            .iter()
            .map(|&i| &rows[i])
            .filter(|r| !r.locked)
            .map(|r| r.id.clone())
            .collect();
    }
    pub fn ids(&self) -> Vec<String> {
        self.0.iter().cloned().collect()
    }
}

pub fn batch_targets(
    agents: &[skillport_core::services::agents::AgentWithStatus],
    visibility: super::platform_targets::CategoryVisibility,
) -> Vec<Choice> {
    super::platform_targets::install_destinations(agents, visibility, &[])
        .into_iter()
        .map(|(id, name)| {
            let mut row = Choice::new(id, name.unwrap_or_default(), "", name.is_none());
            row.detected = agents
                .iter()
                .any(|agent| agent.id == id && agent.is_detected);
            row
        })
        .collect()
}

impl Picks {
    pub fn platform_ids(&self, rows: &[Choice]) -> Vec<String> {
        rows.iter()
            .filter(|row| self.checked(row))
            .map(|row| row.id.clone())
            .collect()
    }
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skill_picker_excludes_members_and_selects_only_filtered_rows() {
        let rows = vec![
            Choice::new("a", "Code", "test", true),
            Choice::new("b", "Tools", "CODE", false),
            Choice::new("c", "Other", "", false),
        ];
        let mut picked = Picks::default();
        let shown = filter(&rows, " code ", true);
        assert_eq!(shown, [1]);
        picked.select_all(&rows, &shown);
        assert_eq!(picked.ids(), ["b"]);
        picked.clear();
        assert!(picked.ids().is_empty());
        assert_eq!(filter(&rows, "othe", true), [2]);
        assert_eq!(filter(&rows, "", false), [0, 1, 2]);
        picked.toggle(&rows[0]);
        assert!(picked.checked(&rows[0]));
        assert!(picked.ids().is_empty());
        picked.toggle(&rows[1]);
        picked.toggle(&rows[2]);
        picked.toggle(&rows[1]);
        assert_eq!(picked.ids(), ["c"]);
        assert!(!Picks::default().checked(&rows[2]));
    }

    #[test]
    fn late_detail_success_failure_and_member_refresh_cannot_take_over_a_new_selection() {
        let mut pane = Pane::default();
        let a = pane.select(Some("a"));
        let b = pane.select(Some("b"));
        assert!(!pane.finish(a, Ok(42)));
        assert!(!pane.finish(a, Err(())));
        assert!(pane.loading());
        assert_eq!(pane.refresh_member("a"), None);
        assert!(pane.finish(b, Ok(7)));
        assert_eq!(pane.data(), Some(&7));
        let next = pane.select(Some("a"));
        assert!(!pane.finish(a, Ok(1)));
        assert!(pane.finish(next, Err(())));
        assert!(pane.failed());
        assert_eq!(pane.data(), None);
        let removed = pane.select(Some("a"));
        pane.select(None);
        assert!(!pane.finish(removed, Ok(7)));
        assert!(!pane.loading());
    }

    #[test]
    fn navigation_prefers_an_existing_id_and_never_reuses_a_deleted_selection() {
        assert_eq!(selection(["a", "b"], None), Some("a"));
        assert_eq!(selection(["a", "b"], Some("b")), Some("b"));
        assert_eq!(selection(["a"], Some("b")), Some("a"));
        assert_eq!(selection([], Some("b")), None);
    }
}
