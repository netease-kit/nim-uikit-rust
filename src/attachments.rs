//! Attachment input is scoped to the chat composer. The only action that
//! reads a pasteboard is an explicit Paste; no background polling.
use super::*;
use gpui::ClipboardEntry;
use std::io::{Cursor, Read, Write};
use store::PickedFile;

const LIMIT: u64 = 100 * 1024 * 1024;
const IMAGE_LIMIT: u64 = 20 * 1024 * 1024;
const TOO_LARGE: &str = "文件/视频大小最大支持100Mb";
const INVALID: &str = "粘贴文件失败";
type Prepared = Result<PickedFile, &'static str>;

fn prepare_file(path: PathBuf, requested: Option<&'static str>) -> Prepared {
    let info = std::fs::symlink_metadata(&path).map_err(|_| "文件不存在，请重新选择")?;
    if !path.is_absolute() || !info.is_file() {
        return Err("请选择单个文件");
    }
    if info.len() > LIMIT {
        return Err(TOO_LARGE);
    }
    let kind = requested.unwrap_or_else(|| {
        match path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase()
            .as_str()
        {
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "tif" | "tiff" => "image",
            "mp4" | "mov" | "mkv" | "webm" | "m4v" => "video",
            _ => "file",
        }
    });
    let kind = if kind == "image" && info.len() > IMAGE_LIMIT {
        "file"
    } else {
        kind
    };
    #[cfg(target_os = "macos")]
    if matches!(kind, "video" | "audio") {
        let (duration, size) = native::media_info(&path, None).unwrap_or_default();
        return Ok(PickedFile::local(kind, path, size, duration));
    }
    let size = if kind == "image" {
        image::image_dimensions(&path).map_err(|_| "图片加载失败")?
    } else {
        (0, 0)
    };
    Ok(PickedFile::local(kind, path, size, 0))
}

// Snapshot file URLs once, off the UI thread. Later edits to the original,
// clipboard changes or a moved file must not change what the user previews.
#[cfg(any(target_os = "macos", test))]
fn prepare_pasted_file(path: PathBuf) -> Prepared {
    let info = std::fs::symlink_metadata(&path).map_err(|_| "文件不存在，请重新选择")?;
    if !path.is_absolute() || !info.is_file() {
        return Err("请选择单个文件");
    }
    if info.len() > LIMIT {
        return Err(TOO_LARGE);
    }
    let dir = tempfile::tempdir().map_err(|_| INVALID)?;
    let snapshot = dir.path().join(path.file_name().ok_or(INVALID)?);
    let mut input = std::fs::File::open(&path)
        .map_err(|_| INVALID)?
        .take(LIMIT + 1);
    let mut output = std::fs::File::create_new(&snapshot).map_err(|_| INVALID)?;
    let len = std::io::copy(&mut input, &mut output).map_err(|_| INVALID)?;
    if len > LIMIT {
        return Err(TOO_LARGE);
    }
    if len != info.len() {
        return Err(INVALID);
    }
    drop(output);
    Ok(prepare_file(snapshot, None)?.with_snapshot(dir))
}

fn prepare_image(image: Image) -> Prepared {
    if image.bytes.len() as u64 > LIMIT {
        return Err(TOO_LARGE);
    }
    // Verify the bytes. The declared clipboard format can be different from
    // the encoded data; macOS screenshots commonly arrive as TIFF.
    let mut reader = image::ImageReader::new(Cursor::new(&image.bytes))
        .with_guessed_format()
        .map_err(|_| INVALID)?;
    let format = reader.format().ok_or(INVALID)?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    limits.max_alloc = Some(160 * 1024 * 1024);
    reader.limits(limits);
    let decoded = reader.decode().map_err(|_| INVALID)?;
    let size = (decoded.width(), decoded.height());
    let (extension, convert) = match format {
        image::ImageFormat::Png => (".png", false),
        image::ImageFormat::Jpeg => (".jpg", false),
        image::ImageFormat::WebP => (".webp", false),
        image::ImageFormat::Gif => (".gif", false),
        _ => (".png", true),
    };
    let dir = tempfile::tempdir().map_err(|_| INVALID)?;
    let path = dir.path().join(format!(
        "clipboard-{}{extension}",
        uuid::Uuid::new_v4().simple()
    ));
    let mut file = std::fs::File::create_new(&path).map_err(|_| INVALID)?;
    if convert {
        decoded
            .write_to(&mut file, image::ImageFormat::Png)
            .map_err(|_| INVALID)?;
    } else {
        file.write_all(&image.bytes).map_err(|_| INVALID)?;
    }
    let len = file.metadata().map_err(|_| INVALID)?.len();
    if len > LIMIT {
        return Err(TOO_LARGE);
    }
    let kind = if len > IMAGE_LIMIT { "file" } else { "image" };
    Ok(PickedFile::local(kind, path, size, 0).with_snapshot(dir))
}

#[derive(Clone, Copy, PartialEq)]
enum InputSource {
    Paste,
    Pick,
}

