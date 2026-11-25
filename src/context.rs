use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct ActiveWindowInfo {
    pub process_name: String,
    pub window_title: String,
}

#[derive(Debug, Clone)]
pub enum ContextEvent {
    ActiveWindowChanged(ActiveWindowInfo),
    ClipboardTextChanged(String),
    IdleSeconds(u64),
}

pub struct ContextWatcher {
    pub rx: mpsc::Receiver<ContextEvent>,
    ignore_clipboard: Arc<Mutex<Option<String>>>,
    watch_windows: Arc<AtomicBool>,
    watch_clipboard: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
}

impl ContextWatcher {
    pub fn spawn(
        egui_ctx: eframe::egui::Context,
        initial_watch_windows: bool,
        initial_watch_clipboard: bool,
    ) -> Self {
        let (tx, rx) = mpsc::channel();
        let ignore_clipboard = Arc::new(Mutex::new(None::<String>));
        let watch_windows = Arc::new(AtomicBool::new(initial_watch_windows));
        let watch_clipboard = Arc::new(AtomicBool::new(initial_watch_clipboard));
        let stop_flag = Arc::new(AtomicBool::new(false));

        let ignore_cb = Arc::clone(&ignore_clipboard);
        let ww = Arc::clone(&watch_windows);
        let wc = Arc::clone(&watch_clipboard);
        let stop = Arc::clone(&stop_flag);

        thread::spawn(move || {
            let mut last_window_key = String::new();
            let mut last_clip = String::new();
            let mut clipboard = arboard::Clipboard::new().ok();

            // Seed initial clipboard text so we don't fire on stale content at launch
            if let Some(cb) = clipboard.as_mut() {
                if let Ok(text) = cb.get_text() {
                    last_clip = text;
                }
            }

            let mut tick: u64 = 0;

            while !stop.load(Ordering::Relaxed) {
                tick = tick.wrapping_add(1);

                // 1. Poll active window
                if ww.load(Ordering::Relaxed) {
                    if let Some(info) = query_active_window() {
                        let key = format!("{}|{}", info.process_name, info.window_title);
                        if key != last_window_key && !info.window_title.trim().is_empty() {
                            last_window_key = key;
                            let _ = tx.send(ContextEvent::ActiveWindowChanged(info));
                            egui_ctx.request_repaint();
                        }
                    }
                }

                // 2. Poll clipboard text
                if wc.load(Ordering::Relaxed) {
                    if clipboard.is_none() {
                        clipboard = arboard::Clipboard::new().ok();
                    }
                    if let Some(cb) = clipboard.as_mut() {
                        if let Ok(text) = cb.get_text() {
                            if text != last_clip && !text.trim().is_empty() {
                                last_clip = text.clone();
                                let should_ignore = ignore_cb
                                    .lock()
                                    .ok()
                                    .map(|mut guard| {
                                        if guard.as_deref() == Some(text.as_str()) {
                                            *guard = None;
                                            true
                                        } else {
                                            false
                                        }
                                    })
                                    .unwrap_or(false);

                                if !should_ignore {
                                    let _ = tx.send(ContextEvent::ClipboardTextChanged(text));
                                    egui_ctx.request_repaint();
                                }
                            }
                        }
                    }
                }

                // 3. Poll system idle time every ~4 seconds
                if tick.is_multiple_of(5) {
                    if let Some(idle_secs) = query_idle_seconds() {
                        let _ = tx.send(ContextEvent::IdleSeconds(idle_secs));
                    }
                }

                thread::sleep(Duration::from_millis(750));
            }
        });

        Self {
            rx,
            ignore_clipboard,
            watch_windows,
            watch_clipboard,
            stop_flag,
        }
    }

    pub fn set_flags(&self, watch_windows: bool, watch_clipboard: bool) {
        self.watch_windows.store(watch_windows, Ordering::Relaxed);
        self.watch_clipboard
            .store(watch_clipboard, Ordering::Relaxed);
    }

    /// Copies text to the OS clipboard without triggering Clippy's own clipboard reaction.
    pub fn copy_text_quietly(&self, text: &str) -> Result<(), String> {
        if let Ok(mut guard) = self.ignore_clipboard.lock() {
            *guard = Some(text.to_string());
        }
        let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
        cb.set_text(text.to_string()).map_err(|e| e.to_string())
    }

    /// Reads current text from the OS clipboard (for "Paste into scratchpad").
    pub fn read_clipboard_text(&self) -> Option<String> {
        arboard::Clipboard::new().ok()?.get_text().ok()
    }
}

impl Drop for ContextWatcher {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Relaxed);
    }
}

/// Plays a gentle OS notification chime when a timer or reminder completes.
pub fn play_notification_chime() {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
        use windows_sys::Win32::UI::WindowsAndMessaging::MB_ICONASTERISK;
        MessageBeep(MB_ICONASTERISK);
    }

    #[cfg(not(windows))]
    {
        // Terminal bell fallback on non-Windows platforms
        print!("\x07");
    }
}

#[cfg(windows)]
fn query_active_window() -> Option<ActiveWindowInfo> {
    use std::path::Path;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    };

    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.is_null() {
            return None;
        }

        let mut title_buf = [0u16; 512];
        let title_len = GetWindowTextW(hwnd, title_buf.as_mut_ptr(), title_buf.len() as i32);
        let window_title = if title_len > 0 {
            String::from_utf16_lossy(&title_buf[..title_len as usize])
        } else {
            String::new()
        };

        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let mut process_name = String::new();

        if pid != 0 {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if !handle.is_null() {
                let mut path_buf = [0u16; 512];
                let mut size = path_buf.len() as u32;
                if QueryFullProcessImageNameW(handle, 0, path_buf.as_mut_ptr(), &mut size) != 0
                    && size > 0
                {
                    let full_path = String::from_utf16_lossy(&path_buf[..size as usize]);
                    process_name = Path::new(&full_path)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(&full_path)
                        .to_string();
                }
                CloseHandle(handle);
            }
        }

        Some(ActiveWindowInfo {
            process_name,
            window_title,
        })
    }
}

#[cfg(windows)]
fn query_idle_seconds() -> Option<u64> {
    use std::mem::size_of;
    use windows_sys::Win32::System::SystemInformation::GetTickCount;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};

    unsafe {
        let mut lii = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if GetLastInputInfo(&mut lii) != 0 {
            let now = GetTickCount();
            let elapsed_ms = now.wrapping_sub(lii.dwTime);
            return Some((elapsed_ms / 1000) as u64);
        }
        None
    }
}

#[cfg(not(windows))]
fn query_active_window() -> Option<ActiveWindowInfo> {
    // Best-effort X11 title lookup via xdotool on Linux; gracefully returns None if unavailable
    use std::process::Command;
    let out = Command::new("xdotool")
        .args(["getactivewindow", "getwindowname"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let title = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if title.is_empty() {
        return None;
    }
    Some(ActiveWindowInfo {
        process_name: "desktop".into(),
        window_title: title,
    })
}

#[cfg(not(windows))]
fn query_idle_seconds() -> Option<u64> {
    None
}
