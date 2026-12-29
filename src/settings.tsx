import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Icon } from "./icons";

export const methods = ["截图扫码", "相机扫码", "图片扫码"];
export const defaults = {
  enabled: [true, true, true],
  menu: false,
  entries: [true, true, true],
  shortcut: false,
  keys: "Ctrl+Shift+S",
  auto_open: false,
};
export type Options = typeof defaults;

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
  current,
  close,
  saved,
}: {
  current: Options;
  close: () => void;
  saved: (o: Options) => void;
}) {
  const [s, set] = useState(current);
  const [error, fail] = useState("");
  const [saving, lock] = useState(false);
  const [recording, record] = useState(false);
  const patch = (p: Partial<Options>) => {
    fail("");
    set({ ...s, ...p });
  };
  function capture(e: React.KeyboardEvent) {
    if (e.key === "Tab") return;
    e.preventDefault();
    if (e.key === "Escape") {
      e.currentTarget instanceof HTMLElement && e.currentTarget.blur();
      return;
    }
    if (["Control", "Alt", "Shift"].includes(e.key)) return;
    if (e.metaKey || (!e.ctrlKey && !e.altKey) || !/^Key[A-Z]$|^Digit[0-9]$/.test(e.code)) {
      fail("请按住 Ctrl 或 Alt，再按一个字母或数字，可加 Shift。");
      return;
    }
    patch({
      keys: [e.ctrlKey && "Ctrl", e.altKey && "Alt", e.shiftKey && "Shift", e.code.slice(-1)]
        .filter(Boolean)
        .join("+"),
    });
    (e.currentTarget as HTMLElement).blur();
  }
  async function commit() {
    if (!s.enabled.some(Boolean)) {
      fail("请至少保留一种扫码方式");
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
          <div className="row">
            <div>
              <b>全局截图扫码快捷键</b>
              <small>{s.enabled[0] ? "运行时有效，最小化后也能使用" : "请先启用截图扫码"}</small>
            </div>
            <Toggle
              label="全局截图扫码快捷键"
              disabled={!s.enabled[0]}
              checked={s.shortcut}
              change={(shortcut) => patch({ shortcut })}
            />
          </div>
          {s.enabled[0] && s.shortcut && (
            <div className="record">
              <button
                className="key"
                onFocus={() => record(true)}
                onBlur={() => record(false)}
                onKeyDown={capture}
              >
                <Icon name="keyboard" size={18} />
                {recording ? "请按组合键…" : s.keys}
              </button>
              <small>点击录入，使用 Ctrl 或 Alt 加字母或数字</small>
            </div>
          )}
        </div>
        <div className="panel">
          <div className="row">
            <div>
              <b>自动打开链接</b>
              <small>仅建议在扫描可信二维码时启用</small>
            </div>
            <Toggle
              label="自动打开链接"
              checked={s.auto_open}
              change={(auto_open) => patch({ auto_open })}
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