impl ImKitApp {
    fn stage_attachment(
        &mut self,
        source: InputSource,
        prepare: impl FnOnce() -> Prepared + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.page != Page::Conversations
            || self.chat_layer != ChatLayer::Chat
            || self.close_ui.prompt.is_some()
            || self.store.blocked_composer().is_some()
        {
            return;
        }
        let Some(ticket) = self.store.messages.begin_pick() else {
            self.show_toast(ToastKind::Info, t("请先结束编辑，再选择附件"), cx);
            return;
        };
        cx.notify();
        let task = cx.background_executor().spawn(async move { prepare() });
        self.run_request(cx, task, move |app, result, cx| {
            let error = result.as_ref().err().copied();
            if !app.store.messages.finish_pick(ticket, result.ok()) {
                return;
            }
            if let Some(message) = error {
                app.show_toast(ToastKind::Error, t(message), cx);
                return;
            }
            // A paste is an explicit send in Electron. Completion must still own
            // the same picker ticket and belong to an active, writable chat.
            if source == InputSource::Paste
                && app.sdk_initialized
                && app.window_active
                && app.page == Page::Conversations
                && app.chat_layer == ChatLayer::Chat
                && app.close_ui.prompt.is_none()
                && app.chat_settings.is_none()
                && !app.search_open
                && !app.message_search_open
                && app.store.blocked_composer().is_none()
                && app.store.messages.picked_filename().is_some()
                && app.store.messages.can_send()
            {
                app.send_message(cx);
            }
        });
    }

    pub(super) fn stage_path(
        &mut self,
        path: PathBuf,
        requested: Option<&'static str>,
        cx: &mut Context<Self>,
    ) {
        self.stage_attachment(InputSource::Pick, move || prepare_file(path, requested), cx);
    }

    pub(super) fn drop_files(
        &mut self,
        paths: &gpui::ExternalPaths,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let [file] = paths.paths() else {
            self.show_toast(ToastKind::Info, t("请选择单个文件"), cx);
            return;
        };
        self.stage_path(file.clone(), None, cx);
    }

    pub(super) fn paste_composer(
        &mut self,
        _: &ui::text_input::Paste,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        let editor = self.text_inputs["message-composer"].clone();
        if self.page != Page::Conversations
            || self.chat_layer != ChatLayer::Chat
            || self.store.messages.selected().is_none()
            || self.store.messages.selecting()
            || self.store.blocked_composer().is_some()
            || !editor.read(cx).focus_handle().is_focused(window)
            || self.close_ui.prompt.is_some()
        {
            return;
        }
        #[cfg(all(target_os = "macos", not(test)))]
        if let Some(path) = native::pasted_file() {
            self.stage_attachment(InputSource::Paste, move || prepare_pasted_file(path), cx);
            return;
        }
        let Some(item) = cx.read_from_clipboard() else {
            return;
        };
        if item
            .entries()
            .iter()
            .any(|e| matches!(e, ClipboardEntry::Image(_)))
        {
            if let Some(ClipboardEntry::Image(image)) = item
                .into_entries()
                .find(|e| matches!(e, ClipboardEntry::Image(_)))
            {
                self.stage_attachment(InputSource::Paste, move || prepare_image(image), cx);
            }
        } else if let Some(text) = item.text() {
            use gpui::EntityInputHandler;
            editor.update(cx, |e, cx| e.replace_text_in_range(None, &text, window, cx));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paste_snapshots_are_isolated_and_limit_files_before_copy() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("图片 1.png");
        image::RgbImage::new(20, 10).save(&path).unwrap();
        let data = std::fs::read(&path).unwrap();
        let mut s = store::MessageStore::default();
        s.select("me|1|a".into());
        let ticket = s.begin_pick().unwrap();
        assert!(s.finish_pick(ticket, Some(prepare_pasted_file(path.clone()).unwrap())));
        let copy = s.picked_image().unwrap().to_owned();
        assert_ne!(copy, path);
        assert_eq!(s.picked_filename(), Some("图片 1.png"));
        std::fs::write(&path, b"new bytes").unwrap();
        assert_eq!(std::fs::read(&copy).unwrap(), data);
        s.select("me|1|b".into());
        assert!(s.picked_filename().is_none());
        s.select("me|1|a".into());
        assert_eq!(s.picked_image(), Some(copy.as_path()));
        s.unpick_attachment();
        assert!(!copy.exists() && path.exists());
        for name in ["big.png", "big.mp4", "big.txt"] {
            let path = dir.path().join(name);
            std::fs::File::create(&path)
                .unwrap()
                .set_len(LIMIT + 1)
                .unwrap();
            assert!(matches!(prepare_pasted_file(path), Err(TOO_LARGE)));
        }
    }

    #[test]
    fn actual_format_and_temporary_ownership_survive_failed_sends() {
        let mut data = Cursor::new(Vec::new());
        image::DynamicImage::new_rgba8(20, 10)
            .write_to(&mut data, image::ImageFormat::Tiff)
            .unwrap();
        let image = Image::from_bytes(ImageFormat::Tiff, data.into_inner());
        let mut state = store::MessageStore::default();
        state.select("a".into());
        let first = state.begin_pick().unwrap();
        let next = state.begin_pick().unwrap();
        assert!(!state.finish_pick(first, None));
        assert!(state.picking() && !state.can_send());
        assert!(state.finish_pick(next, Some(prepare_image(image).unwrap())));
        let path = state.picked_image().unwrap().to_path_buf();
        assert_eq!(image::image_dimensions(&path).unwrap(), (20, 10));
        assert!(path.ends_with(state.picked_filename().unwrap()));
        assert_eq!(path.extension().unwrap(), "png");
        let send = state.begin_send().unwrap();
        state.select("b".into());
        assert!(!state.finish_send(send, None));
        assert!(path.is_file());
        state.select("a".into());
        assert_eq!(state.picked_image(), Some(path.as_path()));
        let send = state.begin_send().unwrap();
        assert!(state.finish_send(send, Some(nim::Message::default())));
        assert!(!path.exists());
        assert!(prepare_image(Image::empty()).is_err());
        let nav = state.begin_pick().unwrap();
        state.select("b".into());
        assert!(!state.finish_pick(nav, None));
        let esc = state.begin_pick().unwrap();
        state.unpick_attachment();
        assert!(!state.finish_pick(esc, None));
    }
}
