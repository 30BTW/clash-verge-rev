use crate::{config::Config, singleton, utils::dirs};
use anyhow::Result;
use clash_verge_logging::{Type, logging};
use parking_lot::Mutex;
use serde::Serialize;
use std::path::PathBuf;
use tauri_plugin_updater::UpdaterExt as _;

pub struct SilentUpdater {
    notified_version: Mutex<Option<String>>,
}

/// Kept for IPC wire compatibility even though this branch never reports an install outcome.
#[derive(Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
#[allow(dead_code)]
pub enum InstallUpdateOutcome {
    Installed,
    Cancelled,
    UpdateChanged,
}

singleton!(SilentUpdater, SILENT_UPDATER);

impl SilentUpdater {
    const fn new() -> Self {
        Self {
            notified_version: Mutex::new(None),
        }
    }
}

impl SilentUpdater {
    fn cache_dir() -> Result<PathBuf> {
        Ok(dirs::app_home_dir()?.join("update_cache"))
    }

    async fn delete_cache() {
        if let Ok(cache_dir) = Self::cache_dir()
            && cache_dir.exists()
        {
            let display = cache_dir.display().to_string();
            match tokio::task::spawn_blocking(move || std::fs::remove_dir_all(&cache_dir)).await {
                Ok(Ok(())) => logging!(info, Type::System, "Update cache deleted"),
                Ok(Err(e)) => logging!(warn, Type::System, "Failed to delete update cache {display}: {e}"),
                Err(e) => logging!(warn, Type::System, "Failed to delete update cache {display}: {e}"),
            }
        }
    }
}

pub fn is_build_to_stable(current: &str, remote: &str) -> bool {
    let Some((base, build)) = current.trim_start_matches('v').split_once('+') else {
        return false;
    };
    !build.is_empty() && !base.contains('-') && base == remote.trim_start_matches('v')
}

/// Same wire shape as the updater plugin's JS `DownloadEvent`, plus `Installing` when the
/// install starts. Kept for IPC wire compatibility while downloads are disabled.
#[derive(Clone, Serialize, specta::Type)]
#[serde(tag = "event", content = "data")]
#[allow(dead_code)]
pub enum DownloadEvent {
    #[serde(rename_all = "camelCase")]
    Started {
        content_length: Option<u64>,
    },
    #[serde(rename_all = "camelCase")]
    Progress {
        chunk_length: usize,
    },
    Finished,
    Installing,
}

impl SilentUpdater {
    /// Installs are disabled on this self-maintained branch. Keep the signature so existing
    /// IPC commands stay compatible, but always refuse before any download can start.
    #[allow(clippy::unused_async)]
    pub async fn install_update(
        &self,
        _app_handle: &tauri::AppHandle,
        _version: &str,
        _on_event: impl Fn(DownloadEvent) + Sync,
    ) -> Result<InstallUpdateOutcome> {
        Err(anyhow::anyhow!(
            "自用维护分支已禁用应用内下载与覆盖安装，请前往 GitHub Release 查看变更并按 docs/traffic-stats-porting.md 手动移植编译"
        ))
    }

    pub const fn cancel_download(&self) {}

    /// Drops any leftover downloaded update from this or an older build.
    pub async fn discard_pending(&self) {
        Self::delete_cache().await;
    }
}

impl SilentUpdater {
    async fn check_and_download(&self, app_handle: &tauri::AppHandle) -> Result<()> {
        Self::delete_cache().await;

        let auto_check = Config::verge().await.latest_arc().auto_check_update.unwrap_or(true);
        if !auto_check {
            logging!(debug, Type::System, "Silent update skipped: auto_check_update is false");
            return Ok(());
        }

        logging!(info, Type::System, "Silent updater: checking for updates...");

        let updater = app_handle.updater()?;
        let update = match updater.check().await {
            Ok(Some(update)) => update,
            Ok(None) => {
                logging!(info, Type::System, "Silent updater: no update available");
                return Ok(());
            }
            Err(e) => {
                logging!(warn, Type::System, "Silent updater: check failed: {e}");
                return Err(e.into());
            }
        };

        let version = update.version.as_str();
        logging!(info, Type::System, "Silent updater: update available: v{version}");

        let already_notified = {
            let mut notified = self.notified_version.lock();
            if notified.as_deref() == Some(version) {
                true
            } else {
                *notified = Some(version.to_owned());
                false
            }
        };
        if already_notified {
            logging!(
                info,
                Type::System,
                "Silent updater: v{version} already notified this session"
            );
            return Ok(());
        }

        let message = format!("检测到 Clash Verge 上游新版本 v{version}（自用分支已禁用自动下载，请手动移植编译）");
        logging!(info, Type::System, "{message}");
        super::handle::Handle::notice(super::notify::NoticeStatus::Info, message);
        Ok(())
    }

    pub async fn start_background_check(&self, app_handle: tauri::AppHandle) {
        // Permanent watcher: daily update cycles for the lifetime of the app.
        logging!(info, Type::System, "Silent updater: background task started");

        tokio::time::sleep(std::time::Duration::from_secs(10)).await;

        loop {
            if let Err(e) = self.check_and_download(&app_handle).await {
                logging!(warn, Type::System, "Silent updater: cycle error: {e}");
            }

            tokio::time::sleep(std::time::Duration::from_secs(24 * 60 * 60)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::is_build_to_stable;

    #[test]
    fn is_build_to_stable_matches_build_metadata_to_the_same_base() {
        assert!(is_build_to_stable("2.4.3+5", "2.4.3"));
        assert!(!is_build_to_stable("2.4.3+5", "2.4.4"));
        assert!(!is_build_to_stable("2.4.3", "2.4.3"));
        assert!(!is_build_to_stable("2.4.3-beta+5", "2.4.3"));
    }
}
