# Terust 本地插件

## 在设置中管理插件

正式发布包预装 [Docker](docker-plugin.md) 和 [Monitor](server-monitor.md)，第一次打开插件管理页或 SSH 工具栏时自动登记，离线即可启用、禁用和卸载。预装插件改名时，即使版本号相同也会迁移安装记录，保留禁用状态及私有数据。常规更新只安装更高版本。新旧 ID 下的手动安装包仍由用户管理。卸载后不会随下次启动或升级自动恢复。旧版手动安装的 Rust 插件可在此自行卸载。从 SSH 工具栏打开已启用的插件后，宿主按清单提供当前会话的访问权限。

## 开发构建

首次构建需要 Rust 目标 `wasm32-unknown-unknown`。macOS 打包时请为 TERUST_BUNDLE_DIR 选择空目录。

```sh
rustup target add wasm32-unknown-unknown
TERUST_PLUGINS=1 TERUST_BUNDLE_DIR=target/PluginManager sh scripts/build-app.sh
sh scripts/build-plugin-examples.sh
```

第一条构建命令生成带插件宿主的 Terust.app，应用包内没有预装模块。第二条单独构建两个示例。默认调试构建未开启 Wasmtime，开发时使用 `--features plugins`。

需要运行 [TSX Gallery](plugin-tsx.md) 等使用共享 QuickJS 的插件时，用 `TERUST_QUICKJS=1` 打包。此选项同时启用插件宿主，并构建一份预编译的 QuickJS 模块。直接用 Cargo 开发时先运行 `sh runtimes/quickjs/build.sh`，再用 `--features quickjs`。仅构建普通插件无需 Zig 或 JS 引擎。

1. 同一 Vault 只允许一个桌面进程。保存终端工作并退出旧版本后，打开试用版。在 macOS 上按 ⌘, 进入 **Settings → Plugins**。安装、升级、启用、禁用和卸载都可以离线完成。
2. 点 **Install or upgrade…**，选择整个 `target/plugins/session-info` 目录。核对名称、ID、版本和权限后点 **Install**。
3. 运行时先连接有权使用的 SSH 主机，在终端顶栏点 **Plugins**，找到 Session Info 并点 **Open**。设置页和终端共用同一份插件列表。Session Info 显示当前用户、端点和本机打开次数。点击 **Copy endpoint** 复制端点。它没有执行 SSH 命令的权限。另一个示例 `target/plugins/ui-gallery` 展示[声明式控件](plugin-ui.md)。
4. 再次安装相同 ID 的更高 SemVer 版本会升级，保留启用状态及插件数据。禁用、升级、卸载都会撤销已有窗口的访问权。卸载同时删除该插件的私有键值。旧版的内置占位记录会移除，已有本地安装包和对应数据保留。

本地包没有签名或发布者认证。安装或升级时请核对权限，只安装可信来源的插件。打开插件、运行清单内的 SSH 命令、挂载终端和点击读取剪贴板时，宿主不再弹出授权框。插件可以在打开时立即执行 `reuse` 命令，包括远端允许的免密 sudo 命令。要停止访问，请关闭窗口或在设置中禁用插件。插件主动发起的业务确认和通知仍会显示。

## 写一个插件

### TypeScript 和 TSX

参见 [TSX SDK 与可安装示例](plugin-tsx.md)。清单声明 `runtime = "javascript"` 和 `abi = 8` 或 `abi = 9`，入口为 `plugin.js`。宿主需要开启 `quickjs`。两个版本共用 QuickJS 模块，宿主按清单校验组件版本。未声明 `runtime` 或指定 `"wasm"` 时继续读取 `plugin.wasm`。

### Rust

从 [Session Info 的 Cargo.toml](../plugins/session-info/Cargo.toml)、[源码](../plugins/session-info/src/lib.rs)和[打包脚本](../scripts/build-plugin-examples.sh)开始。Rust 库设置 `crate-type = ["cdylib"]`，依赖 `terust-plugin-sdk`，实现 `Plugin`，最后调用 `terust_plugin_sdk::export_plugin!(Info)`。用 `cargo build --release --target wasm32-unknown-unknown` 生成核心 Wasm。一个包目录中需要两个普通文件。

