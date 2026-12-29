mod desktop;
mod screen;
mod settings;
mod shell;

use serde::{Deserialize, Serialize};
use settings::Settings;
use std::{collections::VecDeque, path::PathBuf, sync::Mutex};
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

#[derive(Serialize, Deserialize, Debug)]
enum Action {
    Show,
    Startup,
    Screen,
    Camera,
    Image(Option<PathBuf>),
}
impl Action {
    fn index(&self) -> Option<usize> {
        match self {
            Self::Screen => Some(0),
            Self::Camera => Some(1),
            Self::Image(_) => Some(2),
            Self::Show | Self::Startup => None,
        }
    }
}
enum Request {
    Scan(Action),
    Hotkey(usize),
}
#[derive(Default)]
struct Data {
    options: Settings,
    bindings: [Option<settings::Key>; 2],
    warning: String,
    actions: VecDeque<(Action, bool)>,
    image: Option<PathBuf>,
}
type Store = Mutex<Data>;
fn present(w: &WebviewWindow) {
    let _ = w.unminimize();
    let _ = w.show();
    let _ = w.set_focus();
}
fn dispatch(app: &AppHandle, request: Request) {
    let Some(win) = app.get_webview_window("main") else {
        return;
    };
    let store = app.state::<Store>();
    let Ok(mut state) = store.lock() else { return };
    let (action, hotkey) = match request {
        Request::Scan(action) => (action, false),
        Request::Hotkey(id) => {
            let Some(action) = shell::hotkey_action(state.bindings, id) else {
                return;
            };
            (action, true)
        }
    };
    if matches!(action, Action::Startup) {
        return;
    }
    let background = matches!(action, Action::Screen);
    if action.index().is_none_or(|i| !state.options.enabled[i]) || state.actions.len() >= 6 {
        let full = state.actions.len() >= 6;
        drop(state);
        if background {
            if let Ok(hwnd) = win.hwnd() {
                let error = if full {
                    "扫码队列已满，请稍后重试"
                } else {
                    "截图扫码已停用"
                };
                desktop::report(hwnd.0, Err(error.into()));
            }
        } else {
            present(&win);
        }
        return;
    }
    state.actions.push_back((action, hotkey));
    drop(state);
    if !background {
        present(&win);
    }
    let _ = app.emit("scan-request", ());
}
#[tauri::command]
fn next_action(state: State<Store>) -> Result<Option<(String, bool)>, String> {
    let mut data = state.lock().map_err(|_| "操作队列不可用")?;
    while let Some((a, hotkey)) = data.actions.pop_front() {
        if a.index().is_some_and(|i| !data.options.enabled[i]) {
            continue;
        }
        let mode = match a {
            Action::Screen => "background",
            Action::Camera => "camera",
            Action::Image(Some(path)) => {
                data.image = Some(path);
                "file"
            }
            Action::Image(None) => "pick",
            Action::Show | Action::Startup => continue,
        };
        return Ok(Some((mode.into(), hotkey)));
    }
    Ok(None)
}
#[tauri::command]
fn load_settings(state: State<Store>) -> Result<(Settings, String), String> {
    let data = state.lock().map_err(|_| "设置暂不可用")?;
    Ok((data.options.clone(), data.warning.clone()))
}
#[tauri::command]
fn save_settings(
    window: WebviewWindow,
    state: State<Store>,
    options: Settings,
) -> Result<(), String> {
    let mut data = state.lock().map_err(|_| "设置暂不可用")?;
    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let next = options.hotkeys()?;
    shell::bind(hwnd, data.bindings, next)?;
    if let Err(e) = settings::save(&data.options, &options, &exe) {
        shell::bind(hwnd, next, data.bindings)?;
        return Err(e);
    }
    data.bindings = next;
    data.options = options;
    data.warning.clear();
    Ok(())
}
#[tauri::command]
async fn scan_screen(window: WebviewWindow, background: bool) -> Result<String, String> {
    if !background {
        window.hide().map_err(|e| e.to_string())?;
    }
    let result = tauri::async_runtime::spawn_blocking(|| {
        std::thread::sleep(std::time::Duration::from_millis(230));
        screen::capture()
    })
    .await;
    if !background {
        present(&window);
    }
    result.map_err(|_| "截图识别异常，请重试".to_string())?
}
#[tauri::command]
async fn report_scan(
    window: WebviewWindow,
    outcome: Result<String, String>,
) -> Result<String, String> {
    let hwnd = window.hwnd().map_err(|e| e.to_string())?.0 as usize;
    tauri::async_runtime::spawn_blocking(move || desktop::report(hwnd as _, outcome))
        .await
        .map_err(|_| "无法处理扫码结果".to_string())
}
#[tauri::command]
fn open_link(url: String) -> Result<(), String> {
    shell::browse(&url)
}

