//! 仅测试：作用域限定在当前写入 future，掉出作用域即可解除故障。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    Fetch,
    BeforeJournal,
    Stage,
    Fingerprint,
    Backup,
    Install,
    Restore,
    CommitUnknown,
    Cleanup,
    MirrorImports,
    CancelAfterSecond,
}

tokio::task_local! { pub(crate) static INJECT: Fault; }
pub(crate) fn current() -> Option<Fault> {
    INJECT.try_with(|fault| *fault).ok()
}
