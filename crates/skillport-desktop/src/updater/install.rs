use std::io::{Read as _, Write as _};
use std::path::Path;
use std::process::{Child, Command};

use super::{
    public_key, verify_installer, Progress, Release, UpdateError, Updater, VerifiedInstaller,
};

impl Updater {
    /// The caller owns the fresh staging directory and retains it only
    /// after successful process creation. Never run an installer on Unix.
    pub(crate) async fn install(
        &self,
        release: &Release,
        stage: &Path,
        progress: impl FnMut(Progress),
    ) -> Result<Child, UpdateError> {
        if !self.windows {
            return Err(UpdateError::Metadata);
        }
        public_key(self.key.as_deref())?;
        let bytes = self.download(release, progress).await?;
        let key = self.key.clone();
        let signature = release.installer()?.signature.clone();
        let stage = stage.to_owned();
        skillport_core::fs_util::run_blocking_fs_with(
            "app_update",
            move || verify_installer(key.as_deref(), &signature, bytes)?.launch(&stage),
            |_, _| UpdateError::Stage,
        )
        .await
    }
}

impl VerifiedInstaller {
    fn launch(self, stage: &Path) -> Result<Child, UpdateError> {
        let path = stage.join("setup.exe");
        std::fs::File::create_new(&path)
            .and_then(|mut file| file.write_all(&self.0))
            .map_err(|_| UpdateError::Stage)?;
        // Windows requires closing the writer before CreateProcess. Pin the
        // file against writes and renames while checking what will execute.
        let mut options = std::fs::File::options();
        options.read(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt as _;
            options.share_mode(windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ);
        }
        let mut file = options.open(&path).map_err(|_| UpdateError::Stage)?;
        if file.metadata().map_err(|_| UpdateError::Stage)?.len() != self.0.len() as u64 {
            return Err(UpdateError::Stage);
        }
        let mut buffer = [0; 16 * 1024];
        for chunk in self.0.chunks(buffer.len()) {
            let target = &mut buffer[..chunk.len()];
            file.read_exact(target).map_err(|_| UpdateError::Stage)?;
            if target != chunk {
                return Err(UpdateError::Stage);
            }
        }
        // NSIS owns the restart and must outlive the desktop runtime.
        let mut command = Command::new(path);
        #[cfg(test)]
        command.env("HOME", stage).env("USERPROFILE", stage);
        command
            .current_dir(stage)
            .args(["/P", "/UPDATE", "/R"])
            .spawn()
            .map_err(|_| UpdateError::Launch)
    }
}
