use super::*;
use crate::{
    i18n::t_with,
    ui::{virtual_list, FixedRows, VirtualListScrollHandle},
};
use skillport_core::services::central_skills::DirectoryTreeEntry;
use std::{collections::HashSet, sync::Arc};

struct Row {
    name: String,
    path: String,
    directory: bool,
    depth: usize,
}

pub(super) struct FileTree {
    document: Option<Arc<Detail>>,
    expanded: HashSet<String>,
    visible: Vec<Row>,
    sizes: FixedRows,
    scroll: VirtualListScrollHandle,
}

impl Default for FileTree {
    fn default() -> Self {
        Self {
            document: None,
            expanded: HashSet::new(),
            visible: Vec::new(),
            sizes: FixedRows::new(size::CONTROL_H),
            scroll: VirtualListScrollHandle::new(),
        }
    }
}

impl FileTree {
    pub(super) fn load(&mut self, detail: &Arc<Detail>) {
        if self
            .document
            .as_ref()
            .is_some_and(|previous| Arc::ptr_eq(previous, detail))
        {
            return;
        }
        self.document = Some(detail.clone());
        self.refresh();
    }

    fn refresh(&mut self) {
        self.visible.clear();
        if let Some(Ok(entries)) = self.document.as_ref().map(|detail| &detail.files) {
            flatten(entries, 0, &self.expanded, &mut self.visible);
        }
    }

    fn toggle(&mut self, path: &str) {
        if !self.expanded.remove(path) {
            self.expanded.insert(path.to_owned());
        }
        self.refresh();
    }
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
        let tree = self.section(t(strings::fileTreeTitle), cx).child(open);
        if let Err(error) = &detail.files {
            return tree.child(format_backend_error(error));
        }
        let count = self.files.visible.len();
        if count == 0 {
            return tree.child(t(strings::fileTreeEmpty));
        }
        tree.child(
            virtual_list(
                cx.entity(),
                "skill-files",
                self.files.sizes.sizes(count),
                move |this, range, _, cx| range.map(|i| this.file_row(i, remote, cx)).collect(),
            )
            .track_scroll(&self.files.scroll)
            .w_full()
            .h(size::CONTROL_H * count.min(7) as f32),
        )
    }

    fn file_row(&self, index: usize, remote: bool, cx: &mut Context<Self>) -> Div {
        let row = &self.files.visible[index];
        let directory = row.directory;
        let expanded = self.files.expanded.contains(&row.path);
        let path = row.path.clone();
        let name = &row.name;
        let mut button = Button::new(SharedString::from(path.clone()), name.clone())
            .ghost()
            .full_width();
        if directory {
            let label = if expanded {
                strings::collapseDirectory
            } else {
                strings::expandDirectory
            };
            let view = cx.entity();
            button = button
                .icon(if expanded {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                })
                .expanded(expanded)
                .accessible_name(t_with(label, &[("name", name)]))
                .on_click(move |_, _, cx| {
                    view.update(cx, |view, cx| {
                        view.files.toggle(&path);
                        cx.notify();
                    })
                });
        } else {
            let model = self.model.clone();
            let label = if remote {
                t(strings::copyRemoteFolderPath)
            } else {
                t_with(strings::openTreePath, &[("name", name)])
            };
            button = button
                .icon(IconName::FileText)
                .accessible_name(label)
                .on_click(move |_, window, cx| {
                    model.update(cx, |model, cx| model.open_path(path.clone(), window, cx))
                });
        }
        let selector = if directory {
            "detail-directory"
        } else if row.depth > 0 {
            "detail-nested-file"
        } else {
            "detail-file"
        };
        div()
            .debug_selector(move || selector.into())
            .h(size::CONTROL_H)
            .pl(spacing::LG * row.depth.min(8) as f32)
            .child(button)
    }
}
