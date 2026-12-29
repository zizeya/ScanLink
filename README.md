# 链扫（ScanLink）0.2.1

Windows x64 桌面工具，采用 Tauri 2、React、TypeScript 及 Rust。可直接运行随附的 `ScanLink.exe`，需要系统有 WebView2 运行时。

## 使用

| 入口 | 行为 |
| --- | --- |
| 截图扫码 | 应用内点击会临时隐藏窗口，识别后恢复。快捷键和 Windows 右键菜单会在后台扫描，不改变窗口状态，不自动打开链接。截图只在内存中处理。 |
| 相机扫码 | 允许摄像头权限后对准二维码。多摄像头设备可切换，成功或关闭后释放相机。 |
| 图片扫码 | 选择本地图片，也可以直接右键图片文件。建议使用清晰的 PNG 或 JPEG，最大 32 MB。 |

三种方式识别成功后都会把内容复制到 Windows 剪贴板，并在系统通知中显示结果预览。识别失败或自动复制失败时会通知原因，取消选择图片或主动关闭相机不会提示失败。Windows 的通知设置和勿扰模式会影响通知显示。

点击识别记录可以重新查看和复制。最近 10 条按内容去重，只留在本次运行的内存里。启动时读取当前用户的设置，不随源码包传递。新用户默认关闭右键、全局快捷键、自动打开链接和开机自启动。

从右键菜单首次启动截图扫码后，链扫会留在系统托盘。单击托盘图标或再次运行程序可以打开主窗口，右击托盘图标可选择退出。应用内容区和标题栏已屏蔽默认右键菜单，浏览器快捷键已禁用。仍可选中文字按 Ctrl+C 复制。

## 设置

1. **注册到 Windows 右键菜单** 控制全部菜单项。打开后，在桌面或文件夹空白处右击。Windows 11 若没有直接显示，可选“显示更多选项”。
2. 每一行的 **启用** 控制该方式在应用内是否可用，至少保留一个。**右键显示** 只控制对应菜单项。关闭图片的右键开关也会移除图片文件上的入口。
3. **全局快捷键** 可分别开启。截图扫码默认 `Ctrl+Alt+S`，相机扫码默认 `Ctrl+Alt+C`。开启后点击按键框，按住 Ctrl 或 Alt 加字母或数字，可加 Shift，再点“保存设置”。两种方式同时开启时不能使用相同的组合键。最小化后仍可使用，关闭主窗口即释放快捷键。
4. **自动打开链接** 控制前台扫码后是否自动打开 HTTP 或 HTTPS 网址。仅建议扫描可信二维码时启用。后台截图始终只复制并通知。
5. **开机自启动** 开启并保存后，下次登录 Windows 时链扫会静默启动到系统托盘。全局快捷键需要单独开启。关闭开关并保存即可移除启动项。

从仅支持截图快捷键的版本升级时，原来的 `Ctrl+Shift+S` 会更新为 `Ctrl+Alt+S`，其他自定义组合保持不变。相机快捷键默认关闭。

## 移动或删除程序

从更名前的版本升级时，请先在旧版关闭右键菜单并保存，然后退出旧版。链扫使用新的注册表路径，首次启动时需重新设置快捷键、右键菜单等选项。

右键菜单和自启动项绑定可执行文件的绝对路径。移动或删除前关闭菜单总开关和开机自启动并保存，退出程序。移动后运行新位置的程序，再按需打开开关并保存。这些设置仅对当前用户生效，无需管理员权限。

- 配置保存在 `HKCU\Software\XX\ScanLink` 的 `Settings` 值中。
- 自启动使用 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 下的 `XX.ScanLink` 值，启动参数为 `--startup`。
- 空白处菜单使用 `HKCU\Software\Classes\Directory\Background\shell` 下三个 `XX.ScanLink.*` 子项。
- 图片文件使用 `HKCU\Software\Classes\SystemFileAssociations\image\shell\XX.ScanLink.image`。
- 维护参数 `--repair-menu` 按当前设置修复菜单，保留已有开关和快捷键。
- `--install-menu` 开启并绑定三项，`--remove-menu` 解除菜单，均建议先退出应用。命令行还支持 `--screen`、`--camera`、`--image` 和 `--image "图片绝对路径"`。

## 0.2.1 更新

修复桌面和文件夹空白处右键没有扫码入口的问题。仅图片文件菜单要求选中单个文件。保存设置或使用 `--repair-menu` 会清除旧版写入的错误限制。

## 开发与构建

需要 Node.js 22.12 以上、Rust stable MSVC、Visual Studio C++ 构建工具和 WebView2。请先退出运行中的同款程序，以免请求被转发给已有窗口。PowerShell 在本目录执行以下命令。

```powershell
npm.cmd ci
npm.cmd run tauri dev
```

单独验证前端、运行 Rust 测试及生成 Windows 单文件程序可用以下命令。

```powershell
npm.cmd run build
cargo test --manifest-path src-tauri/Cargo.toml --locked --lib --features tauri/custom-protocol
cargo build --manifest-path src-tauri/Cargo.toml --locked --release --features tauri/custom-protocol
```

默认产物为 `src-tauri/target/release/ScanLink.exe`。如需 WiX 或 NSIS 安装包，运行 `npm.cmd run tauri build`。菜单注册由应用设置控制。

## 来源与改动

基于 Claude 导出文件中索引 8 的 `Greeting` 恢复。原始三份文件及历史版本单独保存在 `Greeting.zip`。当前工程重建了入口、依赖、图标和构建配置，重新设计了界面，保留了 html5-qrcode 和 rqrr 识别逻辑。截图改用 Windows GDI，使用系统 API 注册全局热键、写入当前用户菜单和转发已有窗口的请求。

| 文件 | 负责内容 |
| --- | --- |
| `src/App.tsx` | 扫码、结果、最近识别和外部请求调度 |
| `src/settings.tsx` | 设置界面、快捷键录入 |
| `src-tauri/src/lib.rs` | 窗口生命周期、命令及请求队列 |
| `src-tauri/src/settings.rs` | 设置、右键命令与注册表 |
| `src-tauri/src/shell.rs` | 快捷键、单实例转发、系统文件选择和链接 |
| `src-tauri/src/desktop.rs` | Windows 系统托盘、通知和剪贴板 |
| `src-tauri/src/screen.rs` | 屏幕采集、灰度转换与识别测试 |
