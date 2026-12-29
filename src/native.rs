//! Small AppKit/AVFoundation boundary. Only GPUI's main thread owns a player.
//! Neither notification callbacks nor the metadata worker access a GPUI entity.
use gpui::{Bounds, Pixels, Window};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    ffi::{CString, c_char, c_void},
    path::Path,
    ptr::NonNull,
    sync::OnceLock,
};

type Completion = extern "C" fn(*mut c_void, bool);
unsafe extern "C" {
    fn rune_media_info(path: *const c_char, out: *mut u32, cover: *const c_char) -> bool;
    fn rune_player_new(path: *const c_char, video: bool) -> *mut c_void;
    fn rune_player_place(p: *mut c_void, parent: *mut c_void, x: f64, y: f64, w: f64, h: f64);
    fn rune_player_status(p: *mut c_void) -> i32;
    fn rune_player_release(p: *mut c_void);
    fn rune_notifications_init(click: extern "C" fn(u64));
    fn rune_notifications_allowed(prompt: bool, ctx: *mut c_void, done: Completion);
    fn rune_notifications_post(
        key: u64,
        title: *const c_char,
        body: *const c_char,
        ctx: *mut c_void,
        done: Completion,
    );
    fn rune_notifications_clear();
}

pub fn media_info(path: &Path, cover: Option<&Path>) -> Option<(u32, (u32, u32))> {
    let file = CString::new(path.to_str()?).ok()?;
    let dest = cover.and_then(|p| CString::new(p.to_str()?).ok());
    let mut info = [0u32; 3];
    // Both paths and the three output words live for this synchronous call.
    unsafe {
        rune_media_info(
            file.as_ptr(),
            info.as_mut_ptr(),
            dest.as_ref().map_or(std::ptr::null(), |s| s.as_ptr()),
        )
        .then_some((info[0], (info[1], info[2])))
    }
}

pub struct Player(NonNull<c_void>);
impl Player {
    pub fn start(path: &Path, video: bool) -> Option<Self> {
        let file = CString::new(path.to_str()?).ok()?;
        // The bridge returns an owned +1 reference or null. NonNull keeps
        // this handle !Send and !Sync. Drop releases the single reference.
        NonNull::new(unsafe { rune_player_new(file.as_ptr(), video) }).map(Self)
    }
    pub fn place(&self, window: &Window, bounds: Bounds<Pixels>) {
        let Ok(handle) = HasWindowHandle::window_handle(window) else {
            return;
        };
        let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
            return;
        };
        let points = |p: Pixels| f64::from(f32::from(p));
        // GPUI owns the NSView for the duration of this paint call.
        unsafe {
            rune_player_place(
                self.0.as_ptr(),
                handle.ns_view.as_ptr(),
                points(bounds.left()),
                points(bounds.top()),
                points(bounds.size.width),
                points(bounds.size.height),
            );
        }
    }
    pub fn status(&self) -> i32 {
        unsafe { rune_player_status(self.0.as_ptr()) }
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        unsafe { rune_player_release(self.0.as_ptr()) }
    }
}

static CLICKS: OnceLock<async_channel::Sender<u64>> = OnceLock::new();
extern "C" fn clicked(key: u64) {
    if let Some(sender) = CLICKS.get() {
        let _ = sender.try_send(key);
    }
}
pub fn install_notifications() -> async_channel::Receiver<u64> {
    let (tx, rx) = async_channel::bounded(16);
    if CLICKS.set(tx).is_ok() {
        unsafe { rune_notifications_init(clicked) }
    }
    rx
}

extern "C" fn completed(ctx: *mut c_void, value: bool) {
    // Each native operation invokes this once, including the unavailable
    // path. The channel may already have closed on logout or window close.
    let sender = unsafe { Box::from_raw(ctx.cast::<async_channel::Sender<bool>>()) };
    let _ = sender.try_send(value);
}
async fn result(start: impl FnOnce(*mut c_void)) -> bool {
    let (tx, rx) = async_channel::bounded::<bool>(1);
    start(Box::into_raw(Box::new(tx)).cast());
    rx.recv().await.unwrap_or(false)
}
pub async fn allowed(prompt: bool) -> bool {
    if cfg!(test) {
        return false;
    }
    result(|ctx| unsafe { rune_notifications_allowed(prompt, ctx, completed) }).await
}
pub async fn post(key: u64, title: String, body: String) -> bool {
    if cfg!(test) {
        return false;
    }
    let (Ok(title), Ok(body)) = (CString::new(title), CString::new(body)) else {
        return false;
    };
    result(|ctx| unsafe {
        rune_notifications_post(key, title.as_ptr(), body.as_ptr(), ctx, completed)
    })
    .await
}
pub fn clear_notifications() {
    if !cfg!(test) {
        unsafe { rune_notifications_clear() }
    }
}

#[cfg(not(test))]
pub fn pasted_file() -> Option<std::path::PathBuf> {
    use std::os::unix::ffi::OsStrExt;
    unsafe extern "C" {
        fn rune_pasted_file(out: *mut c_char, capacity: usize) -> bool;
    }
    let mut bytes = [0u8; 4096];
    // The pasteboard writes at most capacity bytes during this call.
    if !unsafe { rune_pasted_file(bytes.as_mut_ptr().cast(), bytes.len()) } {
        return None;
    }
    let path = std::ffi::CStr::from_bytes_until_nul(&bytes).ok()?;
    Some(std::ffi::OsStr::from_bytes(path.to_bytes()).into())
}
