# Docker

[Docker 插件](../../docs/docker-plugin.md)的 TypeScript 和 TSX 实现，1.4.0 使用 [Solid SDK](../../packages/solid/README.md)、共享 QuickJS Wasm 和 GPUI。发布包默认提供此插件。插件复用当前 SSH 连接，使用只读 `theme` 权限以跟随 Terust 的深浅色。

## 使用

打开 **Settings → Plugins** 可管理预装插件。开发或卸载后重新安装时，先运行 `npm ci --prefix packages --ignore-scripts`，再运行 `bun packages/cli/index.ts build plugins/docker`，在 **Install or upgrade…** 中选择整个 `target/plugins/docker` 目录。打开 SSH 会话后，在插件菜单选择 **Docker**。检查窗口中的 SSH 目标，确认远端 Docker CLI 使用的上下文。

- 首次读取默认 Docker 套接字遇到访问拒绝时，插件自动尝试 [免密 sudo](../../docs/docker-plugin.md#需要免密-sudo-的主机)。状态栏显示 **SSH · sudo** 表示本窗口已切换，后续操作沿用此方式。
- Containers 支持搜索、筛选、按名称排序和翻页，每页 32 项。刷新会采集一次运行中容器的 CPU 和内存，Sample 追加一个点，每条曲线最多保留 60 个点。Images、Volumes 和 Networks 只读。
- 查看 Logs 或 Inspect，或对相应状态的容器执行 Start、Stop 和 Restart。Inspect 使用 JsonViewer 查看指定元数据，可以展开嵌套字段、搜索键和值。启停命令点击后立即执行。
- 对运行中的容器使用 Terminal 或 Bash，在窗口底部打开交互终端。可以切换标签、拖动分隔条、折叠和关闭。SSH 会话结束后需从新会话重新打开插件。

## 实现与验证

[界面](src/main.tsx)负责布局和终端挂载。[状态管理](src/manager.ts)负责请求、取消、列表选择和标签生命周期。[Docker 数据处理](src/docker.ts)从[清单](plugin.toml)取得命令模板，只用完整的 64 位十六进制容器 ID 替换占位符。列表和统计按 SSH 数据块解析，命令成功后发布完整结果。日志分块显示。列表等非交互命令仍受宿主单次 256 KiB 和 30 秒限制。

在仓库根目录构建插件后，运行以下测试。桌面测试使用本机回环 SSH 和模拟 Docker CLI 输出，无需 Docker 守护进程。

```sh
bun test ./plugins/docker/tests/manager.test.ts
for scenario in loopback resources sudo; do
  TERUST_PLUGIN_SCENARIO="$PWD/plugins/docker/tests/$scenario.json" \
    cargo test --locked -p terust --features quickjs --bin terust \
    installed_plugin_on_interactive_ssh -- --ignored --nocapture || exit 1
done
```

[终端场景](tests/loopback.json)覆盖直接打开、双标签、终端输入和缩放、日志与停止操作。[资源场景](tests/resources.json)覆盖 35 个容器的翻页、追加采样、Inspect、三个只读资源页和断线。[sudo 场景](tests/sudo.json)覆盖默认套接字拒绝访问、自动重试、采样、终端、日志、停止和刷新。另用 100 和 500 个运行中容器的合成数据验证了首次加载、采样、100 行日志和翻页。真实远端 Docker 环境待验收。
