//! 观测不是失败归因。禁止将这些窗口内临时值写入日志、错误或持久化结果。
#[cfg(windows)]
mod windows;

#[cfg(all(windows, test))]
tokio::task_local! {
    pub(super) static PROBE_COUNT: std::sync::Arc<std::sync::atomic::AtomicUsize>;
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HolderArea {
    Current,
    Staging,
    Backup,
}

pub struct HolderEntry {
    pub program: String,
    pub pid: u32,
    pub area: HolderArea,
    pub location: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HolderStatus {
    Complete,
    Partial,
    Restricted,
    Unsupported,
    TimedOut,
    Cancelled,
    Expired,
}

pub struct HolderObservation {
    pub status: HolderStatus,
    pub entries: Vec<HolderEntry>,
}

impl From<HolderStatus> for HolderObservation {
    fn from(status: HolderStatus) -> Self {
        Self {
            status,
            entries: Vec::new(),
        }
    }
}

#[cfg(windows)]
pub(crate) use windows::observe_holders;
