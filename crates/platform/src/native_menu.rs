//! Mirror a tray popup while leaving the owner's TrackPopupMenu loop in charge of commands.
use crate::Post;
use std::cell::OnceCell;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::Duration;
use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_RETURN, VK_RIGHT};
use windows::Win32::UI::WindowsAndMessaging::*;

const MN_GETHMENU: u32 = 0x01e1;
const MN_SELECTITEM: u32 = 0x01e5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    /// Position in the original HMENU before separator cleanup.
    pub index: u32,
    pub id: u32,
    pub label: String,
    pub checked: bool,
    pub radio: bool,
    pub disabled: bool,
    pub separator: bool,
    pub submenu: Vec<Item>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Menu {
    pub menu_hwnd: isize,
    pub owner_hwnd: isize,
    pub pid: u32,
    pub items: Vec<Item>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseEvent {
    Move(i32, i32),
    LeftDown(i32, i32),
    LeftUp(i32, i32),
    RightDown(i32, i32),
    Outside,
}

pub fn strip_mnemonic(raw: &str) -> String {
    let clean = raw.replace(['\r', '\n'], "");
    let (title, shortcut) = clean.split_once('\t').map_or((clean.as_str(), ""), |(t, _)| (t, &clean[t.len()..]));
    let title = title.trim_end();
    let title = match title.as_bytes() {
        [prefix @ .., b'(', b'&', key, b')'] if key.is_ascii_alphanumeric() => title[..prefix.len()].trim_end(),
        _ => title,
    };
    let mut out = String::new();
    let mut chars = title.chars().chain(shortcut.chars()).peekable();
    while let Some(c) = chars.next() {
        match c {
            '&' if chars.next_if_eq(&'&').is_none() => (),
            '\t' => out.push_str("  "),
            _ => out.push(c),
        }
    }
    out
}

fn normalize_items(mut items: Vec<Item>) -> Vec<Item> {
    let mut previous_separator = true;
    items.retain(|item| {
        let keep = !item.separator || !previous_separator;
        previous_separator = item.separator;
        keep
    });
    if items.last().is_some_and(|item| item.separator) {
        items.pop();
    }
    items
}

fn read_items(menu: HMENU, depth: u32) -> Option<Vec<Item>> {
    let count = u32::try_from(unsafe { GetMenuItemCount(Some(menu)) }).ok()?;
    let mut items = Vec::new();
    for index in 0..count {
        let mut info = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_SUBMENU | MIIM_STRING, ..Default::default() };
        // Query the length first, including space for the terminator on the second call.
        unsafe { GetMenuItemInfoW(menu, index, true, &mut info) }.ok()?;
        info.cch = info.cch.checked_add(1)?;
        let mut buf = vec![0u16; info.cch as usize];
        info.dwTypeData = PWSTR(buf.as_mut_ptr());
        unsafe { GetMenuItemInfoW(menu, index, true, &mut info) }.ok()?;
        let separator = info.fType.contains(MFT_SEPARATOR);
        let label = if separator {
            String::new()
        } else {
            let label = strip_mnemonic(&String::from_utf16_lossy(buf.get(..info.cch as usize)?));
            if label.trim().is_empty() && info.fType.contains(MFT_OWNERDRAW) {
                return None;
            }
            label
        };
        let submenu = if !info.hSubMenu.0.is_null() && depth < 4 { read_items(info.hSubMenu, depth + 1)? } else { Vec::new() };
        items.push(Item {
            index,
            id: info.wID,
            label,
            checked: info.fState.contains(MFS_CHECKED),
            radio: info.fType.contains(MFT_RADIOCHECK),
            disabled: info.fState.0 & (MFS_DISABLED | MFS_GRAYED).0 != 0,
            separator,
            submenu,
        });
    }
    Some(normalize_items(items))
}

fn has_labels(items: &[Item]) -> bool {
    items.iter().any(|item| !item.label.trim().is_empty() || has_labels(&item.submenu))
}

fn matches_popup(hwnd: HWND, pid: u32) -> bool {
    let mut actual = 0;
    let mut class = [0u16; 8];
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut actual));
        actual == pid && IsWindowVisible(hwnd).as_bool() && GetClassNameW(hwnd, &mut class) == 6 && class[..6] == *windows::core::w!("#32768").as_wide()
    }
}

