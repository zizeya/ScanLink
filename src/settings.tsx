import { useImperativeHandle, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Icon } from "./icons";

export const methods = ["截图扫码", "相机扫码", "图片扫码"];
export const defaults = {
  enabled: [true, true, true],
  menu: false,
  entries: [true, true, true],
  shortcut: false,
  keys: "Ctrl+Alt+S",
  camera_shortcut: false,
  camera_keys: "Ctrl+Alt+C",
  auto_open: false,
  auto_start: false,
};
export type Options = typeof defaults;
const shortcuts = [
  ["shortcut", "keys"],
  ["camera_shortcut", "camera_keys"],
] as const;
type KeyField = (typeof shortcuts)[number][1];

function Toggle({
  checked,
  label,
  change,
  disabled = false,
}: {
  checked: boolean;
  label: string;
  change: (on: boolean) => void;
  disabled?: boolean;
}) {
  return (
    <button
      type="button"
      className="switch"
      disabled={disabled}
      aria-label={label}
      aria-checked={checked}
      role="switch"
      onClick={() => change(!checked)}
    >
      <i />
    </button>
  );
}

export function Settings({
  ref,
  current,
  close,
  saved,
}: {
  ref: React.Ref<(keys: string) => boolean>;
  current: Options;
  close: () => void;
  saved: (o: Options) => void;
}) {
  const [s, set] = useState(current);
  const [error, fail] = useState("");
  const [saving, lock] = useState(false);
  const [recording, record] = useState<KeyField | null>(null);
  const patch = (p: Partial<Options>) => {
    fail("");
    set({ ...s, ...p });
  };
  // Windows intercepts combinations already registered by ScanLink before keydown.
  useImperativeHandle(ref, () => (keys) => {
    if (!recording) return false;
    patch({ [recording]: keys });
    if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    return true;
  });
  function capture(e: React.KeyboardEvent<HTMLButtonElement>, field: KeyField) {
    if (e.key === "Tab") return;
    e.preventDefault();
    if (e.key === "Escape") {
      e.currentTarget.blur();
      return;
    }
    if (["Control", "Alt", "Shift"].includes(e.key)) return;
    if (e.metaKey || (!e.ctrlKey && !e.altKey) || !/^Key[A-Z]$|^Digit[0-9]$/.test(e.code)) {
      fail("请按住 Ctrl 或 Alt，再按一个字母或数字，可加 Shift。");
      return;
    }
    patch({
      [field]: [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.code.slice(-1)]
        .filter(Boolean)
        .join("+"),
    });
    e.currentTarget.blur();
  }
  async function commit() {
    if (!s.enabled.some(Boolean)) {
      fail("请至少保留一种扫码方式");
      return;
    }
    if (shortcuts.every(([toggle], i) => s.enabled[i] && s[toggle]) && s.keys === s.camera_keys) {
      fail("截图扫码和相机扫码不能使用同一快捷键");
      return;
    }
    lock(true);
    try {
      await invoke("save_settings", { options: s });
      saved(s);
    } catch (e) {
      fail(String(e));
      lock(false);
    }
  }
  return (
    <section className="settings">
      <header>
        <button className="icon" onClick={close} disabled={saving} aria-label="取消并返回">
          <Icon name="back" />
        </button>
        <h1>设置</h1>
      </header>
      <div className="prefs">
        <div className="panel">
          <div className="row">
            <div>
              <b>注册到 Windows 右键菜单</b>
              <small>桌面和文件夹空白处，图片文件可直接扫码</small>
            </div>
            <Toggle label="右键菜单总开关" checked={s.menu} change={(menu) => patch({ menu })} />
          </div>
          <div className="grid caption">
            <span>扫码方式</span>
            <span>启用</span>
            <span>右键显示</span>
          </div>
          {methods.map((m, i) => (
            <div className="grid" key={m}>
              <span>{m}</span>
              <Toggle
                label={"启用" + m}
                checked={s.enabled[i]}
                change={(v) => patch({ enabled: s.enabled.map((x, j) => (i === j ? v : x)) })}
              />
              <Toggle
                label={"右键显示" + m}
                checked={s.entries[i]}
                disabled={!s.menu || !s.enabled[i]}
                change={(v) => patch({ entries: s.entries.map((x, j) => (i === j ? v : x)) })}
              />
            </div>
          ))}
          {s.menu && !s.enabled.some((v, i) => v && s.entries[i]) && (
            <small>当前没有勾选任何右键入口。</small>
          )}
        </div>
        <div className="panel">
          <b>全局快捷键</b>
          <small>截图快捷键在后台识别并复制。点击按键框，按 Ctrl 或 Alt 加字母或数字。</small>
          {shortcuts.map(([toggle, field], i) => (
            <div className="record" key={field}>
              <span>{methods[i]}</span>
              <button
                className="key"
                aria-label={methods[i] + "快捷键 " + s[field]}
                disabled={!s.enabled[i] || !s[toggle]}
                onFocus={() => record(field)}
                onBlur={() => record(null)}
                onKeyDown={(e) => capture(e, field)}
              >
                <Icon name="keyboard" size={18} />
                {recording === field ? "请按组合键…" : s[field]}
              </button>
              <Toggle
                label={"全局" + methods[i] + "快捷键"}
                disabled={!s.enabled[i]}
                checked={s[toggle]}
                change={(on) => patch({ [toggle]: on })}
              />
            </div>
          ))}
        </div>
        <div className="panel">
          <div className="row">
            <div>
              <b>自动打开链接</b>
              <small>仅建议扫描可信二维码时启用。后台截图不会打开链接。</small>
            </div>
            <Toggle
              label="自动打开链接"
              checked={s.auto_open}
              change={(auto_open) => patch({ auto_open })}
            />
          </div>
          <div className="row startup">
            <div>
              <b>开机自启动</b>
              <small>登录 Windows 后在系统托盘运行，不弹出主窗口</small>
            </div>
            <Toggle
              label="开机自启动"
              checked={s.auto_start}
              change={(auto_start) => patch({ auto_start })}
            />
          </div>
        </div>
      </div>
      <footer>
        {error && <span role="alert">{error}</span>}
        <button disabled={saving} onClick={close}>
          取消
        </button>
        <button className="blue" disabled={saving} onClick={commit}>
          {saving ? "保存中…" : "保存设置"}
        </button>
      </footer>
    </section>
  );
}
