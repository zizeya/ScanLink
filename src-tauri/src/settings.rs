use serde::{Deserialize, Serialize};
use std::{io, path::Path, ptr::null};
use windows_sys::Win32::UI::{Input::KeyboardAndMouse::*, Shell::*};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

const ROOT: &str = r"Software\XX\ScanLink";
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const STARTUP_NAME: &str = "XX.ScanLink";
pub const STARTUP_FLAG: &str = "--startup";
const BG: &str = r"Software\Classes\Directory\Background\shell";
const IMAGE: &str = r"Software\Classes\SystemFileAssociations\image\shell";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub enabled: [bool; 3],
    pub menu: bool,
    pub entries: [bool; 3],
    pub shortcut: bool,
    pub keys: String,
    pub camera_shortcut: bool,
    pub camera_keys: String,
    pub auto_open: bool,
    pub auto_start: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: [true; 3],
            menu: false,
            entries: [true; 3],
            shortcut: false,
            keys: "Ctrl+Alt+S".into(),
            camera_shortcut: false,
            camera_keys: "Ctrl+Alt+C".into(),
            auto_open: false,
            auto_start: false,
        }
    }
}
pub type Key = (u32, u32);
impl Settings {
    pub fn key(&self, index: usize) -> Result<Option<Key>, String> {
        let (active, keys) = [
            (self.shortcut, &self.keys),
            (self.camera_shortcut, &self.camera_keys),
        ][index];
        if !active || !self.enabled[index] {
            return Ok(None);
        }
        let mut all = keys.split('+').collect::<Vec<_>>();
        let last = all.pop().unwrap_or("");
        let mut mods = 0;
        for s in all {
            let flag = match s {
                "Ctrl" => MOD_CONTROL,
                "Alt" => MOD_ALT,
                "Shift" => MOD_SHIFT,
                _ => return Err("不支持的组合键".into()),
            };
            if mods & flag != 0 {
                return Err("修饰键重复".into());
            }
            mods |= flag;
        }
        let key = match last.as_bytes() {
            [c @ (b'A'..=b'Z' | b'0'..=b'9')] => *c as u32,
            _ => return Err("请使用字母或数字作为主键".into()),
        };
        if mods & (MOD_CONTROL | MOD_ALT) == 0 {
            return Err("请按住 Ctrl 或 Alt".into());
        }
        Ok(Some((mods | MOD_NOREPEAT, key)))
    }
    pub fn hotkeys(&self) -> Result<[Option<Key>; 2], String> {
        if !self.enabled.iter().any(|v| *v) {
            return Err("请至少保留一种扫码方式".into());
        }
        let keys = [self.key(0)?, self.key(1)?];
        if keys[0].is_some() && keys[0] == keys[1] {
            return Err("截图扫码和相机扫码不能使用同一快捷键".into());
        }
        Ok(keys)
    }
}
fn decode(raw: &str) -> serde_json::Result<Settings> {
    let value: serde_json::Value = serde_json::from_str(raw)?;
    let legacy = value.get("camera_keys").is_none();
    let mut settings: Settings = serde_json::from_value(value)?;
    // Only migrate the old default once. Users can still choose Ctrl+Shift+S later.
    if legacy && settings.keys == "Ctrl+Shift+S" {
        settings.keys = Settings::default().keys;
    }
    Ok(settings)
}
pub fn read() -> Result<Settings, String> {
    match RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(ROOT)
        .and_then(|k| k.get_value::<String, _>("Settings"))
    {
        Ok(s) => decode(&s).map_err(|e| format!("无法解析设置：{e}")),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(e.to_string()),
    }
}
struct Verb {
    key: String,
    label: String,
    command: String,
    active: bool,
    requires_file: bool,
}
fn verbs(s: &Settings, exe: &str) -> Vec<Verb> {
    let mut out = Vec::new();
    for (i, (flag, label)) in [
        ("screen", "截图扫码"),
        ("camera", "相机扫码"),
        ("image", "图片扫码"),
    ]
    .iter()
    .enumerate()
    {
        let active = s.menu && s.enabled[i] && s.entries[i];
        let command = format!("\"{exe}\" --{flag}");
        out.push(Verb {
            key: format!(r"{BG}\XX.ScanLink.{flag}"),
            label: label.to_string(),
            command: command.clone(),
            active,
            requires_file: false,
        });
        if i == 2 {
            out.push(Verb {
                key: format!(r"{IMAGE}\XX.ScanLink.image"),
                label: "图片扫码".into(),
                command: format!("{command} \"%1\""),
                active,
                requires_file: true,
            });
        }
    }
    out
}
fn write(s: &Settings, exe: &str) -> io::Result<()> {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    for v in verbs(s, exe) {
        if v.active {
            let (k, _) = user.create_subkey(&v.key)?;
            k.set_value("", &v.label)?;
            k.set_value("Icon", &format!("\"{exe}\",0"))?;
            // Explorer hides Single verbs when the user clicks empty space.
            // Also remove this value from background keys created by 0.2.0.
            if v.requires_file {
                k.set_value("MultiSelectModel", &"Single")?;
            } else if let Err(e) = k.delete_value("MultiSelectModel") {
                if e.kind() != io::ErrorKind::NotFound {
                    return Err(e);
                }
            }
            k.create_subkey("command")?.0.set_value("", &v.command)?;
        } else if let Err(e) = user.delete_subkey_all(&v.key) {
            if e.kind() != io::ErrorKind::NotFound {
                return Err(e);
            }
        }
    }
    user.create_subkey(ROOT)?
        .0
        .set_value("Settings", &serde_json::to_string(s)?)?;
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null()) }
    Ok(())
}
fn startup_command(exe: &str) -> String {
    format!("\"{exe}\" {STARTUP_FLAG}")
}

