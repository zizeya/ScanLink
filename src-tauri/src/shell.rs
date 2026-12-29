use crate::{desktop, dispatch, settings::Key, Action, Request};
use std::{
    mem::size_of,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::OnceLock,
};
use windows_sys::{
    w,
    Win32::{
        Foundation::HWND,
        System::DataExchange::COPYDATASTRUCT,
        UI::{Controls::Dialogs::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};
static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
const TAG: usize = 0x51525332;
const MARKER: *const u16 = w!("XX.ScanLink.0.2.Main");
const HOTKEY_BASE: usize = 0x5000;

unsafe extern "system" fn find(hwnd: HWND, output: isize) -> i32 {
    if GetPropW(hwnd, MARKER) as usize == TAG {
        *(output as *mut HWND) = hwnd;
        0
    } else {
        1
    }
}
pub fn forward(a: &Action) -> bool {
    unsafe {
        let mut hwnd: HWND = null_mut();
        EnumWindows(Some(find), &mut hwnd as *mut HWND as isize);
        if hwnd.is_null() {
            return false;
        }
        let Ok(bytes) = serde_json::to_vec(a) else {
            return false;
        };
        let packet = COPYDATASTRUCT {
            dwData: TAG,
            cbData: bytes.len() as u32,
            lpData: bytes.as_ptr() as _,
        };
        let mut response = 0;
        SendMessageTimeoutW(
            hwnd,
            WM_COPYDATA,
            0,
            &packet as *const _ as isize,
            SMTO_ABORTIFHUNG,
            2000,
            &mut response,
        );
        response == 1
    }
}
// Only accept typed requests, never arbitrary commands or program names.
unsafe extern "system" fn messages(
    hwnd: HWND,
    msg: u32,
    wp: usize,
    lp: isize,
    id: usize,
    _data: usize,
) -> isize {
    let req = match msg {
        // The native caption is outside the WebView's context-menu settings.
        WM_CONTEXTMENU | WM_NCRBUTTONDOWN | WM_NCRBUTTONUP | WM_NCRBUTTONDBLCLK => return 0,
        desktop::TRAY_EVENT => match lp as u32 {
            WM_LBUTTONUP | NIN_BALLOONUSERCLICK => Some(Request::Scan(Action::Show)),
            WM_RBUTTONUP if desktop::tray_menu(hwnd) => Some(Request::Scan(Action::Show)),
            _ => return 0,
        },
        m if m != 0 && m == *desktop::TASKBAR_CREATED => {
            desktop::add_tray(hwnd);
            None
        }
        WM_HOTKEY if wp & !0xfff == HOTKEY_BASE => Some(Request::Hotkey(wp)),
        WM_COPYDATA if lp != 0 => {
            let p = &*(lp as *const COPYDATASTRUCT);
            if p.dwData == TAG && !p.lpData.is_null() && (1..=65536).contains(&p.cbData) {
                let data = std::slice::from_raw_parts(p.lpData as *const u8, p.cbData as usize);
                serde_json::from_slice::<Action>(data)
                    .ok()
                    .map(Request::Scan)
            } else {
                None
            }
        }
        WM_NCDESTROY => {
            desktop::remove_tray(hwnd);
            RemovePropW(hwnd, MARKER);
            RemoveWindowSubclass(hwnd, Some(messages), id);
            None
        }
        _ => None,
    };
    if let (Some(a), Some(app)) = (req, APP.get()) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move { dispatch(&app, a) });
        return 1;
    }
    DefSubclassProc(hwnd, msg, wp, lp)
}
pub fn attach(hwnd: HWND, app: tauri::AppHandle) -> Result<(), String> {
    APP.set(app).map_err(|_| "窗口已初始化")?;
    unsafe {
        if SetWindowSubclass(hwnd, Some(messages), TAG, 0) == 0
            || SetPropW(hwnd, MARKER, TAG as _) == 0
        {
            return Err("无法连接 Windows 消息队列".into());
        }
    }
    desktop::add_tray(hwnd);
    Ok(())
}