- `plugin.wasm` 最大 4 MiB，导出的 ABI 必须与清单一致。支持 ABI 5、6、7、8，默认禁止导入。启用共享 QuickJS 时，允许 [SDK](../crates/plugin-sdk/src/quickjs.rs) 导入 `terust:quickjs/v1` 下的 `render` 和 `read`。所有版本均不提供 WASI。ABI 4 插件需要用新 SDK 重新构建。
- `plugin.toml` 最大 8 KiB，包含以下五个必填字段，还可声明下方列出的可选字段。ID 以小写字母开头，最多 48 个小写字母、数字或连字符。权限数组可以为空。未知权限、重复权限、同版本和降级会被拒绝。

```toml
id = "session-info"
name = "Session Info"
version = "1.0.0"
abi = 5
permissions = ["session", "theme", "storage", "timer", "clipboard.write"]
```

### js2 文本接口

启用 `js2` 后，零导入模块可以用 `export function terust_v6(event: string): string` 声明 ABI 6 入口。js2 编译后生成的版本化包装函数名为 `__js2b_call_any_terust_v6`。宿主检查该接口依赖的导出函数签名和线性内存。入参是序列化的 `Message<Token>`，缓冲式 SSH 结果另用 `{"Exit":[id,code,stdout,stderr]}` 传递，两个文本字段用 UTF-8 有损解码。需要无损二进制输出时使用 Postcard 插件接口。返回值是序列化的 `Frame`，包含 `requests` 和按路径排序的 `patches`。插件保留状态，自行计算增量。宿主限制输入 JSON 的 UTF-8 大小和输出 UTF-16 缓冲区大小各为 2 MiB，检查所有内存范围，并复用常规补丁和请求校验。这个接口依赖具体的编译器版本。

### ABI 9 原生图表

