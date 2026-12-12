use super::*;
use crate::{bridge::spawn_core, views::logs::Summary};
use gpui::{Context, Task};
use skillport_core::logging::RuntimeLogLine;

pub enum Rows {
    Operations {
        rows: Vec<OperationLogEntry>,
        summary: Box<Summary>,
    },
    Runtime {
        files: Vec<RuntimeFile>,
        selected: Option<RuntimeFile>,
        lines: Vec<RuntimeLogLine>,
    },
}
impl Rows {
    fn empty(runtime: bool) -> Self {
        if runtime {
            Self::Runtime {
                files: vec![],
                selected: None,
                lines: vec![],
            }
        } else {
            Self::Operations {
                rows: vec![],
                summary: Box::new(Summary::new(&[], chrono::Utc::now().date_naive())),
            }
        }
    }
    pub fn count(&self) -> usize {
        match self {
            Self::Operations { rows, .. } => rows.len(),
            Self::Runtime { lines, .. } => lines.len(),
        }
    }
}

#[derive(Clone)]
pub enum Selection {
    Operations(Box<Scope>),
    File(RuntimeFile),
}
impl Selection {
    pub async fn save(self, core: CoreState, path: PathBuf) -> Result<(), LogError> {
        match self {
            Self::Operations(scope) => scope.save(&core, path).await,
            Self::File(file) => file.save(&core, path).await,
        }
    }
    pub async fn clear(self, core: CoreState) -> Result<u64, LogError> {
        match self {
            Self::Operations(scope) => scope.clear(&core).await,
            Self::File(file) => file.clear(&core).await,
        }
    }
}

/// One entity per layer. A new read drops the older completion task, so
/// debounced input, file switches and pagination cannot publish stale rows.
pub struct Layer {
    core: CoreState,
    pub filter: Filter,
    pub rows: Rows,
    pub total: usize,
    pub failed: bool,
    load: Option<Task<()>>,
}
enum Update {
    History(OperationLogPage),
    Tail(
        Vec<RuntimeFile>,
        Option<RuntimeFile>,
        Option<RuntimeLogReadResult>,
    ),
}
impl Layer {
    pub fn new(core: CoreState, runtime: bool) -> Self {
        Self {
            core,
            filter: Filter::default(),
            rows: Rows::empty(runtime),
            total: 0,
            failed: false,
            load: None,
        }
    }
    pub fn loading(&self) -> bool {
        self.load.is_some()
    }
    pub fn selection(&self) -> Option<Selection> {
        if self.loading() || self.failed {
            return None;
        }
        match &self.rows {
            Rows::Operations { .. } if self.total > 0 => {
                Scope::operations(&self.filter).map(|scope| Selection::Operations(Box::new(scope)))
            }
            Rows::Runtime { selected, .. } => selected.clone().map(Selection::File),
            _ => None,
        }
    }
    pub fn change(&mut self, filter: Filter, debounce: bool, cx: &mut Context<Self>) {
        self.filter = filter;
        self.read(false, debounce, cx);
    }
    pub fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Rows::Runtime {
            files, selected, ..
        } = &mut self.rows
        {
            *selected = files.get(index).cloned();
            self.read(false, false, cx);
        }
    }
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        self.read(false, false, cx);
    }
    pub fn more(&mut self, cx: &mut Context<Self>) {
        if !self.loading()
            && matches!(self.rows, Rows::Operations { .. })
            && self.rows.count() < self.total
        {
            self.read(true, false, cx);
        }
    }
    fn read(&mut self, append: bool, debounce: bool, cx: &mut Context<Self>) {
        let offset = if append { self.rows.count() } else { 0 };
        let source = match &mut self.rows {
            Rows::Operations { .. } => {
                if !append {
                    self.rows = Rows::empty(false);
                }
                None
            }
            Rows::Runtime {
                selected, lines, ..
            } => {
                lines.clear();
                Some(selected.clone())
            }
        };
        if !append {
            self.total = 0;
        }
        self.failed = false;
        let filter = self.filter.clone();
        let core = self.core.clone();
        let task = spawn_core(cx, async move {
            if debounce {
                tokio::time::sleep(std::time::Duration::from_millis(180)).await;
            }
            match source {
                None => Scope::operations(&filter)
                    .ok_or(LogError)?
                    .page(&core, offset)
                    .await
                    .map(Update::History),
                Some(previous) => {
                    let files = RuntimeFile::list().await?;
                    let file = previous
                        .filter(|f| files.contains(f))
                        .or_else(|| files.first().cloned());
                    let tail = match &file {
                        Some(file) => Some(file.read(filter).await?),
                        None => None,
                    };
                    Ok(Update::Tail(files, file, tail))
                }
            }
        });
        self.load = Some(cx.spawn(async move |this, cx| {
            let result = task.await.unwrap_or(Err(LogError));
            let _ = this.update(cx, |this, cx| {
                this.load = None;
                match result {
                    Ok(Update::History(page)) => {
                        let Rows::Operations { rows, summary } = &mut this.rows else {
                            return;
                        };
                        this.total = page.total as usize;
                        rows.extend(page.entries);
                        **summary = Summary::new(rows, chrono::Utc::now().date_naive());
                    }
                    Ok(Update::Tail(files, selected, tail)) => {
                        this.total = tail.as_ref().map_or(0, |t| t.total);
                        this.rows = Rows::Runtime {
                            files,
                            selected,
                            lines: tail.map(|t| t.lines).unwrap_or_default(),
                        };
                    }
                    Err(LogError) => this.failed = true,
                }
                cx.notify();
            });
        }));
        cx.notify();
    }
}