fn set_startup(enabled: bool, exe: &str) -> io::Result<()> {
    let user = RegKey::predef(HKEY_CURRENT_USER);
    if enabled {
        user.create_subkey(RUN)?
            .0
            .set_value(STARTUP_NAME, &startup_command(exe))
    } else {
        match user
            .open_subkey_with_flags(RUN, winreg::enums::KEY_SET_VALUE)
            .and_then(|key| key.delete_value(STARTUP_NAME))
        {
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

pub fn save(prev: &Settings, next: &Settings, exe: &Path) -> Result<(), String> {
    let path = exe.to_str().ok_or("无法解析程序路径")?;
    // Update Run last so a failed settings/menu write can't change login behavior.
    let result = write(next, path).and_then(|()| {
        if prev.auto_start != next.auto_start {
            set_startup(next.auto_start, path)
                .map_err(|e| io::Error::new(e.kind(), format!("设置开机自启动失败：{e}")))?;
        }
        Ok(())
    });
    if let Err(e) = result {
        return match write(prev, path) {
            Ok(()) => Err(format!("未能保存，已撤回变更：{e}")),
            Err(other) => Err(format!("写入失败：{e}。请检查右键菜单：{other}")),
        };
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_is_opt_in_and_quotes_the_executable() {
        assert!(!decode(r#"{"shortcut":true}"#).unwrap().auto_start);
        let s = Settings {
            auto_start: true,
            ..Default::default()
        };
        assert!(
            decode(&serde_json::to_string(&s).unwrap())
                .unwrap()
                .auto_start
        );
        assert_eq!(
            startup_command(r"C:\扫码 工具\ScanLink.exe"),
            r#""C:\扫码 工具\ScanLink.exe" --startup"#
        );
    }

    #[test]
    fn only_the_image_file_verb_requires_a_selection() {
        let plan = verbs(&Settings::default(), "app.exe");
        assert_eq!(plan.iter().filter(|v| v.requires_file).count(), 1);
        for v in plan {
            assert_eq!(v.requires_file, v.key.starts_with(IMAGE));
            assert_eq!(v.requires_file, v.command.contains("%1"));
        }
    }
    #[test]
    fn combinations() {
        for bits in 0..128 {
            let s = Settings {
                menu: bits & 1 != 0,
                enabled: [bits & 2 != 0, bits & 4 != 0, bits & 8 != 0],
                entries: [bits & 16 != 0, bits & 32 != 0, bits & 64 != 0],
                ..Default::default()
            };
            let plan = verbs(&s, r"C:\扫码 工具\ScanLink.exe");
            for (v, i) in plan.iter().zip([0, 1, 2, 2]) {
                assert_eq!(v.active, s.menu && s.enabled[i] && s.entries[i]);
            }
            assert_eq!(
                plan[3].command,
                r#""C:\扫码 工具\ScanLink.exe" --image "%1""#
            );
        }
    }
    #[test]
    fn independent_shortcuts() {
        let mods = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;
        let screen = Some((mods, b'S' as u32));
        let camera = Some((mods, b'C' as u32));
        let mut s = Settings::default();
        assert_eq!(s.hotkeys().unwrap(), [None, None]);
        s.camera_shortcut = true;
        assert_eq!(s.hotkeys().unwrap(), [None, camera]);
        s.shortcut = true;
        assert_eq!(s.hotkeys().unwrap(), [screen, camera]);
        s.enabled[0] = false;
        assert_eq!(s.hotkeys().unwrap(), [None, camera]);
        s.enabled = [true, false, true];
        assert_eq!(s.hotkeys().unwrap(), [screen, None]);
        s.enabled = [false; 3];
        assert!(s.hotkeys().is_err());
    }
    #[test]
    fn shortcut_validation() {
        let mut s = Settings {
            shortcut: true,
            camera_shortcut: true,
            ..Default::default()
        };
        for bad in ["Shift+S", "S", "Ctrl+Ctrl+A", "Alt+F12", "Ctrl+", "X+A"] {
            s.camera_keys = bad.into();
            assert!(s.hotkeys().is_err());
        }
        s.camera_keys = "Alt+Ctrl+S".into();
        assert!(s.hotkeys().is_err());
        s.camera_shortcut = false;
        assert!(s.hotkeys().is_ok());
    }
    #[test]
    fn upgrade_shortcuts() {
        let mut s = decode(r#"{"shortcut":true,"keys":"Ctrl+Shift+S"}"#).unwrap();
        assert_eq!(s.keys, "Ctrl+Alt+S");
        assert_eq!(s.camera_keys, "Ctrl+Alt+C");
        assert!(s.shortcut && !s.camera_shortcut);
        assert_eq!(decode(r#"{"keys":"Alt+7"}"#).unwrap().keys, "Alt+7");
        s.keys = "Ctrl+Shift+S".into();
        s.camera_keys = "Ctrl+9".into();
        s.camera_shortcut = true;
        assert_eq!(decode(&serde_json::to_string(&s).unwrap()).unwrap(), s);
    }
}
