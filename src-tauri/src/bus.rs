//! 后台线程到原生界面的事件通道。

use crate::library::LibraryItem;
use crate::model::{Asset, ExportProgress, MusicTrack, Project};
use crate::services::ImportVideoCandidate;
use crate::updater::{UpdateInfo, UpdateProgress};
use parking_lot::Mutex;
use std::path::PathBuf;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub enum AppEvent {
    ProjectPreviews {
        project_id: String,
        paths: Vec<Option<PathBuf>>,
        error: Option<String>,
    },
    ImportInspect {
        token: u64,
        candidates: Vec<ImportVideoCandidate>,
        error: Option<String>,
    },
    ImportPreview {
        token: u64,
        source: String,
        result: Result<PathBuf, String>,
    },
    ThumbsReady {
        project_id: String,
        asset_index: usize,
        items: Vec<(f64, PathBuf)>,
        error: Option<String>,
    },
    WaveformReady {
        project_id: String,
        asset_index: usize,
        peaks: Vec<f32>,
    },
    BgImageSelected {
        project_id: String,
        result: Result<String, String>,
    },
    MusicSelected {
        project_id: String,
        source: String,
        result: Result<MusicTrack, String>,
    },
    ExportProgress {
        token: u64,
        progress: ExportProgress,
    },
    ExportDone {
        token: u64,
        result: Result<String, String>,
    },
    UpdateChecked(Result<UpdateInfo, String>),
    UpdateProgress {
        token: u64,
        progress: UpdateProgress,
    },
    UpdateDownloaded {
        token: u64,
        result: Result<String, String>,
    },
    LibraryLoaded(Result<Vec<LibraryItem>, String>),
    ImportDone {
        token: u64,
        result: Result<(Option<Project>, Vec<Asset>), String>,
    },
    PosterReady {
        project_id: String,
        path: Option<PathBuf>,
    },
    Toast {
        text: String,
        ok: bool,
    },
}

#[derive(Clone, Default)]
pub struct Bus {
    inner: Arc<Mutex<Vec<AppEvent>>>,
}

impl Bus {
    pub fn new() -> Self {
        Self { inner: Arc::new(Mutex::new(Vec::new())) }
    }

    pub fn push(&self, event: AppEvent) {
        self.inner.lock().push(event);
    }

    pub fn drain(&self) -> Vec<AppEvent> {
        let mut items = self.inner.lock();
        std::mem::take(&mut *items)
    }
}