在 Rust 中用 `export_plugin!(MyPlugin, 9)` 导出，与清单的 `abi = 9` 保持一致。`ui::chart(data, options, select)` 复用 `Plot` 数据和 `Event::Sample`，`ui::sparkline(values, variant, color)` 接收归一化读数。图形、参考线和选点由 GPUI 绘制。见 [TSX 选项和约束](plugin-tsx.md#时序图与终端)。

### ABI 8 声明式终端

在清单中设置 `abi = 8` 和 `permissions = ["terminal.open"]`，用 `export_plugin!(MyPlugin, 8)` 导出插件。若声明了命令范围，在 `[commands]` 下添加相应模板，例如 `click = ["top"]`。原 ABI 7 的 `Request::open_terminal` 已停用，使用该接口的插件需要迁移并重新打包。

在按钮的 `Event::Press` 处理中分配窗口内唯一的 `u64` ID。在 `view` 中把终端作为叶节点放入布局。例如在侧栏右边显示进程监控。

```rust
use terust_plugin_sdk::{host::TerminalOptions, ui::*};

let shell = terminal(
    id,
    TerminalOptions {
        title: "Processes · top".into(),
        command: "top".into(),
    },
    visible,
    Action::Closed(id),
).flex();
stretch_row([sidebar.width(200.), shell])
```

- 每次点击最多新增一个终端，首次显示时 `visible` 必须为 `true`。标题最多 96 字节，可用字母、数字、空格和 `-_.:@/·`。命令沿用 SSH 单行校验。宿主检查 `terminal.open` 和命令模板后直接挂载。
- 保留同一 ID 即可移动组件。设为 `visible = false` 可隐藏并保留会话。挂载期间标题、命令和关闭动作必须保持不变。移除节点会关闭对应通道，再次打开需重新点击。
- 收到 `Message::Input(Action::Closed(id), Event::TerminalClosed(result))` 时从状态中移除该节点。取消或挂载失败返回 `Err(reason)`。正常退出返回 `Ok(())`。命令异常结束时终端保留输出，用户关闭后再通知插件。
- 宿主复用当前 SSH 连接，先申请独立 PTY 再执行命令。按键、输出和尺寸同步由原生终端处理，插件无法读取或注入终端数据。关闭插件、撤销权限或结束原 SSH 会话都会释放终端，命令不会自动重放。

[Docker 的终端布局](../plugins/docker/src/main.tsx)展示了如何用 `VerticalSplit` 和 `TerminalTabs` 组合底部面板、标签切换、收起与关闭。

### ABI 6 扩展

现有 `export_plugin!(Info)` 保留 ABI 5。需要多曲线图、命令复用查询或断线后查看本地快照时，设置 `abi = 6` 并使用 `export_plugin!(MyPlugin, 6)`。可参考 [Monitor 插件](server-monitor.md)。

- `ui::plot(Plot { colors, points, selected }, action)` 接受 1 至 4 条曲线、最多 1024 个样本。每个 Sample 使用严格递增的 u64 ID 和不递减的归一化横坐标。各纵坐标在 0 至 1 之间，缺测传 None，区段起点可设 gap。label 为最多 160 字节的单行悬停文本。GPUI 本地绘图，点击或聚焦图表后按左右方向键发送 `Event::Sample(id)`，该事件不会授予需要按钮点击的权限。
- `Message::Disconnected` 表示当前 SSH 租约已失效。宿主撤销会话访问并取消任务，插件仍可处理本地交互。此后发起 Host 请求会停止该实例。禁用、升级、卸载仍立即关闭访问。ABI 5 保留原有断线提示。

### 快捷入口与命令范围

可在清单末尾增加以下字段。顶栏按 ID 顺序最多显示三个已启用的快捷入口，其他插件仍可从 Plugins 打开。入口名称取自 `name`。图标可以使用控件库中的名字，或用 `path:` 加 36 × 36 坐标系的单色矢量路径，最多 1024 字节。视图调用 `icon("plugin-logo", 24.)` 可复用清单图标。

```toml
toolbar = true
icon = "server"
```

声明了 `ssh.exec`、`ssh.stream` 或 `terminal.open` 的插件需要在 `[commands]` 中声明可执行命令。缺少该表的旧包仍可加载，SSH 执行和终端请求会被拒绝。

```toml
[commands]
reuse = ["hostname", "uname -s"]
click = ["uptime"]
```

- 只允许列出的命令，两个数组合计 1 至 64 条。模板默认按完整文本精确匹配，允许一个 `{hex}` 占位符匹配 1 至 128 位十六进制字符。业务对象校验仍由插件负责。
- `click` 要求在点击事件中直接发出请求，与其他规则重叠时优先。
- `reuse` 允许在打开窗口、定时器和异步回调中直接执行匹配的命令。宿主检查模板，不判断命令是否只读。请将有副作用的操作放入 `click`，按需使用插件自己的业务确认。

[公共协议消息](../crates/plugin-protocol/src/lib.rs)通过 Postcard 交换。每个窗口有独立的 Wasmtime Store、SSH 会话引用、任务表和 UI 快照。宿主串行发送打开、尺寸、交互、主题变更和请求结果。插件的 `update` 可返回一批请求，`view` 返回声明式树。SDK 自动生成增量补丁。即使没有 UI 变化，宿主也会处理请求。

```rust
use terust_plugin_sdk::host::{Op, Request};

// 在 update 中同时请求会话和主题。
let batch = vec![Request::new(1, Op::Session), Request::new(2, Op::Theme)];
```

[Host API](../crates/plugin-protocol/src/host.rs) 的请求 ID 是插件指定的 u64。在同一窗口中，未完成的 ID 必须唯一。每帧最多 16 个请求，每窗口最多 16 个在途请求。重复 ID 或超出上限会停止当前实例。普通错误通过 `Message::Reply(id, Err(reason))` 返回。任务可能乱序完成。用 `Request::cancel(id)` 取消后不会再收到这个任务的回包，可以在同一批次后面复用该 ID。

| 权限 | 调用 | 返回和限制 |
| --- | --- | --- |
| `session` | `Op::Session` | 用户名和端点。无此权限时 Open 的目标字符串为空 |
| `ssh.exec` | `Request::exec(id, command)` | `Reply::Exit` 含退出码、stdout 和 stderr 字节。非零退出码也保留输出 |
| `ssh.exec` | `Op::CanRepeat(command)` | ABI 6。返回 `Reply::Confirmed(bool)`。命令匹配 `reuse` 且不匹配 `click` 时为真，查询不会执行命令 |
| `ssh.stream` | `Request::stream(id, command)` | 依序接收 `Message::Chunk { id, stderr, data }`，最后的 Exit 只提供退出码，输出缓冲为空。自行拼接分块后解码 UTF-8 |
| `terminal.open` | `ui::terminal(id, options, visible, on_close)` | ABI 8，点击后在声明位置挂载原生交互终端 |
| `timer` | `Request::after(id, ms)` | 25 毫秒到 24 小时的一次性定时器。重复任务可在收到 Done 后重排 |
| `theme` | `Op::Theme` | 当前深浅色和后续 `Message::ThemeChanged` |
| `storage` | `Op::Get / Put / Delete` | 每插件 256 个键，键长 1 至 128 字节，单值 64 KiB，总值 1 MiB |
| `clipboard.read` | `Op::ClipboardRead` | 要求点击，最多 256 KiB 文本 |
| `clipboard.write` | `Op::ClipboardWrite` 或 `copy_on_click` | 仅限点击，最多 256 KiB |
| `ui` | `Op::Confirm / Notify` | 点击触发原生确认或提示，每条最多 1024 字节 |
| `log` | `Op::Log` | 写入宿主标准错误，每条最多 1024 字节，避免记录敏感数据 |

SSH 命令限定单行可打印 ASCII，最多 1024 字节。远端 Shell 会解释命令，插件应避免拼接不可信输入。`ssh.exec` 和 `ssh.stream` 每次请求最多 30 秒，标准输出和错误输出合计 256 KiB。流式队列积压超过上限会返回错误。每个窗口同时只允许一个确认请求。任务取消、关闭窗口和禁用插件都会停止接收结果，已经发出的操作仍可能在远端继续。断线重连后必须重开插件。独立终端不受这两个执行限额约束。

[注册表](../crates/plugin-runtime/src/registry.rs)在 Vault 同目录的 `plugins.sqlite3` 中保存外部模块、清单、启用状态和按插件 ID 共享的本地键值。数据不随 Vault 同步，键值不加密，不要保存凭据。插件无法直接读写本机文件、访问 Vault、选择其他 SSH 连接或启动本机进程。

### 单次执行时限

插件初始化和每次处理消息分别限时 1 秒。同步代码、同一轮 Promise 回调和界面编码共用这段时间。等待 SSH 和定时器回包期间不计时。超过时限后，运行时会在下一次 Wasm 中断检查时停止当前插件。耗时任务应分批交还控制权。详见[引擎配置与 Docker、Monitor 回放结果](plugin-runtime-benchmark.md)。

## 回归

```sh
sh scripts/build-plugin-examples.sh
sh scripts/build-release-plugins.sh
TERUST_PLUGIN_SCENARIO="$PWD/plugins/docker/tests/loopback.json" \
    cargo test --locked -p terust --features bundled-plugins --bin terust installed_plugin_on_interactive_ssh -- --ignored
cargo test --locked -p terust-plugin-runtime --lib
bun test ./plugins/docker/tests ./plugins/monitor/tests
```

[桌面测试](../apps/desktop/src/plugins/tests.rs)使用内存注册表和专用回环 SSH 服务。GPUI 的测试平台没有目录选择器，测试从设置页选定目录开始，覆盖离线安装确认、无授权弹窗打开和运行、复制、禁用、卸载、SSH 分流、取消和 Docker 操作。另在 macOS 独立空白资料库中使用系统目录选择器安装了 Docker 包，确认设置页显示版本、权限、启用状态和 SSH 工具栏标记。真实远程服务器仍需单独验收。
