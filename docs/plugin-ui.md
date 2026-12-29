# 声明式 UI 组件展示中心

[同一套视图和事件处理](../plugins/ui-gallery/src/lib.rs)可作为原生 Rust 代码运行，也可编译为 WebAssembly。两个入口共用 [GPUI 渲染器](../apps/desktop/src/plugins/native.rs)。展示中心使用内存样本，不打开 Vault、不连接 SSH、不执行 Docker 命令。退出后清空表单数据和列宽。

## 试用

在仓库根目录运行原生版本。

```sh
cargo run --locked -p terust --example ui_gallery
```

运行 Wasmtime 版本前需安装 Rust 目标 `wasm32-unknown-unknown`。桌面示例借用已有的 `plugins` 特性来编译 Wasmtime 依赖。左下角标注当前运行方式和 ABI 版本。

```sh
cargo build --locked -p terust-ui-gallery --target wasm32-unknown-unknown --release
cargo run --locked -p terust --features plugins --example ui_gallery -- --wasm
```

macOS 运行 `sh scripts/build-ui-gallery.sh` 生成 `target/TerustGallery.app`。该应用默认加载包内模块。重新打包时可用 `TERUST_BUNDLE_DIR=target/gallery-next` 指定其他输出目录。应用使用本地临时签名。

| 页面 | 试用路径 | 状态由谁维护 |
| --- | --- | --- |
| Form controls | 输入显示名、数字端口和多行备注，选择地区，切换开关、复选框、认证方式，点 Validate 检查输入 | 插件保存表单，GPUI 维护光标、输入法和下拉菜单 |
| Data table | 在 240 条示例记录中搜索，切换 Running，点 Name 反向排序，拖动表头分隔线，滚动并翻页 | 插件控制查询、选中和分页，GPUI 维护列宽与滚动 |
| Split view | 展开文件树，切换内存文件，拖动分隔条 | 插件维护展开和选中，GPUI 限制分栏宽度 |
| Feedback | 试用菜单、右键菜单、提示浮层、加载动画、进度条和重置确认。Esc 优先关闭打开的菜单 | GPUI 处理菜单定位与动画。插件维护通知和确认状态 |

## 插件开发

[组件库](../crates/plugin-sdk/src/components.rs)提供 DARK 与 LIGHT 两套语义色板。表单、按钮、标签页、侧栏、卡片、树节点、确认框等可组合成普通节点。ABI 5 的独立示例宿主读取 `Plugin::light` 提示切换 GPUI 输入框主题。通过 [Plugins](plugin-host.md) 安装后，插件可以切换自身色板，原生输入框沿用桌面主题。Docker 继续使用原有的深色外观与宿主确认流程。

下面的片段使用展示中心的 Action 和状态字段。

```rust
use terust_plugin_sdk::{components::*, ui::*};

let t = if self.light { LIGHT } else { DARK };
let form = t.card([
    t.field("port", &self.port, "22", FieldMode::Digits, Action::Port),
    t.switch("Reconnect automatically", self.auto, Action::Auto),
    t.select("region", REGIONS[self.region], [
        ("US East", Action::Region(0)),
        ("Europe West", Action::Region(1)),
        ("Asia Pacific", Action::Region(2)),
    ]),
]);
```

- 输入框通过 `Event::Change` 提交编辑，单行回车触发 `Event::Submit`，多行回车插入换行。Digits 仅接受十进制数字，业务范围由插件校验。
- 选择稳定的控件 ID，使用最多 64 个 ASCII 字母、数字或连字符。列表行另用 `.key()` 标记业务身份。表格列宽按表格 ID 和列序号保存。
- `TableLayout::line` 对齐单元格。`resizable_table` 预留第一个弹性列，右侧定宽列可从左边缘拖动。普通 `table` 使用声明的宽度。排序、查询、分页由插件响应动作。示例每页 100 行，Docker 维持每页 32 行。
- `virtual_list` 要求固定行高。GPUI 根据可见范围创建行元素。Wasm 仍需声明当前页节点，仍受每帧 2 MiB、4096 个节点和最大深度 28 的限制。大数据集应配合分页和 [组件缓存](plugin-tsx.md)。
- `popup` 的两个子节点分别是触发器与内容。普通菜单从触发器左下角展开，右键菜单跟随点击位置。选项绑定业务动作，打开与关闭菜单不发送业务请求。
- `stack` 叠放视图，确认层由插件控制。敏感操作仍需宿主独立授权，插件声明的确认框不能替代 SSH 宿主确认。

## 回归验证

```sh
cargo build --locked -p terust-ui-gallery --target wasm32-unknown-unknown --release
sh scripts/build-release-plugins.sh
cargo test --locked -p terust --features plugins --example ui_gallery -- --include-ignored
cargo test --locked -p terust-plugin-runtime --lib -- --include-ignored
TERUST_PLUGIN_SCENARIO="$PWD/plugins/docker/tests/loopback.json" \
    cargo test --locked -p terust --features bundled-plugins --bin terust installed_plugin_on_interactive_ssh -- --ignored
```

[展示中心测试](../apps/desktop/examples/ui_gallery/tests.rs)覆盖原生和 Wasm 交互、输入限制、换行、菜单、重置、排序、列宽同步、分页和可见行渲染。[运行时测试](../crates/plugin-runtime/src/tests.rs)覆盖非法尺寸、控件结构和输入内容。Docker 使用本地回环 SSH 服务器合成响应。

macOS 上用后台 Computer Use 检查了 Wasm 展示中心的深浅主题、输入框、菜单定位、表格、反馈页与文件树。拖动文件树分栏后，两侧内容随分隔条重新布局。参照 macOS Termius 10.4.1 的设置、外观和主机列表记录。组件展示中心属于 Terust 开发示例，原版同场景待对照。
