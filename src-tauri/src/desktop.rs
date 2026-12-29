use std::{mem::size_of, ptr::null, sync::LazyLock, thread, time::Duration};
use windows_sys::{
    w,
    Win32::{
        Foundation::{GlobalFree, HWND, POINT},
        System::{
            DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
            LibraryLoader::GetModuleHandleW,
            Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE},
            Ole::CF_UNICODETEXT,
        },
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

pub const TRAY_EVENT: u32 = WM_APP + 0x512;
pub static TASKBAR_CREATED: LazyLock<u32> =
    LazyLock::new(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });

fn icon(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        ..Default::default()
    }
}

// Shell notification buffers include the terminating NUL. Keep surrogate pairs intact.
fn fill(buffer: &mut [u16], text: &str) {
    let mut len = 0;
    for c in text.chars() {
        if c == '\0' || len + c.len_utf16() >= buffer.len() {
            break;
        }
        len += c.encode_utf16(&mut buffer[len..]).len();
    }
    buffer[len] = 0;
}

pub fn add_tray(hwnd: HWND) {
    let mut data = icon(hwnd);
    data.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    data.uCallbackMessage = TRAY_EVENT;
    fill(&mut data.szTip, "链扫");
    unsafe {
        // Tauri embeds the application icon at IDI_APPLICATION.
        data.hIcon = LoadIconW(GetModuleHandleW(null()), IDI_APPLICATION);
        Shell_NotifyIconW(NIM_ADD, &data);
    }
}

pub fn remove_tray(hwnd: HWND) {
    unsafe { Shell_NotifyIconW(NIM_DELETE, &icon(hwnd)) };
}

pub fn tray_menu(hwnd: HWND) -> bool {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return false;
        }
        AppendMenuW(menu, MF_STRING, 1, w!("打开链扫"));
        AppendMenuW(menu, MF_STRING, 2, w!("退出"));
        let mut pos = POINT::default();
        GetCursorPos(&mut pos);
        SetForegroundWindow(hwnd);
        let selected = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pos.x,
            pos.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(menu);
        PostMessageW(hwnd, if selected == 2 { WM_CLOSE } else { WM_NULL }, 0, 0);
        selected == 1
    }
}

fn notify(hwnd: HWND, title: &str, body: &str, flags: u32) -> bool {
    let mut data = icon(hwnd);
    data.uFlags = NIF_INFO;
    data.dwInfoFlags = flags;
    fill(&mut data.szInfoTitle, title);
    fill(&mut data.szInfo, body);
    unsafe {
        if Shell_NotifyIconW(NIM_MODIFY, &data) == 0 {
            add_tray(hwnd);
            return Shell_NotifyIconW(NIM_MODIFY, &data) != 0;
        }
    }
    true
}

// A hidden WebView can't use navigator.clipboard. Prepare the entire payload
// before opening the clipboard and transfer ownership only on success.
fn copy(hwnd: HWND, text: &str) -> bool {
    if text.contains('\0') {
        return false;
    }
    let utf16: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of_val(utf16.as_slice()));
        if mem.is_null() {
            return false;
        }
        let dest = GlobalLock(mem).cast::<u16>();
        if !dest.is_null() {
            dest.copy_from_nonoverlapping(utf16.as_ptr(), utf16.len());
            GlobalUnlock(mem);
            for _ in 0..8 {
                if OpenClipboard(hwnd) != 0 {
                    let copied = EmptyClipboard() != 0
                        && !SetClipboardData(CF_UNICODETEXT.into(), mem).is_null();
                    CloseClipboard();
                    if copied {
                        return true;
                    }
                    break;
                }
                thread::sleep(Duration::from_millis(15));
            }
        }
        GlobalFree(mem);
    }
    false
}

pub fn report(hwnd: HWND, outcome: Result<String, String>) -> String {
    let (title, body, flags, status) = match outcome {
        Ok(text) if copy(hwnd, &text) => (
            "链扫 · 识别成功，已复制到剪贴板",
            text,
            NIIF_INFO,
            "已复制到剪贴板".to_string(),
        ),
        Ok(text) => (
            "链扫 · 识别成功，复制失败",
            text,
            NIIF_WARNING,
            "自动复制失败，请手动复制".to_string(),
        ),
        Err(error) => ("链扫 · 识别失败", error.clone(), NIIF_ERROR, error),
    };
    if notify(hwnd, title, &body, flags) {
        status
    } else {
        format!("{status} · 无法发送 Windows 通知")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notification_text_is_terminated_without_splitting_unicode() {
        let mut buffer = [0; 4];
        fill(&mut buffer, "中🔗文");
        assert_eq!(String::from_utf16(&buffer).unwrap(), "中🔗\0");
        fill(&mut buffer, "内容🔗");
        assert_eq!(String::from_utf16(&buffer[..3]).unwrap(), "内容\0");
    }
}
