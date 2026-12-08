# Airpimo 开发说明

本文仅描述当前使用的项目架构、环境与操作，不包含历史变更或补丁升级记录。执行前以 `package.json` 中实际存在的 scripts 为准。

## 开发环境

- Node.js 与 npm：`npm ci` 安装锁定依赖。
- Rust：安装对应 Windows MSVC 或 macOS target，以及 Tauri 需要的编译工具。
- Windows 7：保留独立兼容配置，包括固定版 WebView2 109、Win7 PE/API 与 C++ ABI 校验。
- UxPlay/GStreamer：须使用已审核的原生引擎和完整运行库；不可混用不兼容的 SDK/MSYS2 DLL。

```sh
npm ci
npm run test:source
npm test
npm run build
npm run tauri dev
```

可以使用 `npm run desktop:dev` 启动会选择本地原生运行资源的开发入口。如果接收引擎无法运行，请先检查选用的 Sidecar、GStreamer DLL/插件及其依赖，而不是关闭运行库校验。

### macOS 开发模式的 Airpimo Player 名称

当 `npm run desktop:dev` 使用显式 `--uxplay` 或已验证的原生引擎缓存时，
会在 `src-tauri/target/airpimo-player-dev/Airpimo Player.app` 生成**仅用于开发的应用副本**，
以 `CFBundleName` / `CFBundleDisplayName` 和 `Airpimo Player` 可执行文件名供 macOS
在创建窗口之前识别菜单栏及 Dock 身份。
它不会修改或重新编译原始 `uxplay`，也不参与正式发布包构建。
副本在原始引擎变更后自动更新；为避免和主程序图标混淆，播放器不打包主程序的 `icon.icns`，由 macOS 显示默认应用图标。已有旧图标会在下一次准备副本时清理；使用新行为需退出原播放器后重新启动 `desktop:dev`。

主程序在 `tauri dev` 中直接运行 Cargo 的小写 `airpimo` 文件。开发构建会在 AppKit 初始化前将进程显示名设置为 `Airpimo`，不修改 Cargo 产物或 Windows 发布程序名称。
开发模式下如果使用特殊的 `@executable_path` 相对依赖，应在 Mac 实机确认复制后的加载路径。

## Windows 构建

在 PowerShell 中，根据目标选择：

```powershell
# Windows 7：先准备并检验经审计的 internal-mDNS Runtime
npm run native:verify:win7:mdns
npm run desktop:build:win7:mdns

# Windows 10/11：验证当前平台 Runtime
npm run native:verify:release
npm run desktop:build:win10
```

若未暂存真实 Runtime，或 ABI/PE/依赖检查失败，不应继续生成发布包。Windows 7 使用的 Rust/NSIS/WebView2 等应与对应构建配置一致。

## macOS 构建

在目标 Mac 上准备并验证 UxPlay/GStreamer 原生运行库，再执行：

```sh
npm run native:verify:release
npx tauri build --target x86_64-apple-darwin --bundles app,dmg
```

Apple Silicon 使用对应 `aarch64-apple-darwin` target。实际命令与资源暂存方式以当前 CI 工作流及相关 scripts 为准。验证安装后的应用能够在目标最低系统版本中独立启动并正常投屏。

## 调试与测试

- `npm run test:source`：源码校验。
- `npm test`：Node 自动测试。
- `npm run check:rust-lock`：Rust 依赖锁相关校验。
- `npm run native:verify:release`：当前平台原生发行门禁。
- Windows 原生错误码 `0xC0000135` 通常需要检查 Sidecar 和插件搜索路径及缺失 DLL。

开发者必须区分静态测试、平台构建测试和真实 AirPlay 连接测试。


## 本地模拟投屏（仅开发模式）

使用 `npm run desktop:dev` 启动，在「设置 → 诊断」底部点击「开始模拟投屏」。
开发构建会启动 `gst-launch-1.0` 的 `videotestsrc` 动态画面，并使用 Airpimo Player
已有的 Windows 窗口标题/全屏管理或 macOS 原生窗口辅助库。**这不是 AirPlay 协议测试**。

- 开发电脑需安装 GStreamer，且 `gst-launch-1.0` 可从 PATH 启动；可用环境变量
  `AIRPIMO_DEV_GST_LAUNCH` 指定其绝对路径，或沿用 `UXPLAY_DEV_GST_ROOT`。
- 如果项目已经暂存完整 GStreamer Runtime，会优先使用该 Runtime 的 `bin/gst-launch-1.0`。
- 模拟前若当前正在真实镜像/握手，入口会拒绝开始。其他情况下暂时停止真实接收服务，
  模拟结束、关闭播放器窗口或播放器异常退出后恢复原先是否开启接收的状态。
- 进入模拟时真实 AirPlay 网络端口不再监听；它不写入任何用户配置。
- 验证电源请求：Windows 使用 `powercfg /requests`，macOS 使用 `pmset -g assertions`；
  在模拟时请求应存在，停止时应释放。
- Release 构建不会注册模拟 IPC；前端模拟按钮不在生产界面显示。

需要测试 AirPlay 网络协议或真实 H.264/音频协商时仍应使用实际发送端。

## 默认投屏音量与开机启动回归

- 默认传递 `-vol 1.0`，使 UxPlay 1.73.7 通告给手机的初始音量为 100%（0 dB）。高级自定义参数仍可覆盖该默认值；若历史配置包含 `-vol 0.5`，清除它后重启接收服务再测试。此设置不修改电脑系统主音量。
- 「设置 → 配置 → 开机启动」默认关闭，点击「保存设置」才提交。它与「启动时开启接收」互相独立；启用或关闭开机启动不会重启正在运行的接收服务。
- Windows：在当前用户 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 使用 `Airpimo` 项注册当前主程序绝对路径（路径带引号）。不需管理员权限，登录后显示正常主窗口；Tauri 2.11.1 NSIS 模板的同名 Run 项卸载清理规则适用。普通卸载后重新安装可能需要重新启用（保留配置文件不会自动恢复已删除的系统启动项）。
- macOS：使用 `~/Library/LaunchAgents/com.airpimo.desktop.autostart.plist`，登录时运行一次。正式 `.app` 通过 `/usr/bin/open -a` 启动；禁用后删除文件，下一次登录不再执行。移除 `.app` 或移动安装位置之前建议先关闭开机启动。系统登录项管理策略可能阻止执行，不应绕过。开发构建注册的是当前开发产物；不要在正式版与开发版之间交替启用。
- 真机验收（Windows 7 SP1、Windows 10/11、macOS）：全新安装与旧配置升级默认未注册；启用并保存、退出、重启并登录，确认只有一个 Airpimo 实例，接收状态遵循 `auto_start`；关闭并保存后再次重启确认不自启；取消未保存的修改应不改变系统启动项；在路径含空格、中文的安装环境重复测试；投屏时确认首个手机音量减键从 100% 向下调整，多次断开重连并确认无音量跳变。上述真机验收必须在目标平台完成。
