//! Snapshot files are read-only. Selection is always at skill granularity.
use skillport_core::services::github_import::GitHubSkillPreviewFile;
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub struct Manifest {
    pub count: usize,
    pub bytes: u64,
    rows: Vec<FileRow>,
    expanded: HashSet<String>,
}

#[derive(Default)]
pub struct FileRow {
    pub path: String,
    pub depth: usize,
    pub folder: bool,
    pub count: usize,
    pub bytes: u64,
}

impl Manifest {
    pub fn build(files: Option<&[GitHubSkillPreviewFile]>) -> Option<Self> {
        let files = files?;
        let mut tree = Self::default();
        let mut nodes = HashMap::<&str, FileRow>::new();
        for file in files {
            let path = file.path.as_str();
            if path.contains(['\\', '\0'])
                || path.split('/').any(|part| matches!(part, "" | "." | ".."))
                || nodes.contains_key(path)
                || file.byte_len > (1 << 53) - 1
            {
                return None;
            }
            let mut depth = 0;
            for (end, _) in path.match_indices('/') {
                let parent = &path[..end];
                let dir = nodes.entry(parent).or_insert_with(|| FileRow {
                    path: parent.into(),
                    depth,
                    folder: true,
                    ..Default::default()
                });
                if !dir.folder {
                    return None;
                }
                dir.count += 1;
                dir.bytes = dir.bytes.checked_add(file.byte_len)?;
                depth += 1;
            }
            nodes.insert(
                path,
                FileRow {
                    path: path.into(),
                    depth,
                    folder: false,
                    count: 1,
                    bytes: file.byte_len,
                },
            );
            tree.bytes = tree.bytes.checked_add(file.byte_len)?;
        }
        if nodes.get("SKILL.md")?.folder {
            return None;
        }
        tree.count = files.len();
        // Preorder with folders before leaves at every depth, without recursion.
        let mut children = HashMap::<&str, Vec<&str>>::new();
        for path in nodes.keys().copied() {
            children
                .entry(path.rsplit_once('/').map_or("", |v| v.0))
                .or_default()
                .push(path);
        }
        let mut stack = vec![""];
        while let Some(path) = stack.pop() {
            if !path.is_empty() {
                tree.rows.push(nodes.remove(path)?);
            }
            if let Some(mut nested) = children.remove(path) {
                nested.sort_by_key(|p| (nodes[p].folder, std::cmp::Reverse(*p)));
                stack.extend(nested);
            }
        }
        Some(tree)
    }
    pub fn expanded(&self, path: &str) -> bool {
        self.expanded.contains(path)
    }
    pub fn toggle(&mut self, path: &str) {
        if !self.expanded.remove(path) {
            self.expanded.insert(path.to_owned());
        }
    }
    pub fn visible(&self) -> Vec<&FileRow> {
        let mut depth = 0;
        self.rows
            .iter()
            .filter(|row| {
                if row.depth > depth {
                    return false;
                }
                depth = row.depth + usize::from(row.folder && self.expanded(&row.path));
                true
            })
            .collect()
    }
}
