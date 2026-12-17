use serde::Serialize;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_updater::{Update, UpdaterExt};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateStage {
    Idle,
    Checking,
    UpToDate,
    Available,
    Downloading,
    Downloaded,
    Installing,
    Error,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateStatus {
    pub stage: UpdateStage,
    pub current_version: String,
    pub version: Option<String>,
    pub date: Option<String>,
    pub notes: Option<String>,
    pub downloaded_bytes: u64,
    pub content_length: Option<u64>,
    pub error: Option<String>,
}

impl Default for UpdateStatus {
    fn default() -> Self {
        Self {
            stage: UpdateStage::Idle,
            current_version: String::new(),
            version: None,
            date: None,
            notes: None,
            downloaded_bytes: 0,
            content_length: None,
            error: None,
        }
    }
}

#[derive(Default)]
struct UpdaterRuntime {
    status: UpdateStatus,
    update: Option<Update>,
    downloaded: Option<Vec<u8>>,
    task: Option<tauri::async_runtime::JoinHandle<()>>,
    generation: u64,
}

#[derive(Default)]
pub struct UpdaterManager {
    inner: Mutex<UpdaterRuntime>,
}

impl UpdaterManager {
    fn lock(&self) -> Result<MutexGuard<'_, UpdaterRuntime>, String> {
        self.inner
            .lock()
            .map_err(|_| "更新状态锁已损坏".to_string())
    }

    fn snapshot_locked(runtime: &UpdaterRuntime) -> UpdateStatus {
        runtime.status.clone()
    }

    pub fn snapshot(&self) -> Result<UpdateStatus, String> {
        let runtime = self.lock()?;
        Ok(Self::snapshot_locked(&runtime))
    }

    fn begin_check(&self, current_version: &str) -> Result<u64, String> {
        let mut runtime = self.lock()?;
        if runtime.status.stage == UpdateStage::Installing {
            return Err("正在安装更新，无法重新检查".into());
        }
        if let Some(task) = runtime.task.take() {
            task.abort();
        }
        runtime.generation = runtime.generation.wrapping_add(1);
        runtime.update = None;
        runtime.downloaded = None;
        runtime.status = UpdateStatus {
            stage: UpdateStage::Checking,
            current_version: current_version.to_string(),
            ..UpdateStatus::default()
        };
        Ok(runtime.generation)
    }

    fn finish_check_available(&self, generation: u64, update: Update) -> UpdateStatus {
        let Ok(mut runtime) = self.lock() else {
            return UpdateStatus {
                stage: UpdateStage::Error,
                error: Some("更新状态锁已损坏".into()),
                ..UpdateStatus::default()
            };
        };
        if runtime.generation != generation {
            return Self::snapshot_locked(&runtime);
        }
        runtime.status.stage = UpdateStage::Available;
        runtime.status.version = Some(update.version.clone());
        runtime.status.date = update.date.map(|date| date.to_string());
        runtime.status.notes = update.body.clone();
        runtime.status.error = None;
        runtime.update = Some(update);
        Self::snapshot_locked(&runtime)
    }

    fn finish_check_empty(&self, generation: u64) -> UpdateStatus {
        let Ok(mut runtime) = self.lock() else {
            return UpdateStatus {
                stage: UpdateStage::Error,
                error: Some("更新状态锁已损坏".into()),
                ..UpdateStatus::default()
            };
        };
        if runtime.generation == generation {
            runtime.status.stage = UpdateStage::UpToDate;
            runtime.status.error = None;
            runtime.update = None;
            runtime.downloaded = None;
        }
        Self::snapshot_locked(&runtime)
    }

    fn fail_check(&self, generation: u64, error: String) -> UpdateStatus {
        let Ok(mut runtime) = self.lock() else {
            return UpdateStatus {
                stage: UpdateStage::Error,
                error: Some("更新状态锁已损坏".into()),
                ..UpdateStatus::default()
            };
        };
        if runtime.generation == generation {
            runtime.status.stage = UpdateStage::Error;
            runtime.status.error = Some(error);
            runtime.update = None;
            runtime.downloaded = None;
        }
        Self::snapshot_locked(&runtime)
    }

    fn begin_download(&self) -> Result<(Update, u64), String> {
        let mut runtime = self.lock()?;
        if !matches!(
            runtime.status.stage,
            UpdateStage::Available | UpdateStage::Error
        ) {
            return Err("当前没有可下载的更新".into());
        }
        let update = runtime
            .update
            .clone()
            .ok_or_else(|| "更新信息已失效，请重新检查更新".to_string())?;
        if let Some(task) = runtime.task.take() {
            task.abort();
        }
        runtime.generation = runtime.generation.wrapping_add(1);
        runtime.downloaded = None;
        runtime.status.stage = UpdateStage::Downloading;
        runtime.status.downloaded_bytes = 0;
        runtime.status.content_length = None;
        runtime.status.error = None;
        Ok((update, runtime.generation))
    }

    fn progress(&self, generation: u64, chunk_length: usize, content_length: Option<u64>) {
        let Ok(mut runtime) = self.lock() else {
            return;
        };
        if runtime.generation != generation || runtime.status.stage != UpdateStage::Downloading {
            return;
        }
        runtime.status.downloaded_bytes = runtime
            .status
            .downloaded_bytes
            .saturating_add(chunk_length as u64);
        if content_length.is_some() {
            runtime.status.content_length = content_length;
        }
    }

    fn finish_download(&self, generation: u64, bytes: Vec<u8>) -> UpdateStatus {
        let Ok(mut runtime) = self.lock() else {
            return UpdateStatus {
                stage: UpdateStage::Error,
                error: Some("更新状态锁已损坏".into()),
                ..UpdateStatus::default()
            };
        };
        if runtime.generation == generation {
            runtime.status.stage = UpdateStage::Downloaded;
            runtime.status.downloaded_bytes = bytes.len() as u64;
            runtime.status.content_length = Some(bytes.len() as u64);
            runtime.status.error = None;
            runtime.downloaded = Some(bytes);
            runtime.task = None;
        }
        Self::snapshot_locked(&runtime)
    }

    fn fail_download(&self, generation: u64, error: String) -> UpdateStatus {
        let Ok(mut runtime) = self.lock() else {
            return UpdateStatus {
                stage: UpdateStage::Error,
                error: Some("更新状态锁已损坏".into()),
                ..UpdateStatus::default()
            };
        };
        if runtime.generation == generation {
            runtime.status.stage = UpdateStage::Error;
            runtime.status.error = Some(error);
            runtime.downloaded = None;
            runtime.task = None;
        }
        Self::snapshot_locked(&runtime)
    }

    fn attach_task(
        &self,
        generation: u64,
        task: tauri::async_runtime::JoinHandle<()>,
    ) -> Result<(), String> {
        let mut runtime = self.lock()?;
        if runtime.generation != generation {
            task.abort();
            return Err("安装包任务已被新的更新操作替代".into());
        }
        if runtime.status.stage != UpdateStage::Downloading {
            // A very fast download can finish before its JoinHandle is attached. Never
            // leave that completed handle behind for the next update operation.
            task.abort();
            return Ok(());
        }
        runtime.task = Some(task);
        Ok(())
    }

    fn cancel(&self) -> Result<UpdateStatus, String> {
        let mut runtime = self.lock()?;
        match runtime.status.stage {
            UpdateStage::Installing => return Err("正在安装更新，无法取消".into()),
            UpdateStage::Downloading => {
                if let Some(task) = runtime.task.take() {
                    task.abort();
                }
                runtime.generation = runtime.generation.wrapping_add(1);
                runtime.downloaded = None;
                runtime.status.stage = UpdateStage::Available;
                runtime.status.downloaded_bytes = 0;
                runtime.status.content_length = None;
                runtime.status.error = None;
            }
            UpdateStage::Downloaded => {
                runtime.downloaded = None;
                runtime.status.stage = UpdateStage::Available;
                runtime.status.downloaded_bytes = 0;
                runtime.status.content_length = None;
            }
            UpdateStage::Checking => {
                return Err("正在检查更新，暂时无法取消".into());
            }
            _ => {
                runtime.downloaded = None;
            }
        }
        Ok(Self::snapshot_locked(&runtime))
    }

    fn begin_install(&self) -> Result<(Update, Vec<u8>, u64), String> {
        let mut runtime = self.lock()?;
        if runtime.status.stage != UpdateStage::Downloaded {
            return Err("请先下载更新安装包".into());
        }
        let update = runtime
            .update
            .clone()
            .ok_or_else(|| "更新信息已失效，请重新检查更新".to_string())?;
        let bytes = runtime
            .downloaded
            .take()
            .ok_or_else(|| "安装包已失效，请重新下载".to_string())?;
        let generation = runtime.generation;
        runtime.task = None;
        runtime.status.stage = UpdateStage::Installing;
        runtime.status.error = None;
        Ok((update, bytes, generation))
    }

    fn fail_install(&self, generation: u64, _bytes: Vec<u8>, error: String) -> UpdateStatus {
        let Ok(mut runtime) = self.lock() else {
            return UpdateStatus {
                stage: UpdateStage::Error,
                error: Some("更新状态锁已损坏".into()),
                ..UpdateStatus::default()
            };
        };
        if runtime.generation == generation {
            runtime.status.stage = UpdateStage::Error;
            runtime.status.error = Some(error);
            runtime.downloaded = None;
        }
        Self::snapshot_locked(&runtime)
    }

    fn fail_install_without_bytes(&self, generation: u64, error: String) -> UpdateStatus {
        let Ok(mut runtime) = self.lock() else {
            return UpdateStatus {
                stage: UpdateStage::Error,
                error: Some("更新状态锁已损坏".into()),
                ..UpdateStatus::default()
            };
        };
        if runtime.generation == generation {
            runtime.status.stage = UpdateStage::Error;
            runtime.status.error = Some(error);
            runtime.downloaded = None;
        }
        Self::snapshot_locked(&runtime)
    }
}