fn find_popup(pid: u32, seen: &[isize]) -> Option<isize> {
    struct Search<'a> {
        pid: u32,
        seen: &'a [isize],
        found: Option<isize>,
    }
    unsafe extern "system" fn visit(hwnd: HWND, param: LPARAM) -> BOOL {
        // EnumWindows calls synchronously while the local search is alive.
        let search = unsafe { &mut *(param.0 as *mut Search<'_>) };
        let raw = hwnd.0 as isize;
        if !search.seen.contains(&raw) && matches_popup(hwnd, search.pid) {
            search.found = Some(raw);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut search = Search { pid, seen, found: None };
    unsafe {
        let _ = EnumWindows(Some(visit), LPARAM(&mut search as *mut _ as isize));
    }
    search.found
}

fn cloak(hwnd: HWND) -> bool {
    unsafe {
        let old = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let new = old | (WS_EX_LAYERED | WS_EX_TRANSPARENT).0 as isize;
        if new != old {
            SetLastError(WIN32_ERROR(0));
            if SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new) == 0 && GetLastError().0 != 0 {
                return false;
            }
        }
        if SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA).is_err() {
            if new != old {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, old);
            }
            return false;
        }
        // Windows menu fade-in removes WS_EX_LAYERED when its animation finishes.
        // Move the popup off-screen and apply an empty region so it never reappears.
        let _ = SetWindowPos(hwnd, None, -32000, -32000, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOREDRAW);
        let rgn = CreateRectRgn(0, 0, 0, 0);
        if !rgn.is_invalid() {
            let _ = SetWindowRgn(hwnd, Some(rgn), true);
        }
        true
    }
}

pub fn capture_for_pid(pid: u32, owner_hwnd: isize) -> Option<Menu> {
    let menu_hwnd = find_popup(pid, &[])?;
    let hwnd = HWND(menu_hwnd as _);
    let mut raw = 0;
    let result = unsafe { SendMessageTimeoutW(hwnd, MN_GETHMENU, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 150, Some(&mut raw)) };
    if result.0 == 0 || raw == 0 {
        return None;
    }
    let items = read_items(HMENU(raw as _), 0)?;
    if !has_labels(&items) || !matches_popup(hwnd, pid) || !cloak(hwnd) {
        return None;
    }
    Some(Menu { menu_hwnd, owner_hwnd, pid, items })
}

pub fn is_alive(menu_hwnd: isize) -> bool {
    let h = HWND(menu_hwnd as _);
    unsafe { IsWindow(Some(h)).as_bool() && IsWindowVisible(h).as_bool() }
}

fn send(hwnd: isize, msg: u32, value: usize) -> bool {
    hwnd != 0 && unsafe { PostMessageW(Some(HWND(hwnd as _)), msg, WPARAM(value), LPARAM(0)) }.is_ok()
}

fn key(hwnd: isize, vk: u16) -> bool {
    let down = send(hwnd, WM_KEYDOWN, vk as usize);
    send(hwnd, WM_KEYUP, vk as usize) && down
}

pub fn cancel(menu_hwnd: isize, owner_hwnd: isize) {
    key(menu_hwnd, VK_ESCAPE.0);
    send(owner_hwnd, WM_CANCELMODE, 0);
}

/// Drive the native loop so TPM_RETURNCMD callers receive their normal return value.
pub fn invoke(menu_hwnd: isize, pid: u32, path: Vec<u32>) {
    thread::spawn(move || {
        let Some((&last, parents)) = path.split_last() else { return };
        if !is_alive(menu_hwnd) {
            return;
        }
        let mut cur = menu_hwnd;
        let mut seen = vec![cur];
        let abort = |seen: &[isize]| {
            for &h in seen.iter().rev() {
                if matches_popup(HWND(h as _), pid) {
                    cancel(h, 0);
                }
            }
        };
        for &idx in parents {
            if !matches_popup(HWND(cur as _), pid) || !send(cur, MN_SELECTITEM, idx as usize) {
                return abort(&seen);
            }
            thread::sleep(Duration::from_millis(20));
            if !matches_popup(HWND(cur as _), pid) || !key(cur, VK_RIGHT.0) {
                return abort(&seen);
            }
            let next = (0..15).find_map(|_| {
                thread::sleep(Duration::from_millis(15));
                find_popup(pid, &seen)
            });
            let Some(next) = next else { return abort(&seen) };
            seen.push(next);
            if !cloak(HWND(next as _)) {
                return abort(&seen);
            }
            cur = next;
        }
        if !matches_popup(HWND(cur as _), pid) || !send(cur, MN_SELECTITEM, last as usize) {
            return abort(&seen);
        }
        thread::sleep(Duration::from_millis(25));
        if !matches_popup(HWND(cur as _), pid) || !key(cur, VK_RETURN.0) {
            abort(&seen);
        }
    });
}

struct MouseState {
    rect: Arc<Mutex<[i32; 4]>>,
    pressed_inside: AtomicBool,
    was_inside: AtomicBool,
    post: Post<MouseEvent>,
}

