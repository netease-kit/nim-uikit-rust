//! One active audio clip or video per login. Dropping or replacing the
//! playback cancels the download and makes late completions harmless.
use crate::{model::AttachmentPreview, sdk};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

const MAX_MEDIA: u64 = 256 * 1024 * 1024;
#[derive(Default)]
struct Transfer {
    cancelled: AtomicBool,
    bytes: AtomicU64,
}

pub struct MediaRequest {
    attachment: AttachmentPreview,
    transfer: Arc<Transfer>,
}
pub struct MediaFile {
    pub path: PathBuf,
    _temp: Option<tempfile::TempPath>,
}

impl MediaRequest {
    pub fn prepare(self) -> Result<MediaFile, String> {
        if self.transfer.cancelled.load(Ordering::Acquire) {
            return Err("已停止播放".into());
        }
        let a = self.attachment;
        let path = PathBuf::from(a.path.strip_prefix("file://").unwrap_or(&a.path));
        if path.is_absolute() && path.is_file() {
            return Ok(MediaFile { path, _temp: None });
        }
        if a.url.is_empty() {
            return Err("本地附件已不存在".into());
        }
        if a.size > MAX_MEDIA {
            return Err("媒体超过 256 MB，请下载后播放".into());
        }
        let ext = Path::new(&a.name)
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let suffix = match ext.as_str() {
            "wav" | "mp3" | "aac" | "m4a" | "amr" | "mov" | "mp4" | "webm" | "mkv" => {
                format!(".{ext}")
            }
            _ if a.kind == "视频" => ".mp4".into(),
            _ => ".aac".into(),
        };
        let mut file = tempfile::Builder::new()
            .suffix(&suffix)
            .tempfile()
            .map_err(|_| "无法创建媒体临时文件")?;
        sdk::stream_nos(
            &a.url,
            MAX_MEDIA,
            std::time::Duration::from_secs(120),
            &mut file,
            |bytes| {
                self.transfer.bytes.store(bytes, Ordering::Relaxed);
                !self.transfer.cancelled.load(Ordering::Acquire)
            },
        )?;
        let temp = file.into_temp_path();
        Ok(MediaFile {
            path: temp.to_path_buf(),
            _temp: Some(temp),
        })
    }
}

pub struct Playback {
    id: String,
    video: bool,
    size: u64,
    transfer: Arc<Transfer>,
    pub file: Option<MediaFile>,
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.transfer.cancelled.store(true, Ordering::Release);
    }
}

impl Playback {
    pub fn begin(id: String, attachment: AttachmentPreview) -> (Self, MediaRequest) {
        let transfer = Arc::new(Transfer::default());
        let state = Self {
            id,
            video: attachment.kind == "视频",
            size: attachment.size,
            transfer: transfer.clone(),
            file: None,
        };
        (
            state,
            MediaRequest {
                attachment,
                transfer,
            },
        )
    }
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn video(&self) -> bool {
        self.video
    }
    pub fn percent(&self) -> Option<u64> {
        (self.size != 0)
            .then(|| (self.transfer.bytes.load(Ordering::Relaxed) * 100 / self.size).min(100))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replacing_media_cancels_only_older_transfer_and_keeps_owners_file() {
        let local = tempfile::NamedTempFile::new().unwrap();
        let media = AttachmentPreview {
            kind: "音频".into(),
            path: local.path().to_str().unwrap().into(),
            ..Default::default()
        };
        let (previous, old) = Playback::begin("a".into(), media.clone());
        let (active, current) = Playback::begin("b".into(), media);
        drop(previous);
        assert!(old.prepare().is_err());
        let file = current.prepare().unwrap();
        assert_eq!(file.path, local.path());
        drop((active, file));
        assert!(local.path().exists());
        let (_state, oversize) = Playback::begin(
            "c".into(),
            AttachmentPreview {
                kind: "视频".into(),
                size: MAX_MEDIA + 1,
                url: "https://example.invalid/video".into(),
                ..Default::default()
            },
        );
        assert!(oversize.prepare().is_err());
    }
}