#[tauri::command]
pub async fn updater_check(app: AppHandle) -> Result<UpdateStatus, String> {
    let manager = app.state::<UpdaterManager>();
    let current_version = app.package_info().version.to_string();
    let generation = manager.begin_check(&current_version)?;

    let updater = match app.updater() {
        Ok(updater) => updater,
        Err(error) => {
            return Ok(manager.fail_check(generation, format!("初始化更新器失败：{error}")));
        }
    };

    match updater.check().await {
        Ok(Some(update)) => Ok(manager.finish_check_available(generation, update)),
        Ok(None) => Ok(manager.finish_check_empty(generation)),
        Err(error) => Ok(manager.fail_check(generation, format!("检查更新失败：{error}"))),
    }
}

#[tauri::command]
pub fn updater_download(app: AppHandle) -> Result<UpdateStatus, String> {
    let manager = app.state::<UpdaterManager>();
    let (update, generation) = manager.begin_download()?;
    let task_app = app.clone();
    let task = tauri::async_runtime::spawn(async move {
        let manager = task_app.state::<UpdaterManager>();
        let result = update
            .download(
                |chunk_length, content_length| {
                    manager.progress(generation, chunk_length, content_length);
                },
                || {},
            )
            .await;
        match result {
            Ok(bytes) => {
                manager.finish_download(generation, bytes);
            }
            Err(error) => {
                manager.fail_download(generation, format!("下载更新失败：{error}"));
            }
        }
    });
    manager.attach_task(generation, task)?;
    manager.snapshot()
}

