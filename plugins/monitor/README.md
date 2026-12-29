# Monitor

[监控插件](../../docs/server-monitor.md)的 TypeScript 和 TSX 实现。发布包默认提供此插件。使用共享 QuickJS Wasm、[@terust/solid](../../packages/solid/README.md) 与 GPUI。插件使用会话信息、SSH exec、定时器和只读主题权限。1.4.0 用 SolidJS 组件和信号组织视图，沿用原有的采集、历史和主题策略。业务代码没有引入 Rust 或 Node 运行时。

## 使用

开发或卸载后重新安装时，在仓库根目录先执行 `npm ci --prefix packages --ignore-scripts`，再运行 `bun packages/cli/index.ts build plugins/monitor`。在支持 QuickJS 的 Terust 中打开 Settings → Plugins，安装整个 `target/plugins/monitor` 目录。打开 Linux SSH 会话，从插件菜单选择 Monitor。打开后自动执行清单中的采样命令。默认每次完成后等 2 秒，可切换 1、2、5、10 秒。

[采集模块](src/collect.ts)解析 Linux 采样数据。以 PID 和启动时间配对，保留 CPU 前 16 项和其余进程中 RSS 前 8 项。计数器回退和设备变化会产生空值。[状态管理](src/model.ts)负责采样、暂停、取消、历史和断线处理。[TSX 视图](src/main.tsx)提供四类资源的 24 组细分指标、独立核心分页、区间峰值、历史定位、进程过滤与排序、详情、容量和 inode 视图。

### 趋势图

