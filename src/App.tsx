import { useEffect, useRef, useState } from "react";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Html5Qrcode } from "html5-qrcode";
import { Icon, type Glyph } from "./icons";
import { Settings, defaults, methods, type Options } from "./settings";

type Mode = "screen" | "background" | "camera" | "pick" | "file";
type ResultItem = { text: string; method: number; time: string };
const symbols: Glyph[] = ["monitor", "camera", "image"];

function webLink(raw: string) {
  const text = raw.trim();
  if (/[\s\\]/.test(text)) return "";
  const explicit = /^https?:\/\//i.test(text);
  const host = text.split(/[/:?#]/)[0];
  if (
    !explicit &&
    !/^(\d{1,3}\.){3}\d{1,3}$/.test(host) &&
    !/^(?:[a-z0-9-]+\.)+(?:com|cn|net|org|io|gov|edu|co|app|dev|me|tv|cc|info|biz|xyz|top|vip|ltd)$/i.test(
      host,
    )
  )
    return "";
  try {
    const url = new URL(explicit ? text : "https://" + text);
    if (
      url.username ||
      url.password ||
      !url.hostname ||
      !["http:", "https:"].includes(url.protocol)
    )
      return "";
    return url.href;
  } catch {
    return "";
  }
}

// A new panel can mount while the previous camera is still starting or stopping.
let cameraQueue = Promise.resolve();

function Camera({ done, close }: { done: (s: string) => void; close: (error?: string) => void }) {
  const panel = useRef<HTMLDivElement>(null);
  const [devices, setDevices] = useState<MediaDeviceInfo[]>([]);
  const [activeId, setActiveId] = useState("");
  const [id, select] = useState("");
  const [playing, setPlaying] = useState(false);
  useEffect(() => {
    let cancelled = false,
      found = false;
    let stop: (() => Promise<void>) | undefined;
    const run = async () => {
      const host = panel.current;
      if (cancelled || !host) return;
      const reader = new Html5Qrcode(host.id);
      const loadDevices = async () => {
        // getCameras() would briefly open another stream just to get the device list.
        const list = await navigator.mediaDevices.enumerateDevices();
        if (cancelled) return;
        const cameras = list.filter((d) => d.kind === "videoinput" && d.deviceId);
        if (cameras.length < 2) return;
        setDevices(cameras);
        setActiveId(reader.getRunningTrackSettings().deviceId || "");
      };
      const onPlaying = (event: Event) => {
        if (cancelled) {
          // Don't start the decoder on a panel that closed while awaiting permission.
          event.stopPropagation();
          return;
        }
        setPlaying(true);
        if (!id) void loadDevices().catch(() => {});
      };
      host.addEventListener("playing", onPlaying, { capture: true, once: true });

      // Explicit videoConstraints allow an empty constraint set for the system default.
      const videoConstraints = id ? { deviceId: { exact: id } } : {};
      await reader.start(
        videoConstraints,
        {
          videoConstraints,
          fps: 15,
          qrbox: (w, h) => {
            const side = Math.min(260, Math.floor(Math.min(w, h) * 0.8));
            return { width: side, height: side };
          },
        },
        (text) => {
          if (!found && !cancelled) {
            found = true;
            done(text);
          }
        },
        () => {},
      );
      stop = async () => {
        const stream = host.querySelector("video")?.srcObject;
        if (!host.isConnected && !reader.isScanning && stream instanceof MediaStream) {
          // Release immediately without removing a detached video mid-play() in html5-qrcode.
          for (const track of stream.getTracks()) track.stop();
          return;
        }
        await reader.stop();
      };
    };
    cameraQueue = cameraQueue.then(run).catch((e) => {
      if (!cancelled) close("相机不可用，请检查权限或设备占用。" + String(e));
    });
    return () => {
      cancelled = true;
      cameraQueue = cameraQueue.then(() => stop?.()).catch(() => {});
    };
  }, [id]);
  return (
    <div className="camera panel">
      <div className="row">
        <b role="status">{playing ? "将二维码对准扫描框" : "正在启动相机…"}</b>
        <button onClick={() => close()}>
          <Icon name="close" size={16} />
          关闭相机
        </button>
      </div>
      <div id="reader" ref={panel} />
      {devices.length > 1 && (
        <select
          aria-label="切换摄像头"
          disabled={!playing}
          value={id || activeId || devices[0].deviceId}
          onChange={(e) => {
            setPlaying(false);
            select(e.target.value);
          }}
        >
          {devices.map((c, i) => (
            <option key={c.deviceId} value={c.deviceId}>
              {c.label || "相机 " + (i + 1)}
            </option>
          ))}
        </select>
      )}
    </div>
  );
}

export default function App() {
  const [options, setOptions] = useState(defaults);
  const current = useRef(options);
  const [settings, showSettings] = useState(false);
  const recordShortcut = useRef<((keys: string) => boolean) | null>(null);
  const [camera, showCamera] = useState(false);
  const [busy, loading] = useState(false);
  const [ready, setReady] = useState(false);
  const [info, message] = useState("");
  const [result, display] = useState<ResultItem | null>(null);
  const [recent, remember] = useState<ResultItem[]>([]);
  const fileInput = useRef<HTMLInputElement>(null);
  const fileReader = useRef<Html5Qrcode | null>(null);
  const working = useRef(false);
  const draining = useRef(false);
  const url = result && webLink(result.text);
  function update(o: Options) {
    current.current = o;
    setOptions(o);
  }
  function open(url: string) {
    invoke("open_link", { url }).catch((e) => message("打开失败 · " + String(e)));
  }
  async function report(outcome: { Ok: string } | { Err: string }) {
    if (!isTauri()) {
      if ("Err" in outcome) return message(outcome.Err);
      try {
        await navigator.clipboard.writeText(outcome.Ok);
        message("已复制到剪贴板");
      } catch {
        message("自动复制失败，请手动复制");
      }
      return;
    }
    try {
      message(await invoke<string>("report_scan", { outcome }));
    } catch (e) {
      message("Err" in outcome ? outcome.Err : "无法处理扫码结果 · " + String(e));
    }
  }
  async function finish(text: string, method: number, background = false) {
    if (!background) showCamera(false);
    message("");
    const item = { text, method, time: new Date().toTimeString().slice(0, 5) };
    display(item);
    remember((list) => [item, ...list.filter((v) => v.text !== text)].slice(0, 10));
    await report({ Ok: text });
    if (!background && current.current.auto_open) {
      const link = webLink(text);
      if (link) open(link);
    }
  }
  async function scan(mode: Mode, file?: File) {
    if (working.current) return;
    const background = mode === "background";
    const i = mode === "screen" || background ? 0 : mode === "camera" ? 1 : 2;
    if (!current.current.enabled[i]) return;
    if (!background) {
      showSettings(false);
      message("");
      showCamera(mode === "camera");
      if (mode === "camera") return;
      loading(true);
    }
    working.current = true;
    try {
      if (mode === "screen" || background) {
        const text = await invoke<string>("scan_screen", { background });
        await finish(text, 0, background);
        return;
      }
      if (!file) {
        const bytes = await invoke<ArrayBuffer>("shell_image", { pick: mode === "pick" });
        if (!bytes.byteLength) return;
        file = new File([bytes], "scan.png", { type: "image/png" });
      }
      if (file.size > 32 * 1024 * 1024) throw Error("图片超过 32 MB，请先缩小图片");
      fileReader.current ??= new Html5Qrcode("file-reader");
      const text = await fileReader.current.scanFile(file, false);
      await finish(text, 2);
    } catch (e) {
      display(null);
      const err = String(e);
      const error =
        mode === "screen" || background
          ? err
          : /notfound|no qr|no multi|formatsexception|error event|\[object Event\]/i.test(err)
            ? "图片中未发现二维码，请换一张图片再试"
            : "识别失败 · " + err;
      await report({ Err: error });
    } finally {
      working.current = false;
      if (!background) loading(false);
    }
  }
  useEffect(() => {
    if (!isTauri()) {
      setReady(true);
      return;
    }
    let disposed = false,
      pending = false,
      initialized = false,
      unlisten = () => {};
    async function drain() {
      pending = true;
      if (!initialized || draining.current) return;
      draining.current = true;
      try {
        while (!disposed) {
          pending = false;
          const action = await invoke<[Mode, boolean] | null>("next_action");
          if (!action) {
            if (pending) continue;
            break;
          }
          const [mode, hotkey] = action;
          if (hotkey && recordShortcut.current) {
            const { keys, camera_keys } = current.current;
            if (recordShortcut.current(mode === "camera" ? camera_keys : keys)) continue;
          }
          while (working.current) await new Promise((r) => setTimeout(r, 80));
          await scan(mode);
        }
      } catch (e) {
        message(String(e));
      } finally {
        draining.current = false;
      }
    }
    void (async () => {
      const off = await listen("scan-request", () => void drain());
      if (disposed) {
        off();
        return;
      }
      unlisten = off;
      const [o, warning] = await invoke<[Options, string]>("load_settings");
      update(o);
      message(warning);
      setReady(true);
      initialized = true;
      await drain();
    })().catch((e) => {
      message(String(e));
      setReady(true);
    });
    return () => {
      disposed = true;
      unlisten();
    };
  }, []);
  async function copy() {
    if (!result) return;
    try {
      await navigator.clipboard.writeText(result.text);
      message("已复制到剪贴板");
    } catch {
      message("无法访问剪贴板，请选中文字后按 Ctrl+C");
    }
  }
  const shortcut = options.enabled[0] && options.shortcut;
  return (
    <>
      <div id="file-reader" hidden />
      <input
        type="file"
        accept="image/*"
        hidden
        ref={fileInput}
        onChange={(e) => {
          const f = e.target.files?.[0];
          e.target.value = "";
          if (f) void scan("file", f);
        }}
      />
      {settings ? (
        <Settings
          ref={recordShortcut}
          current={options}
          saved={(o) => {
            update(o);
            showSettings(false);
            message("设置已保存");
          }}
          close={() => showSettings(false)}
        />
      ) : (
        <main>
          <header>
            <span className="mark">
              <Icon name="scan" size={23} />
            </span>
            <h1>链扫</h1>
            <button
              className="gear"
              disabled={busy || !ready}
              onClick={() => {
                showCamera(false);
                showSettings(true);
              }}
            >
              <Icon name="settings" size={17} />
              设置
            </button>
          </header>
          {camera ? (
            <Camera
              done={(s) => void finish(s, 1)}
              close={(e) => {
                showCamera(false);
                if (e) {
                  display(null);
                  void report({ Err: e });
                } else message("");
              }}
            />
          ) : (
            <div className="choices">
              {options.enabled[0] && (
                <button className="hero" disabled={!ready || busy} onClick={() => scan("screen")}>
                  <span className="tile">
                    <Icon name="monitor" size={28} />
                  </span>
                  <span>
                    <strong>截图扫码</strong>
                    <small>自动隐藏窗口，识别屏幕上的二维码</small>
                  </span>
                  {shortcut ? <kbd>{options.keys}</kbd> : <Icon name="arrow" />}
                </button>
              )}
              <div className="duo">
                {[1, 2].map(
                  (i) =>
                    options.enabled[i] && (
                      <button
                        key={i}
                        disabled={!ready || busy}
                        onClick={() => (i === 1 ? scan("camera") : fileInput.current?.click())}
                      >
                        <span className={"tile c" + i}>
                          <Icon name={symbols[i]} size={22} />
                        </span>
                        {i === 1 && options.camera_shortcut ? (
                          <span>
                            <b>{methods[i]}</b>
                            <kbd>{options.camera_keys}</kbd>
                          </span>
                        ) : (
                          <>
                            <b>{methods[i]}</b>
                            <Icon name="arrow" size={16} />
                          </>
                        )}
                      </button>
                    ),
                )}
              </div>
            </div>
          )}
          <article className="panel result" aria-live="polite">
            <div className="row">
              <b>识别结果</b>
              {result && !busy && (
                <span className="meta">
                  {methods[result.method]} · {result.time}
                </span>
              )}
            </div>
            {busy ? (
              <div className="empty">正在识别…</div>
            ) : result ? (
              <>
                <p data-result>{result.text}</p>
                <div className="actions">
                  <button onClick={copy}>
                    <Icon name="copy" size={16} />
                    复制
                  </button>
                  {url && (
                    <button className="blue" onClick={() => open(url)}>
                      <Icon name="link" size={16} />
                      打开链接
                    </button>
                  )}
                </div>
              </>
            ) : (
              <div className="empty">
                <Icon name="scan" size={30} />
                <span>{info || "扫码后，内容会显示在这里"}</span>
              </div>
            )}
            {info && result && <small>{info}</small>}
          </article>
          <div className="row history">
            <b>
              <Icon name="history" size={17} />
              最近识别
            </b>
            {recent.length > 0 && (
              <button
                onClick={() => {
                  remember([]);
                  display(null);
                  message("");
                }}
              >
                清空
              </button>
            )}
          </div>
          {!recent.length ? (
            <small>仅保留本次运行的最近 10 条记录</small>
          ) : (
            recent.map((item) => (
              <button
                className="past"
                key={item.text}
                onClick={() => {
                  display(item);
                  message("");
                }}
              >
                <Icon name={symbols[item.method]} size={17} />
                <span>{item.text}</span>
                <time>{item.time}</time>
              </button>
            ))
          )}
        </main>
      )}
    </>
  );
}
