use crate::{dispatch, Action};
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
const FIRST: i32 = 0x5141;
const SECOND: i32 = 0x5142;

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
        WM_HOTKEY if wp == FIRST as usize || wp == SECOND as usize => Some(Action::Screen),
        WM_COPYDATA if lp != 0 => {
            let p = &*(lp as *const COPYDATASTRUCT);
            if p.dwData == TAG && !p.lpData.is_null() && (1..=65536).contains(&p.cbData) {
                let data = std::slice::from_raw_parts(p.lpData as *const u8, p.cbData as usize);
                serde_json::from_slice::<Action>(data).ok()
            } else {
                None
            }
        }
        WM_NCDESTROY => {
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
    Ok(())
}
#[derive(Default)]
pub struct Hotkey {
    current: Option<(u32, u32)>,
    id: i32,
}
impl Hotkey {
    // Called on the window owner thread. Keep the previous binding if the new one is occupied.
    pub fn bind(&mut self, hwnd: HWND, key: Option<(u32, u32)>) -> Result<(), String> {
        if self.current == key {
            return Ok(());
        }
        let next = if self.id == FIRST { SECOND } else { FIRST };
        unsafe {
            if let Some((mods, vk)) = key {
                if RegisterHotKey(hwnd, next, mods, vk) == 0 {
                    return Err("这个组合键已被占用或被系统保留，请换一个".into());
                }
            }
            if self.current.is_some() && UnregisterHotKey(hwnd, self.id) == 0 {
                if key.is_some() {
                    UnregisterHotKey(hwnd, next);
                }
                return Err("未能解除旧快捷键，请重启应用".into());
            }
        }
        self.id = next;
        self.current = key;
        Ok(())
    }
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