pub fn configure_webview(view: tauri::webview::PlatformWebview) -> windows_core::Result<()> {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Settings3;
    use windows_core::Interface;
    unsafe {
        let settings = view.controller().CoreWebView2()?.Settings()?;
        settings.SetAreDefaultContextMenusEnabled(false)?;
        settings.SetAreDevToolsEnabled(false)?;
        settings
            .cast::<ICoreWebView2Settings3>()?
            .SetAreBrowserAcceleratorKeysEnabled(false)
    }
}
// Keep the same Windows ID when a combination moves between scan methods.
fn hotkey_id((mods, vk): Key) -> i32 {
    (HOTKEY_BASE as u32 | ((mods & !MOD_NOREPEAT) << 8) | vk) as i32
}
pub fn hotkey_action(keys: [Option<Key>; 2], id: usize) -> Option<Action> {
    [Action::Screen, Action::Camera]
        .into_iter()
        .zip(keys)
        .find(|(_, key)| key.is_some_and(|k| hotkey_id(k) as usize == id))
        .map(|(action, _)| action)
}
pub fn register(hwnd: HWND, key: Key) -> Result<(), String> {
    if unsafe { RegisterHotKey(hwnd, hotkey_id(key), key.0, key.1) } == 0 {
        return Err("组合键已被占用或被系统保留，请换一个".into());
    }
    Ok(())
}
// On the window thread, reserve all new combinations before releasing any old ones.
pub fn bind(hwnd: HWND, old: [Option<Key>; 2], new: [Option<Key>; 2]) -> Result<(), String> {
    let mut added = Vec::new();
    let mut removed = Vec::new();
    let unregister = |key| unsafe { UnregisterHotKey(hwnd, hotkey_id(key)) != 0 };
    for (i, key) in new.into_iter().enumerate() {
        let Some(k) = key else { continue };
        if old.contains(&key) {
            continue;
        }
        if let Err(e) = register(hwnd, k) {
            for key in added {
                unregister(key);
            }
            return Err(format!("{}扫码快捷键：{e}", ["截图", "相机"][i]));
        }
        added.push(k);
    }
    for k in old.into_iter().flatten() {
        if new.contains(&Some(k)) {
            continue;
        }
        if !unregister(k) {
            for key in added {
                unregister(key);
            }
            for key in removed {
                register(hwnd, key)?;
            }
            return Err("未能解除旧快捷键，请重启应用".into());
        }
        removed.push(k);
    }
    Ok(())
}
pub fn pick(hwnd: HWND) -> Result<Option<PathBuf>, String> {
    let mut path = vec![0u16; 32768];
    let filter: Vec<u16> = "图片文件\0*.png;*.jpg;*.jpeg;*.bmp;*.webp;*.gif\0\0"
        .encode_utf16()
        .collect();
    unsafe {
        let mut args: OPENFILENAMEW = std::mem::zeroed();
        args.hwndOwner = hwnd;
        args.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        args.lpstrFile = path.as_mut_ptr();
        args.nMaxFile = path.len() as u32;
        args.lpstrFilter = filter.as_ptr();
        args.Flags = OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST | OFN_EXPLORER;
        if GetOpenFileNameW(&mut args) == 0 {
            return if CommDlgExtendedError() == 0 {
                Ok(None)
            } else {
                Err("无法打开图片选择框".into())
            };
        }
        let len = path.iter().position(|ch| *ch == 0).unwrap_or(path.len());
        Ok(Some(PathBuf::from(String::from_utf16_lossy(&path[..len]))))
    }
}
pub fn browse(target: &str) -> Result<(), String> {
    let u = url::Url::parse(target).map_err(|_| "无效网址")?;
    if !matches!(u.scheme(), "http" | "https")
        || u.host().is_none()
        || !u.username().is_empty()
        || u.password().is_some()
    {
        return Err("仅支持无登录信息的 HTTP 或 HTTPS 链接".into());
    }
    let url: Vec<u16> = u.as_str().encode_utf16().chain([0]).collect();
    if unsafe {
        ShellExecuteW(
            null_mut(),
            w!("open"),
            url.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    } as isize
        <= 32
    {
        return Err("无法打开默认浏览器".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn route_hotkeys_by_current_binding() {
        let mods = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
        let s = (mods, b'S' as u32);
        let c = (mods, b'C' as u32);
        let keys = [Some(s), Some(c)];
        let route = |keys, key| hotkey_action(keys, hotkey_id(key) as usize);
        assert!(matches!(route(keys, s), Some(Action::Screen)));
        assert!(matches!(route(keys, c), Some(Action::Camera)));
        assert!(matches!(route([Some(c), Some(s)], s), Some(Action::Camera)));
        assert!(route([None, Some(c)], s).is_none());
        assert!(route(keys, (MOD_CONTROL | MOD_NOREPEAT, c.1)).is_none());
    }

    #[test]
    #[ignore = "temporarily registers Ctrl+Alt+Shift+F13 through F16 on Windows"]
    fn register_swap_and_rollback() {
        let hwnd = null_mut();
        let key = |vk: u16| Some((MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT, vk as u32));
        let empty = [None; 2];
        let original = [key(VK_F13), key(VK_F14)];
        let swapped = [original[1], original[0]];
        let next = [key(VK_F15), key(VK_F16)];
        let occupied = [None, next[1]];
        bind(hwnd, empty, original).unwrap();
        bind(hwnd, original, swapped).unwrap();
        bind(hwnd, empty, occupied).unwrap();
        assert!(bind(hwnd, swapped, next).is_err());
        bind(hwnd, occupied, empty).unwrap();
        bind(hwnd, swapped, next).unwrap();
        bind(hwnd, next, empty).unwrap();
    }
}
