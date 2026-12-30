use super::*;
use crate::{
    i18n::t_with,
    ui::{virtual_list, FixedRows, VirtualListScrollHandle},
};
use skillport_core::{ipc_error::IpcResult, services::central_skills::DirectoryTreeEntry};
use std::{collections::HashSet, sync::Arc};

pub(super) struct Row {
    pub name: String,
    pub path: String,
    directory: bool,
    depth: usize,
}

pub(super) struct FileTree {
    entries: Option<Arc<Vec<DirectoryTreeEntry>>>,
    expanded: HashSet<String>,
    visible: Vec<Row>,
    sizes: FixedRows,
    scroll: VirtualListScrollHandle,
}

impl Default for FileTree {
    fn default() -> Self {
        Self {
            entries: None,
            expanded: HashSet::new(),
            visible: Vec::new(),
            sizes: FixedRows::new(size::CONTROL_H),
            scroll: VirtualListScrollHandle::new(),
        }
    }
}

impl FileTree {
    /// Directories stay open when the same tree is read again.
    pub(super) fn load(&mut self, files: &IpcResult<Arc<Vec<DirectoryTreeEntry>>>) {
        let entries = files.as_ref().ok();
        let same = match (&self.entries, entries) {
            (Some(shown), Some(entries)) => Arc::ptr_eq(shown, entries),
            (shown, entries) => shown.is_none() && entries.is_none(),
        };
        if !same {
            self.entries = entries.cloned();
            self.refresh();
        }
    }

    fn refresh(&mut self) {
        self.visible.clear();
        if let Some(entries) = &self.entries {
            flatten(entries, 0, &self.expanded, &mut self.visible);
        }
    }

    fn toggle(&mut self, path: &str) {
        if !self.expanded.remove(path) {
            self.expanded.insert(path.to_owned());
        }
        self.refresh();
    }

    /// The tree below the heading of its `card`, or why there is none.
    pub(super) fn list<V: Render>(
        &mut self,
        card: Div,
        files: &IpcResult<Arc<Vec<DirectoryTreeEntry>>>,
        row: impl Fn(&mut V, usize, &mut Context<V>) -> Div + 'static,
        cx: &Context<V>,
    ) -> Div {
        if let Err(error) = files {
            return card.child(format_backend_error(error));
        }
        let count = self.visible.len();
        if count == 0 {
            return card.child(t(strings::fileTreeEmpty));
        }
        card.child(
            virtual_list(
                cx.entity(),
                "skill-files",
                self.sizes.sizes(count),
                move |view, range, _, cx| range.map(|index| row(view, index, cx)).collect(),
            )
            .track_scroll(&self.scroll)
            .w_full()
            .h(size::CONTROL_H * count.min(7) as f32),
        )
    }

    /// One line of [`Self::list`]: a directory that opens and closes, or
    /// what `file` makes of a file. `tree` finds this tree in its view.
    pub(super) fn row<V: Render>(
        &self,
        index: usize,
        tree: fn(&mut V) -> &mut FileTree,
        file: impl FnOnce(&Row) -> AnyElement,
        cx: &Context<V>,
    ) -> Div {
        let row = &self.visible[index];
        let selector = if row.directory {
            "detail-directory"
        } else if row.depth > 0 {
            "detail-nested-file"
        } else {
            "detail-file"
        };
        let content = if row.directory {
            self.directory(row, tree, cx).into_any_element()
        } else {
            file(row)
        };
        div()
            .debug_selector(move || selector.into())
            .h(size::CONTROL_H)
            .pl(spacing::LG * row.depth.min(8) as f32)
            .child(content)
    }

    fn directory<V: Render>(
        &self,
        row: &Row,
        tree: fn(&mut V) -> &mut FileTree,
        cx: &Context<V>,
    ) -> Button {
        let expanded = self.expanded.contains(&row.path);
        let (label, icon) = if expanded {
            (strings::collapseDirectory, IconName::ChevronDown)
        } else {
            (strings::expandDirectory, IconName::ChevronRight)
        };
        let path = row.path.clone();
        button(row)
            .icon(icon)
            .expanded(expanded)
            .accessible_name(t_with(label, &[("name", &row.name)]))
            .on_click(cx.listener(move |view, _, _, cx| {
                tree(view).toggle(&path);
                cx.notify();
            }))
    }
}

fn button(row: &Row) -> Button {
    Button::new(SharedString::from(row.path.clone()), row.name.clone())
        .ghost()
        .full_width()
}

fn flatten(
    entries: &[DirectoryTreeEntry],
    depth: usize,
    expanded: &HashSet<String>,
    rows: &mut Vec<Row>,
) {
    for entry in entries {
        let directory = entry.file_type == "dir" || !entry.children.is_empty();
        rows.push(Row {
            name: entry.name.clone(),
            path: entry.path.clone(),
            directory,
            depth,
        });
        if expanded.contains(&entry.path) {
            flatten(&entry.children, depth + 1, expanded, rows);
        }
    }
}

impl SkillDetailView {
    pub(super) fn file_tree(&mut self, detail: &Detail, cx: &mut Context<Self>) -> Div {
        let remote = cx
            .global::<DetailServices>()
            .target
            .read(cx)
            .state()
            .active()
            .kind
            != skillport_core::targets::TargetKind::Local;
        let directory = detail.skill.dir_path.clone();
        let model = self.model.clone();
        let open = Button::new(
            "detail-open-folder",
            t(if remote {
                strings::copyRemoteFolderPath
            } else {
                strings::openFolder
            }),
        )
        .icon(IconName::FolderOpen)
        .ghost()
        .on_click(move |_, window, cx| {
            model.update(cx, |model, cx| {
                model.open_path(directory.clone(), window, cx)
            });
        });
        let tree = self
            .section(t(strings::fileTreeTitle), KubaiIcon::FolderOpen, cx)
            .debug_selector(|| "detail-files".into())
            .child(open);
        self.files.list(
            tree,
            &detail.files,
            move |view: &mut Self, index, cx| view.file_row(index, remote, cx),
            cx,
        )
    }

    fn file_row(&self, index: usize, remote: bool, cx: &Context<Self>) -> Div {
        let model = self.model.clone();
        let file = |row: &Row| {
            let label = if remote {
                t(strings::copyRemoteFolderPath)
            } else {
                t_with(strings::openTreePath, &[("name", &row.name)])
            };
            let path = row.path.clone();
            button(row)
                .icon(IconName::FileText)
                .accessible_name(label)
                .on_click(move |_, window, cx| {
                    model.update(cx, |model, cx| model.open_path(path.clone(), window, cx))
                })
                .into_any_element()
        };
        self.files.row(index, |view| &mut view.files, file, cx)
    }
}