#[tauri::command]
pub fn updater_status(
    app: AppHandle,
    manager: State<'_, UpdaterManager>,
) -> Result<UpdateStatus, String> {
    let mut status = manager.snapshot()?;
    if status.current_version.is_empty() {
        status.current_version = app.package_info().version.to_string();
    }
    Ok(status)
}

#[tauri::command]
pub fn updater_cancel(manager: State<'_, UpdaterManager>) -> Result<UpdateStatus, String> {
    manager.cancel()
}

#[tauri::command]
pub async fn updater_install(app: AppHandle) -> Result<UpdateStatus, String> {
    let manager = app.state::<UpdaterManager>();
    let (update, bytes, generation) = manager.begin_install()?;
    let installed = tauri::async_runtime::spawn_blocking(move || {
        let result = update.restart_after_install(true).install(&bytes);
        (result, bytes)
    })
    .await;
    match installed {
        Ok((Ok(()), _bytes)) => manager.snapshot(),
        Ok((Err(error), bytes)) => {
            Ok(manager.fail_install(generation, bytes, format!("安装更新失败：{error}")))
        }
        Err(error) => Ok(
            manager.fail_install_without_bytes(generation, format!("安装更新任务失败：{error}"))
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_status_uses_camel_case_and_kebab_stage() {
        let value = serde_json::to_value(UpdateStatus {
            stage: UpdateStage::UpToDate,
            current_version: "0.2.0-beta.1".into(),
            ..UpdateStatus::default()
        })
        .unwrap();

        assert_eq!(value["stage"], "up-to-date");
        assert_eq!(value["currentVersion"], "0.2.0-beta.1");
        assert!(value.get("downloadedBytes").is_some());
        assert!(value.get("contentLength").is_some());
    }

    #[test]
    fn check_lifecycle_reaches_up_to_date_and_error_stages() {
        let manager = UpdaterManager::default();
        let generation = manager.begin_check("0.2.0-beta.1").unwrap();
        assert_eq!(manager.snapshot().unwrap().stage, UpdateStage::Checking);

        manager.finish_check_empty(generation);
        assert_eq!(manager.snapshot().unwrap().stage, UpdateStage::UpToDate);

        let generation = manager.begin_check("0.2.0-beta.1").unwrap();
        let status = manager.fail_check(generation, "网络不可用".into());
        assert_eq!(status.stage, UpdateStage::Error);
        assert_eq!(status.error.as_deref(), Some("网络不可用"));
    }

    #[test]
    fn download_and_install_are_rejected_before_an_update_exists() {
        let manager = UpdaterManager::default();
        assert!(manager.begin_download().is_err());
        assert!(manager.begin_install().is_err());
    }

    #[test]
    fn checking_cannot_be_cancelled_mid_flight() {
        let manager = UpdaterManager::default();
        manager.begin_check("0.2.0-beta.1").unwrap();
        assert!(manager.cancel().is_err());
        assert_eq!(manager.snapshot().unwrap().stage, UpdateStage::Checking);
    }

    #[test]
    fn failed_install_reports_error_and_requires_redownload() {
        let manager = UpdaterManager::default();
        {
            let mut runtime = manager.inner.lock().unwrap();
            runtime.generation = 3;
            runtime.status.stage = UpdateStage::Downloaded;
            runtime.status.version = Some("0.2.0-beta.3".into());
            runtime.downloaded = Some(vec![0x4d, 0x5a]);
        }

        let status =
            manager.fail_install(3, vec![0x4d, 0x5a], "安装更新失败：签名校验不通过".into());

        assert_eq!(status.stage, UpdateStage::Error);
        assert_eq!(
            status.error.as_deref(),
            Some("安装更新失败：签名校验不通过")
        );
        // 签名校验失败后不能直接重试安装，只能重新检查或重新下载。
        assert!(manager.begin_install().is_err());
    }
}