impl MouseState {
    fn handle(&self, msg: u32, x: i32, y: i32) -> bool {
        let [left, top, right, bottom] = *self.rect.lock().unwrap();
        let inside = x >= left && x < right && y >= top && y < bottom;
        let (event, swallow) = match msg {
            WM_MOUSEMOVE if inside || self.was_inside.swap(inside, Relaxed) => {
                if inside {
                    self.was_inside.store(true, Relaxed);
                }
                (MouseEvent::Move(x, y), false)
            }
            WM_LBUTTONDOWN if inside => {
                self.pressed_inside.store(true, Relaxed);
                (MouseEvent::LeftDown(x, y), true)
            }
            WM_LBUTTONUP if self.pressed_inside.swap(false, Relaxed) || inside => (MouseEvent::LeftUp(x, y), true),
            WM_RBUTTONDOWN if inside => (MouseEvent::RightDown(x, y), true),
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => (MouseEvent::Outside, false),
            WM_RBUTTONUP => return inside,
            _ => return false,
        };
        (self.post)(event);
        swallow
    }
}

// Low-level hooks run on the installing thread. Each guard owns a separate message loop.
thread_local! { static MOUSE: OnceCell<MouseState> = const { OnceCell::new() }; }

unsafe extern "system" fn mouse_hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let pt = unsafe { (*(l.0 as *const MSLLHOOKSTRUCT)).pt };
        let swallow = std::panic::catch_unwind(|| MOUSE.with(|state| state.get().is_some_and(|s| s.handle(w.0 as u32, pt.x, pt.y)))).unwrap_or(false);
        if swallow {
            return LRESULT(1);
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

pub struct MouseGuard {
    rect: Arc<Mutex<[i32; 4]>>,
    tid: u32,
    worker: Option<thread::JoinHandle<()>>,
    stopping: Arc<AtomicBool>,
}

impl MouseGuard {
    pub fn start(rect: [i32; 4], post: Post<MouseEvent>) -> Option<Self> {
        let rect = Arc::new(Mutex::new(rect));
        let state = MouseState { rect: rect.clone(), pressed_inside: AtomicBool::new(false), was_inside: AtomicBool::new(false), post };
        let stopping = Arc::new(AtomicBool::new(false));
        let stop = stopping.clone();
        let (ready, receiver) = mpsc::sync_channel(0);
        let worker = thread::Builder::new()
            .spawn(move || unsafe {
                MOUSE.with(|cell| {
                    let _ = cell.set(state);
                });
                let mut msg = MSG::default();
                // Create the queue before publishing the thread ID, even for immediate drops.
                let _ = PeekMessageW(&mut msg, None, 0, 0, PM_NOREMOVE);
                let Ok(hook) = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), None, 0) else { return };
                if ready.send(GetCurrentThreadId()).is_ok() {
                    while !stop.load(Relaxed) && GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                        DispatchMessageW(&msg);
                    }
                }
                let _ = UnhookWindowsHookEx(hook);
            })
            .ok()?;
        let tid = receiver.recv().ok()?;
        Some(Self { rect, tid, worker: Some(worker), stopping })
    }

    pub fn set_rect(&self, rect: [i32; 4]) {
        *self.rect.lock().unwrap() = rect;
    }
}

impl Drop for MouseGuard {
    fn drop(&mut self) {
        self.stopping.store(true, Relaxed);
        unsafe {
            let _ = PostThreadMessageW(self.tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(worker) = self.worker.take() {
            if worker.thread().id() != thread::current().id() {
                let _ = worker.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mnemonics() {
        for (raw, expected) in [
            ("&Open", "Open"),
            ("&&", "&"),
            ("打开(&O)", "打开"),
            ("File (&F)", "File"),
            ("Save &As...\tCtrl+S", "Save As...  Ctrl+S"),
            ("退出 Arke", "退出 Arke"),
            ("A (X)\r\n", "A (X)"),
            ("打开(&O)\tCtrl+O", "打开  Ctrl+O"),
        ] {
            assert_eq!(strip_mnemonic(raw), expected);
        }
    }

    #[test]
    fn separators_preserve_native_positions() {
        let items = (0..7).map(|index| Item { index, id: index, label: String::new(), checked: false, radio: false, disabled: false, separator: !matches!(index, 1 | 4), submenu: vec![] }).collect();
        let indices: Vec<_> = normalize_items(items).iter().map(|i| i.index).collect();
        assert_eq!(indices, [1, 2, 4]);
    }

    #[test]
    fn release_tracks_the_press_across_bounds() {
        let (tx, rx) = mpsc::channel();
        let state =
            MouseState { rect: Arc::new(Mutex::new([-5, 0, 10, 10])), pressed_inside: AtomicBool::new(false), was_inside: AtomicBool::new(false), post: Arc::new(move |e| tx.send(e).unwrap()) };
        assert!(state.handle(WM_LBUTTONDOWN, -5, 0));
        assert!(state.handle(WM_LBUTTONUP, 10, 0));
        assert!(!state.handle(WM_LBUTTONUP, 10, 0));
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [MouseEvent::LeftDown(-5, 0), MouseEvent::LeftUp(10, 0)]);
        assert!(state.handle(WM_LBUTTONDOWN, 0, 0));
        assert!(state.handle(WM_LBUTTONUP, 0, 0));
        assert!(!state.handle(WM_LBUTTONUP, 10, 0));
    }
}