fn load_image(p: PathBuf) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let ext = p
        .extension()
        .and_then(|v| v.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !p.is_absolute()
        || !matches!(
            ext.as_str(),
            "png" | "jpg" | "jpeg" | "bmp" | "webp" | "gif"
        )
    {
        return Err("请选择 PNG、JPG、BMP、WebP 或 GIF 图片".into());
    }
    const LIMIT: u64 = 32 * 1024 * 1024;
    if !p.is_file() {
        return Err("图片不存在或无法读取".into());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(p)
        .and_then(|f| f.take(LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > LIMIT || bytes.is_empty() {
        return Err("图片为空或超过 32 MB".into());
    }
    Ok(bytes)
}
#[tauri::command]
async fn shell_image(
    window: WebviewWindow,
    state: State<'_, Store>,
    pick: bool,
) -> Result<tauri::ipc::Response, String> {
    let queued = state.lock().map_err(|_| "图片暂不可用")?.image.take();
    let owner = window.hwnd().map_err(|e| e.to_string())?.0 as usize;
    tauri::async_runtime::spawn_blocking(move || {
        let file = if pick {
            shell::pick(owner as _)?
        } else {
            queued
        };
        let bytes = match file {
            Some(p) => load_image(p)?,
            None => vec![],
        };
        Ok(tauri::ipc::Response::new(bytes))
    })
    .await
    .map_err(|_| "读取图片失败".to_string())?
}

pub fn run() {
    let mut args = std::env::args_os().skip(1);
    let flag = args.next().unwrap_or_default();
    let op = flag.to_str().unwrap_or("");
    if matches!(op, "--install-menu" | "--remove-menu" | "--repair-menu") {
        let result = settings::read().and_then(|prev| {
            let mut next = prev.clone();
            if op != "--repair-menu" {
                next.menu = op == "--install-menu";
            }
            if op == "--install-menu" {
                next.entries = [true; 3];
                next.enabled = [true; 3];
            }
            settings::save(
                &prev,
                &next,
                &std::env::current_exe().map_err(|e| e.to_string())?,
            )
        });
        if let Err(msg) = result {
            eprintln!("{msg}");
            std::process::exit(1)
        }
        return;
    }
    let action = match op {
        settings::STARTUP_FLAG => Action::Startup,
        "--screen" => Action::Screen,
        "--camera" => Action::Camera,
        "--image" => Action::Image(args.next().map(PathBuf::from)),
        _ => Action::Show,
    };
    if shell::forward(&action) {
        return;
    }
    tauri::Builder::default()
        .setup(move |app| {
            let window = app.get_webview_window("main").ok_or("主窗口初始化失败")?;
            let hwnd = window.hwnd()?.0;
            window.with_webview(|view| {
                if let Err(e) = shell::configure_webview(view) {
                    eprintln!("无法禁用 WebView2 浏览器功能：{e}");
                }
            })?;
            let mut data = Data::default();
            match settings::read() {
                Ok(options) => data.options = options,
                Err(e) => data.warning = e,
            }
            shell::attach(hwnd, app.handle().clone())?;
            // One occupied shortcut should not prevent the other from working.
            for (i, name) in ["截图", "相机"].iter().enumerate() {
                let result = data.options.key(i).and_then(|key| {
                    if let Some(key) = key {
                        if data.bindings.contains(&Some(key)) {
                            return Err("与截图扫码快捷键重复".into());
                        }
                        shell::register(hwnd, key)?;
                        data.bindings[i] = Some(key);
                    }
                    Ok(())
                });
                if let Err(e) = result {
                    if i == 0 {
                        data.options.shortcut = false;
                    } else {
                        data.options.camera_shortcut = false;
                    }
                    data.warning.push_str(&format!("{name}快捷键未生效：{e} "));
                }
            }
            app.manage(Mutex::new(data));
            dispatch(app.handle(), Request::Scan(action));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            load_settings,
            save_settings,
            next_action,
            scan_screen,
            report_scan,
            shell_image,
            open_link
        ])
        .run(tauri::generate_context!())
        .expect("无法运行链扫");
}
