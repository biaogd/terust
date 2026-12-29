# Docker 与 Monitor 的 Wasmtime 执行配置对比

Apple M4，macOS arm64，Wasmtime 52.0.1，Release 基准程序。使用同一份 QuickJS Wasm、Docker 1.3.0 和 Monitor 1.1.2。各配置使用自己的预编译 QuickJS 模块。普通 Wasm 的即时编译耗时不在本次测试范围内。

| 配置 | Cranelift | 中断条件 | QuickJS 预编译产物 |
| --- | --- | --- | ---: |
| old | None | 每次 2 亿 Fuel | 2,691,952 B |
| speed | Speed | 每次 2 亿 Fuel | 2,478,944 B |
| new | Speed | Epoch，单次 1 秒 | 2,298,672 B |

## 结果

每个插件轮换三种配置的执行顺序，三轮共 18 个独立进程。[原始数据](../plugins/monitor/bench/epoch.jsonl)记录每轮结果。下表对各轮分位数取中位数，最后一列为新版相对旧版的耗时降幅。

| 操作 | old | speed | new | 降幅 |
| --- | ---: | ---: | ---: | ---: |
| Docker 重开 P50 | 16.97 ms | 18.16 ms | 15.98 ms | 5.8% |
| Docker 刷新 P50 | 60.54 ms | 62.88 ms | 54.56 ms | 9.9% |
| Docker 刷新 P95 | 95.73 ms | 86.97 ms | 76.65 ms | 19.9% |
| Monitor 重开 P50 | 18.13 ms | 16.60 ms | 13.38 ms | 26.2% |
| Monitor 刷新 P50 | 31.50 ms | 27.91 ms | 24.88 ms | 21.0% |
| Monitor 刷新 P95 | 51.49 ms | 49.95 ms | 42.72 ms | 17.0% |

两个插件的刷新 P50 在三轮中均低于对应的旧版。单独开启 Speed 后，Docker 的刷新 P50 有升有降。冷启动每个进程只有一次观测，Docker 新版从 15.1 到 109.6 ms，受系统调度影响较大。重开使用已缓存模块，每轮测量 25 次创建实例至 Open 返回。

Docker、Monitor 刷新结束后的 Wasm 线性内存分别为 4.69 和 5.00 MiB，三种配置一致。独立进程峰值 RSS 的中位数分别从 14.20 降到 13.44 MiB、从 14.86 降到 14.09 MiB，包含基准程序和引擎。预编译产物缩小约 384 KiB，应用安装包大小需单独测量。

## 复测

在仓库根目录执行 `sh plugins/monitor/bench.sh --plugins` 可回放当前配置。对照测试分别在变更前、只修改 Cranelift 优化级别后、启用 Epoch 并移除 Fuel 后构建同一套基准程序。

- [Docker](../plugins/monitor/bench/src/docker.rs) 模拟 100 个运行中的容器，点击刷新 90 次。每次按 4 KiB 分块送入容器列表和资源统计，交替更新 CPU 读数，并检查当前容器与显示值。
- [Monitor](../plugins/monitor/bench/src/main.rs) 模拟 100 个进程、两个挂载点和 2 秒采样周期，每次替换 98 个进程。连续刷新 180 次并检查图表、历史、主题与断线操作。三个版本都保留了插件自己的分批逻辑和 25 ms 定时器。
- 刷新统计排除前 1/3 次预热，覆盖客体执行、消息编解码、补丁校验与宿主树更新。排除 SSH、远端命令、定时等待、真实 GPUI 绘制和用户操作时间。数值代表本机处理耗时，实际界面延迟还取决于这些外部因素。