1.4.0 需要支持 ABI 9 和 `titlebar_actions` 的宿主。macOS 按[窗口标题栏协议](../../docs/plugin-tsx.md#窗口标题栏) 在插件名和主机信息右侧显示主题、采样状态、间隔和暂停按钮，四张资源卡占满下方一行。Auto 跟随宿主，点击可在 Dark、Light 和 Auto 之间切换。每次打开都从 Auto 开始。[主题配置](src/design.tsx)沿用 TSX Gallery 的色板。[刻度与热力图](src/chart.ts)由插件用实际样本计算，曲线、柱形、热力图和环图交给 GPUI 绘制。主图按时间定位，资源卡和核心热力图显示截至当前读数的最近连续样本。窄窗口收起侧图，保留主图、核心分页和细分指标。[图表测试](tests/chart.test.ts)覆盖短历史、低负载、缺测、核心编号变化和历史定位。

### 运行限制

- QuickJS 窗口有 8 MiB 线性内存上限。历史最多 901 个点、15 分钟。旧快照用数组压缩挂载表和进程表，连续相同的表共用一份字符串。2,800,000 字节的估算预算至少为图表及刷新预留 1,150,000 字节，按每个 PID 1 KiB、每个挂载点 19 KiB 计算的总和更高时使用该值。进程频繁更替时会提前淘汰最旧的完整快照。宿主通信仍使用 Postcard。
- 1.1.0 在本机用 `target/release/monitor-bench monitor 901 26 1 verify` 回放 26 个进程、每秒一次的合成数据。901 次刷新后，切换至 15 分钟视图之前，实例线性内存为 7.75 MiB，距上限 256 KiB。随后通过 901 点曲线、进程详情和深浅主题往返切换检查。这个数值表示已分配的 Wasm 线性内存，实际可复用的堆空间取决于分配器和垃圾回收。
- 超过 360 个可见采样点时悬停标签只显示时间。选中后在图例读取各系列数值，峰值计算和逐点回看使用全部保留点。
- 1.1.3 在 SSH 回包后一次解析完整快照，首次采样后查询清单是否支持重复执行。文件系统列表复用未变化的行，所有读数随同一帧更新。唯一的定时器用于用户选择的采样间隔。建议搭配启用了 [Epoch 中断](../../docs/plugin-runtime-benchmark.md)的宿主使用，旧宿主的 Fuel 限制可能中断大样本刷新。
- 在根目录运行 `sh plugins/monitor/bench.sh --verify`。1.3.0 用稳定的 26 进程样本保留 901 个点。每秒替换工作进程的回放保留 618 个点，1,200 个进程和 64 个挂载点连续刷新 180 次保留 42 个点。实际长度取决于快照大小。

- SSH 命令与采样限制见[监控说明](../../docs/server-monitor.md)。JS 使用双精度数值，超过安全整数范围的超大计数器可能有精度损失。实测使用合成 Linux 输出和本机回环 SSH。

## 性能对比

### 1.4.0 SolidJS

正式插件使用 [Solid 入口](src/main.tsx)、[响应式状态](src/state.ts)、[图表](src/charts.tsx)和[列表](src/tables.tsx)。资源表的[行缓存](src/widgets.tsx)复用原生元素。插件包内的 plugin.js 为 82,128 字节，包含 Solid 运行库和许可声明。Rust 宿主和 ABI 9 保持不变。

下表为 Solid SDK 0.3.0 的本机 Release 基准单次验证，同期有编译和桌面回环任务，计时包含 QuickJS、Postcard 和宿主补丁应用，不含网络和 GPUI 绘制。线性内存按结束时的 Wasm 分配量统计。两组均通过交互校验，计时只表示本轮开销。

| 样本 | 刷新次数 | 刷新 P50 / P95 | 线性内存 | 基准进程峰值 RSS |
| --- | ---: | ---: | ---: | ---: |
| 26 个稳定进程，1 个挂载点，每秒采样 | 901 | 22.40 / 44.80 ms | 7.00 MiB | 13.38 MiB |
| 1,200 个轮换进程，64 个挂载点，每 2 秒采样 | 180 | 128.56 / 282.66 ms | 7.38 MiB | 14.38 MiB |

第一组保留 901 个历史点，第二组按现有内存策略保留 42 个点。构建插件和基准后可单独复测。

```sh
target/release/monitor-bench monitor 901 26 1 verify
target/release/monitor-bench monitor 180 1200 2 verify 64 churn bounded
```

### 1.1.3 去除分批等待

Apple M4，macOS arm64，同一 Release 宿主，使用 Cranelift Speed 和 1 秒 Epoch 中断。每个场景交替运行两个版本各三轮，取各轮分位数的中位数。进程列表保留 ps 列间空格，每次替换除两个固定进程外的所有进程。普通样本每轮刷新 180 次，大样本每轮 15 次，前 1/3 用于预热。

| 进程 / 挂载点 | 1.1.2 P50 | 1.1.3 P50 | 耗时降低 | 1.1.2 P95 | 1.1.3 P95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 100 / 2 | 53.41 ms | 24.23 ms | 54.6% | 77.17 ms | 42.39 ms |
| 1,200 / 64 | 516.06 ms | 120.35 ms | 76.7% | 555.05 ms | 142.23 ms |

[原始数据](bench/refresh.jsonl)的 `with_wait_us` 计到最后一行挂载数据更新完毕。对照回放实际等待了旧版请求的每个 25 ms 定时器，排除正常采样间隔、SSH 和 GPUI 绘制。新版回放直接检查下一次请求是否为正常采样定时器。大样本每次刷新中最长一次插件调用的中位耗时从 27.26 ms 增至 120.04 ms，15 次刷新后的 Wasm 线性内存从 6.31 MiB 增至 7.00 MiB。

### 历史基准

下表保留已移除的 Rust 版本及引入统一主题前的 TSX 版本的历史基准，当前脚本仅测试 TSX 版，1.1.0 的大样本回放见上方运行限制。

Apple M4，macOS arm64，Release 版独立 [Wasmtime 基准程序](bench/src/main.rs)。[原始数据](bench/results.jsonl)包含三轮交替运行的 12 个独立进程。表中各项取三轮对应统计值的中位数。计时包含调用、Postcard 编解码、客体逻辑、补丁校验和宿主树更新，不含 GPUI 绘制、文件读取、用户确认、真实 SSH 和定时器等待。短任务对系统负载敏感。

| 100 个进程，180 次刷新 | Rust Wasm | TSX 共享 QuickJS Wasm |
| --- | ---: | ---: |
| 插件入口文件 | 380,939 B | 36,398 B |
| 进程内首次加载至 Open 返回 | 444.16 ms | 18.70 ms |
| 模块已缓存，重开窗口 P50 | 0.043 ms | 15.30 ms |
| 首次采样处理，含复用权限回包 | 1.03 ms | 32.23 ms |
| 刷新 P50 | 0.86 ms | 22.21 ms |
| 刷新 P95 | 1.06 ms | 32.43 ms |
| 单次刷新返回字节 P50 | 6,617 B | 5,239 B |
| 打开时线性内存 | 1.13 MiB | 1.63 MiB |
| 180 次刷新后线性内存 | 2.63 MiB | 4.38 MiB |
| 独立基准进程峰值 RSS | 57.78 MiB | 14.06 MiB |

首次加载时 Rust 需要 Wasmtime 编译模块，QuickJS 引擎随宿主预编译，插件包未计入引擎。缓存后两端都复用已编译的 Wasm 模块，每轮新建 25 个窗口实例测量重开延迟。TSX 每次仍需初始化 JS 上下文和执行脚本。线性内存包含分配器预留空间。峰值 RSS 包含宿主、编译临时分配和共享代码，不能当作单个插件窗口的常驻增量。

| 1,200 个进程，30 次刷新 | Rust Wasm | TSX 共享 QuickJS Wasm |
| --- | ---: | ---: |
| 刷新处理 P50 | 2.41 ms | 44.73 ms |
| 刷新处理 P95 | 3.57 ms | 61.81 ms |
| 额外请求的定时等待 | 0 ms | 100 ms |
| 30 次刷新后线性内存 | 2.81 MiB | 5.13 MiB |

每次刷新从定时器回包到下一轮采样计时器请求，固定数据由 TSX 回环用例扩展进程和递增计数器生成。前 1/3 轮次预热，后 2/3 统计。每轮远端 uptime 前进 2 秒，图表默认 5 分钟。压力测试的回放长度较短，适用于比较同一行中的两种实现。额外定时等待按请求值统计，基准会立即回复，无实际睡眠。

## 复测

从仓库根目录执行，需要 Node.js 20.19+、npm、Bun、Rust wasm32-unknown-unknown 目标和 Zig。先执行 `npm ci --prefix packages --ignore-scripts` 安装构建依赖。Rust 基准只用于测量，无需随插件安装。

```sh
sh plugins/monitor/bench.sh
sh plugins/monitor/bench.sh --verify
bun test ./plugins/monitor/tests/collect.test.ts ./plugins/monitor/tests/chart.test.ts ./packages/tests/sdk.test.ts
TERUST_PLUGIN_SCENARIO="$PWD/plugins/monitor/tests/loopback.json" \
    cargo test --locked -p terust --features quickjs --bin terust installed_plugin_on_interactive_ssh -- --ignored
```

`--verify` 以 1 秒间隔回放两个进程的样本，并对 TSX 版追加 26 个进程的场景。检查 901 个点、三曲线在 5 分钟和 15 分钟间切换、峰值、进程详情、退出和断线操作。基准输出中 `*_us` 为微秒，`linear_*` 为字节，数组依次为 P50、P95。
