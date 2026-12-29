use serde::{Deserialize, Serialize};
use std::{io, path::Path, ptr::null};
use windows_sys::Win32::UI::{Input::KeyboardAndMouse::*, Shell::*};
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

const ROOT: &str = r"Software\XX\ScanLink";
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
    pub auto_open: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            enabled: [true; 3],
            menu: false,
            entries: [true; 3],
            shortcut: false,
            keys: "Ctrl+Shift+S".into(),
            auto_open: false,
        }
    }
}
impl Settings {
    pub fn key(&self) -> Result<Option<(u32, u32)>, String> {
        if !self.enabled.iter().any(|v| *v) {
            return Err("请至少保留一种扫码方式".into());
        }
        if !self.shortcut || !self.enabled[0] {
            return Ok(None);
        }
        let mut all = self.keys.split('+').collect::<Vec<_>>();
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
}
pub fn read() -> Result<Settings, String> {
    match RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(ROOT)
        .and_then(|k| k.get_value::<String, _>("Settings"))
    {
        Ok(s) => serde_json::from_str(&s).map_err(|e| format!("无法解析设置：{e}")),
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
pub fn save(prev: &Settings, next: &Settings, exe: &Path) -> Result<(), String> {
    let path = exe.to_str().ok_or("无法解析程序路径")?;
    if let Err(e) = write(next, path) {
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
    fn shortcut() {
        let mut s = Settings {
            shortcut: true,
            ..Default::default()
        };
        assert_eq!(
            s.key().unwrap(),
            Some((MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, 83))
        );
        for bad in ["Shift+S", "S", "Ctrl+Ctrl+A", "Alt+F12", "Ctrl+", "X+A"] {
            s.keys = bad.into();
            assert!(s.key().is_err());
        }
        s.enabled[0] = false;
        assert!(s.key().unwrap().is_none());
    }
}
