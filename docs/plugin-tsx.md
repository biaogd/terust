# 用 TSX 开发 Terust 插件

[TSX Gallery](../plugins/tsx-gallery/src/main.tsx) 用一个服务运维示例展示 TSX 组件的组合方式。图表、任务和日志均使用示例数据。**Inspect OS** 和 **Terminal** 分别在当前 SSH 会话上执行 `uname -s` 和打开 `/bin/sh`。

| 页面 | 操作 |
| --- | --- |
| [Overview](../plugins/tsx-gallery/src/overview.tsx) | 切换 15 分钟、30 分钟或 1 小时窗口。点击 CPU 与内存曲线，右侧读数和趋势同步回看。可筛选服务，打开 **Service details** 并在 JSON 树中搜索 `Worker`。 |
| [Insights](../plugins/tsx-gallery/src/dashboard.tsx) | 在 168 个小时和 7 天的堆叠柱之间切换。点柱子、星期或热力图行，查看当天的请求构成和高峰时段。清除选择后恢复整周统计。 |
| Data | 按日期、状态筛选任务，点击表头排序，跨页勾选，点击行查看详情。右侧圆环统计当天全部任务，下方按时间排列每次执行的状态。 |
| Controls | 每次打开默认预览深色，在 **Appearance** 可切换浅色或 **Follow host**。试用输入校验和重置，确认后笔记写入插件存储。其他示例设置只在当前窗口有效。 |
| [Lists](../plugins/tsx-gallery/src/explorer.tsx) | 选择服务查看对应指标和分页日志。宽窗口的热力图每行代表一个副本，窄窗口自动上下分栏。 |

总览顶部的渐变波纹是装饰图形。[Ribbon](../plugins/tsx-gallery/src/workspace.tsx) 用 `Stack` 叠放 30 条 `Sparkline`，按主题插值着色，并通过 `createMemo` 复用节点。可读数的资源历史图单独使用 `TimeSeriesChart`。两者都由宿主的公共组件绘制。

## 用 npm 独立开发

安装 Node.js 20.19+ 和 npm。使用支持 QuickJS 和 ABI 9 的 Terust。开发插件只需要以下两个同版本的 npm 安装包，无需下载 Terust 仓库或安装 Rust、Zig、Bun。

### 用 SolidJS 开发

把 `@terust/cli` 和 `@terust/solid` 放在同一目录，执行以下命令。

```sh
npm exec --yes --package=./terust-cli-0.3.0.tgz -- terust init counter --local .
cd counter
npm install
npm run build
```

CLI 将两个包复制进项目的 `vendor/`，并生成相对路径依赖。npm 仍需从配置的 registry 获取 TypeScript、SolidJS 和构建依赖。拿到带 vendor 的示例项目后，解压并在项目目录运行 `npm install` 和 `npm run build` 即可。当前版本未发布到公共 npm。若你的 registry 已有这两个包，可用 `npx @terust/cli@0.3.0 init counter`。

在 **Settings → Plugins → Install or upgrade…** 中选择整个 `dist/` 目录。连接 SSH 后从工具栏打开插件。更新已安装的副本时提高 plugin.toml 的版本号，再选择构建目录。

[Solid 模板](../packages/cli/template/main.tsx)使用 ABI 9。保留项目 tsconfig.json 中的 `"jsx": "preserve"` 和 `"jsxImportSource": "@terust/solid"`。CLI 在 build 和 dev 时使用 Solid Universal Renderer 编译 TSX，并把依赖打进单个 plugin.js。开发时运行 `npm run dev`。

从 `solid-js` 导入 `createSignal`、`createMemo`、`For` 和 `Show`，从 [@terust/solid](../packages/solid/README.md) 导入 `render`、原生 UI 组件、`createForm` 和 `createJsonViewer`。在 JSX 表达式内读取信号和 props。同一个包导出 `host` 以及生命周期函数。不支持 HTML、CSS、浏览器 DOM 或 Node.js 运行时 API。

[Monitor](../plugins/monitor/src/main.tsx)展示如何用 Solid 组织实际窗口。布局和文本节点直接写入增量补丁，组合组件只比较各自的原生子树。[图表](../plugins/monitor/src/charts.tsx)仍由 GPUI 绘制。[列表](../plugins/monitor/src/widgets.tsx)用 `nativeElement` 缓存密集行的不可变样式和内容。普通插件直接写组件即可。

## 在 Terust 仓库中构建示例

正式包预装 Docker 和 Monitor，Gallery 保留为开发示例。发布脚本运行 `sh scripts/build-release-plugins.sh` 后用 `--features bundled-plugins` 编译宿主。在 macOS 手动执行 `sh scripts/build-app.sh --release` 会自动完成这两步。普通 Cargo 开发构建可按需选择特性。

仓库内的 Bun 构建使用[本地源码映射](../packages/tsconfig.json)。以下命令在仓库根目录运行。首次构建 Solid 项目前执行 `npm ci --prefix packages --ignore-scripts`。

```sh
bun packages/cli/index.ts build plugins/tsx-gallery
```

在启用了 QuickJS 的 Terust 里，打开 **Settings → Plugins → Install or upgrade…**，选择整个 `target/plugins/tsx-gallery` 目录。安装不需要连接服务器。打开 SSH 会话后，从工具栏或 Plugins 菜单进入 TSX Gallery。更新插件需要提高版本号。

自己构建 macOS 宿主时，先安装 Zig 和 Rust 的 `wasm32-unknown-unknown` 目标，再运行下方命令。打包脚本要求输出位置不存在同名应用。

```sh
TERUST_QUICKJS=1 TERUST_BUNDLE_DIR=target/TsxSDK sh scripts/build-app.sh
```

## 写一个插件

在独立项目中编辑 CLI 生成的 `plugin.toml`。

```toml
id = "counter"
name = "Counter"
version = "0.1.0"
abi = 9
runtime = "javascript"
permissions = []
toolbar = true
```

在 `src/main.tsx` 中调用一次 `render`。打开窗口时初始化一次，返回一个根组件。

```tsx
import { createSignal } from "solid-js"
import { render, Column, Text, Button } from "@terust/solid"

render(() => {
  const [count, setCount] = createSignal(0)
  return (
    <Column padding={20} gap={12}>
      <Text>点击次数 {count()}</Text>
      <Button onClick={() => setCount(x => x + 1)}>加一</Button>
    </Column>
  )
})
```

执行 `npm run build` 检查类型并打包。构建会生成 `plugin.toml` 和一个不超过 1 MiB 的 UTF-8 `plugin.js`。仅检查类型可运行 `npm run check`。

可以在插件目录安装纯 JS 依赖。依赖也要能在 QuickJS 中运行。宿主不提供 Node、Bun、DOM、系统时间、文件、网络、动态加载的外部模块或原生扩展。需要多个资源文件的包必须在构建时内联资源。CLI 会拒绝多文件输出。插件安装时检查清单和语法，运行时错误在打开插件后报告。

## 状态、事件和组件

- 从 `solid-js` 导入 `createSignal`、`createMemo` 和 `createEffect`。`const [value, setValue] = createSignal(0)` 创建一对读取和写入函数。用 `value()` 读取，`setValue(n => n + 1)` 更新。数组和对象使用新引用。组件函数通常只执行一次，在 JSX 表达式或响应式函数中读取会变化的属性。
- 在初始化函数里注册 `onMount`、`onEscape`、`onDisconnect`。`solid-js` 的 `onCleanup` 用于组件销毁或计算重跑时清理资源。SSH 断开时使用 `@terust/solid` 的 `onDisconnect`。关闭窗口或撤销授权时宿主直接回收实例和任务，不能依赖 JS 回调做最后一次保存。
- `ctx.target` 需要 session 权限。通过 `ctx.size()`、`ctx.connected()` 和 `ctx.dark()` 读取窗口状态。在清单中声明 `theme` 权限后，用 `onMount(ctx.syncTheme)` 读取宿主主题。后续变化由 SDK 自动处理。
- 动态列表使用 Solid 的 `For` 按对象身份保留节点。表格用稳定且唯一的 `rowKey`，仪表盘跨列布局使用 `key`。输入框、分栏、滚动区使用稳定的字符串 `id`，限 1 到 64 个 ASCII 字母、数字或短横线。JS 的整数 ID 需在安全整数范围内。
- 常用布局属性包括 `flex`、`width`、`height`、`padding={[水平, 垂直]}`、`gap`。颜色属性用数值 RGB。底层 `style.background` 可指定 RGBA。按钮、右键和输入分别使用 `onClick`、`onContextMenu`、`onChange` 和 `onSubmit`。

组件可从 `@terust/solid` 导入。完整属性定义见[基础控件](../packages/ui/primitives.ts)、[组合控件](../packages/ui/components.tsx)和[公共样式](../packages/ui/jsx-runtime.ts)。

| 用途 | 组件 |
| --- | --- |
| 布局 | WindowFrame、Row、StretchRow、Column、Spacer、Grid、Stack、ScrollView、ScrollRow、SplitPane、VerticalSplit、Dashboard、Responsive、ResponsiveSplit、Constraints、Card、Divider |
| 内容 | Text、Caption、Icon、Badge、Tooltip、Metric、AreaChart、Sparkline、Plot、TimeSeriesChart、DonutChart、Gauge、Heatmap、StackedChart、Progress、Spinner、Loading |
| 表单 | Form、Button、Input、TextArea、NumberInput、CodeEditor、Search、Field、Checkbox、Radio、Switch、Select、MultiSelect、DatePicker |
| 导航 | SidebarItem、TreeItem、TreeView、Tabs、Breadcrumbs、Pagination、Popup、Menu、DropdownMenu、CommandBar |
| 数据与终端 | VirtualList、Table、TableCell、DataTable、PropertyList、PropertyPanel、JsonViewer、LogViewer、Terminal、TerminalTabs |
| 反馈 | EmptyState、Toast、Drawer、Dialog、Confirm |

`CodeEditor` 使用等宽多行输入。`Plot` 直接接收归一化到 0 至 1 的坐标，支持最多 4 个系列和 1024 个采样点。Terminal 作为叶节点放置，首次显示需在用户点击后挂载，声明 `terminal.open` 和匹配的命令模板。保持数字 ID、命令和标题不变。隐藏保留会话，移除即关闭。终端字节流由宿主直接处理。

## 窗口标题栏

在支持此功能的 Terust 中，将 `titlebar_actions = true` 写入 `plugin.toml` 顶层，并以 [WindowFrame](../packages/ui/layout.tsx) 为根组件。旧版宿主会拒绝未知的清单字段。此选项与 SSH 工具栏快捷入口 `toolbar` 相互独立。

macOS 将 `actions` 放在标题栏右侧，宿主负责左侧的窗口按钮、插件名、SSH 目标和拖动区域。其他平台保留系统标题栏，将操作区放在内容顶部。使用弹性布局时让正文占满剩余空间即可。需要计算图表高度时，从 `ctx.size().height` 扣除 `TITLEBAR_HEIGHT` 一次。

```tsx
import { createSignal } from "solid-js"
import { render, WindowFrame, Column, Button, Text } from "@terust/solid"

render(() => {
  const [expanded, setExpanded] = createSignal(false)
  return (
    <WindowFrame actions={
      <Button onClick={() => setExpanded(!expanded())}>{expanded() ? "Collapse" : "Expand"}</Button>
    }>
      <Column flex><Text>{expanded() ? "Details" : "Summary"}</Text></Column>
    </WindowFrame>
  )
})
```

## 表单与校验

[DropdownMenu、MultiSelect、DatePicker](../packages/ui/pickers.tsx) 使用相同的弹层和按钮尺寸。下拉项用唯一的 `value` 标识，可设置 `disabled`。普通菜单选中即收起，多选与翻月时保持打开，点击外部或按 Esc 关闭。日期采用公历，周一开始，`min` 和 `max` 均包含边界。月份与日期由插件控制，不依赖客户端时区。

```tsx
import { createSignal } from "solid-js"
const [month, setMonth] = createSignal("2024-02")
const [date, setDate] = createSignal("2024-02-28")
const [tags, setTags] = createSignal<string[]>([])
return () => <Row gap={getTheme().spacing.sm}>
  <DatePicker id="date" month={month()} onMonthChange={setMonth}
    value={date()} onChange={setDate} min="2024-01-01" max="2024-12-31" />
  <MultiSelect id="tags" value={tags()} onChange={setTags}
    items={[{ value: "web", label: "Web" }, { value: "jobs", label: "Jobs" }]} />
</Row>
```

在初始化时调用一次 [createForm](../packages/ui/form.tsx)。字符串字段通过 `form.input(name, id?)` 绑定输入和回车提交，数字和布尔字段用 `form.set` 更新。可用 `form.dirty()` 判断是否有修改。首次提交时校验，之后编辑会重新校验。异步提交期间禁用提交和重置按钮，异常显示在操作区上方。`form.reset()` 恢复默认值，`form.reset(next)` 以新值作为后续重置基准。

```tsx
import { render, createForm, Form, Field, Input, host } from "@terust/solid"

// plugin.toml 中声明 storage 权限
render(() => {
  const form = createForm({
    initial: { name: "" },
    validate: v => ({ name: v.name.trim() ? undefined : "请输入名称" }),
    onSubmit: async v => {
      await host.storage.put("name", v.name)
      if (form.values() === v) form.reset(v)
    }
  })
  return (
    <Form form={form} submitLabel="保存" resetLabel="重置">
      <Field label="名称" error={form.errors().name}>
        <Input {...form.input("name")} />
      </Field>
    </Form>
  )
})
```

## 仪表盘、抽屉与 JSON

- [Responsive](../packages/ui/layout.tsx) 按可用宽度只执行当前分支的 `compact`、`regular` 或 `wide` 回调。省略 `wide` 时复用 `regular`。默认小于 640 为紧凑，1000 起为宽屏。跨布局保留的状态应放在回调外。
- `ResponsiveSplit` 接收两个子节点和实际可用的 `width`，常规窗口左右分栏，窄窗口上下分栏。两个方向分别记录原生拖动位置，`id` 最长 62 字符。`initial/min/max` 控制左栏，`top/minTop/minBottom` 控制上下分栏。
- `Constraints` 在 GPUI 列布局上应用 `minWidth/maxWidth/minHeight/maxHeight`，超出范围会裁剪。需要滚动的内容应放进 `ScrollView`。

[Dashboard](../packages/ui/layout.tsx) 按可用宽度、列间距和最小列宽计算列数。传入扣除边距与侧栏后的宽度，通过 `spans` 按子项的 `key` 设置跨列数。窄窗口会收缩跨列数，可选 `rowHeight` 统一行高。Drawer 的子元素始终挂载。点击遮罩或关闭按钮调用 `onClose`，插件可以用 `onEscape` 控制多层弹窗的关闭顺序。

```tsx
import { createSignal } from "solid-js"
import { render, onMount, onEscape, Drawer, Dashboard, Button,
  Card, Column, JsonViewer, createJsonViewer, configureTheme } from "@terust/solid"

// plugin.toml 中声明 theme 权限
render(ctx => {
  configureTheme({ dark: { accent: 0x57dec0 }, light: { accent: 0x007a67 }, radius: { lg: 12 } })
  onMount(ctx.syncTheme)
  const [open, setOpen] = createSignal(false)
  const close = () => setOpen(false)
  onEscape(close)
  const tree = createJsonViewer({ expandDepth: 1, pageSize: 24 })
  const data = { service: { name: "api", replicas: 3 } }
  return (
    <Drawer id="details" open={open()} title="服务详情" side="right" onClose={close}
      panel={<Column height={320}><JsonViewer id="service" state={tree} value={data} /></Column>}>
      <Dashboard width={ctx.size().width} minColumnWidth={180} maxColumns={3} spans={{ service: 2 }}>
        <Card key="service"><Button onClick={() => setOpen(true)}>查看服务</Button></Card>
        <Card key="count">3 个实例</Card>
      </Dashboard>
    </Drawer>
  )
})
```

[JsonViewer](../packages/ui/json-viewer.tsx) 接收已解析的值。搜索会进入折叠分支，按键名或标量值匹配并显示 JSON Pointer 路径。默认每页 32 行，最多 64 行。单次遍历最多 1024 个节点，深度上限为 32，超限会显示提示。长字符串仅显示预览。默认搜索框使用 `id + "-filter"`，因此 id 最长 57 字符。切换数据对象时可调用 `tree.reset()` 清除搜索、页码与展开状态。

## 统一主题

[主题](../packages/ui/theme.ts) 在插件窗口内共享。默认 `system` 模式在收到初始主题前使用深色。调用 `setThemeMode("light")` 或 `setThemeMode("dark")` 固定配色，`setThemeMode("system")` 恢复跟随宿主。手动设置仅在当前实例有效。`ctx.setDark` 与原有的 `setPalette` 仍可用。

- 在渲染函数或 `createMemo` 内读取 `ctx.theme()`、`getTheme()` 或 `palette.accent`，主题变化会使读取它的缓存失效。在模块顶层保存具体颜色值会固定该值。
- `configureTheme` 按深浅模式分别覆盖颜色、`spacing`、`radius`、`font`、`controlHeight`、`row` 和 `breakpoint`。每次调用都从默认值重新合并，传入 `{}` 恢复默认配置。`overlay` 使用 RGBA，其他颜色用 RGB。
- `sm/md/lg` 默认控件高度为 28/33/40，列表行高为 28/36/44。按钮、标签页和选择器使用 `scale`，数据表使用 `density`。自定义行可以展开 `controlStyle("md", "selected")`，状态支持 `default`、`selected` 和 `disabled`。自定义控件禁用时还需移除回调。
- 主题作用于插件声明的界面。窗口外框和嵌入终端的配色由宿主管理。

## 搜索、排序和分页

- `DataTable` 传入 `selected={keys()}` 和 `onSelectionChange={setKeys}` 即显示复选列，其中 `const [keys, setKeys] = createSignal(new Set<Key>())`。表头只切换筛选和排序后的当前页，其他页的选择保留。点击行可独立打开详情。`striped` 开启交替底色。
- [TreeView](../packages/ui/explorer.tsx) 用全树唯一的 `id` 标识节点。传入 `expanded`、`onExpand` 管理展开集合，`selected`、`onSelect` 管理叶节点选择。`query` 自动显示匹配路径，清空后恢复原展开状态。虚拟列表需要有可用高度的父级。
- `PropertyPanel` 接受 `sections={[{ id, title, items }]}`，其中 `items` 沿用 `PropertyList` 的属性格式。使用 `collapsed` 和 `onCollapse` 折叠分组。

用 `CommandBar` 放置标题、搜索框和操作按钮。`Search.width` 设置整个搜索框的宽度，输入区自动占满图标旁的剩余空间。下面的示例通过信号保存筛选条件、排序和页码，筛选和排序时回到第一页。

```tsx
import { createSignal } from "solid-js"
import { render, Column, CommandBar, DataTable, type TableSort } from "@terust/solid"

render(ctx => {
  const rows = [{ name: "api", cpu: 17 }, { name: "worker", cpu: 9 }]
  const [query, setQuery] = createSignal(""), [offset, setOffset] = createSignal(0)
  const [sort, setSort] = createSignal<TableSort>({ column: "cpu", descending: true })
  return (
    <Column flex>
      <CommandBar title="Services" search={{
        id: "search", value: query(),
        onChange: q => { setQuery(q); setOffset(0) }
      }} />
      <DataTable id="services" width={ctx.size().width} rows={rows}
        rowKey={r => r.name} query={query()} searchText={r => r.name}
        sort={sort()} onSort={s => { setSort(s); setOffset(0) }}
        pagination={{ offset: offset(), pageSize: 32, onChange: setOffset }}
        columns={[
          { id: "name", title: "Name", sortBy: r => r.name, cell: r => r.name },
          { id: "cpu", title: "CPU", width: 100, sortBy: r => r.cpu,
            defaultDescending: true, cell: r => r.cpu + "%" }
        ]} />
    </Column>
  )
})
```

- [DataTable](../packages/ui/data-table.tsx) 的 `width` 传入所在区域的可用宽度。列可用 `width` 固定宽度，用 `grow` 按权重平分剩余空间，用 `hideBelow` 在窄窗口隐藏次要列。单元格可返回字符串、数字或元素。需要手动拖动列宽时使用原有的 `Table`。
- 提供稳定唯一的 `rowKey`。插件通过 `onRowClick` 更新选中状态，`selected` 接受单个键或键集合。排序会保留输入数组，空值和无效数值始终排在末尾。设置 `sortBy: "manual"` 时由插件提供排好序的数据。
- 表格依次筛选、排序和分页，分页的 `offset` 从 0 开始。GPUI 虚拟列表只绘制可见行，QuickJS 仍需构造当前页的所有节点。大列表建议分页。[Docker](../plugins/docker/src/main.tsx) 每页显示 32 项。
- `PropertyList` 接收 `items={[{ label: "Port", value: 8080 }]}`，可指定 `labelWidth` 和 `rowHeight`。缺失值默认显示破折号，保留 0 和 false。

## 时序图与终端

[四种指标图](../packages/ui/indicators.tsx) 由 GPUI 绘制。默认配色跟随主题。TSX 负责传值、生成读数和处理选点。

| 组件 | 数据约定 |
|---|---|
| DonutChart | 1–16 个非负值，按总量自动归一化，全零显示空轨道。默认提供六种颜色，更多分段须传等长的 `colors` |
| Gauge | `value` 默认范围为 0 到 100，可用 `min/max` 修改。与环形图一样支持中心 `label` |
| Heatmap | 按行排列，1–128 列，最多 4096 个单元格。0 到 1 映射到浅深色阶，`null` 留空 |
| StackedChart | `rows` 为递增数字 ID 的 `{ id, values, label }` 数组，最多 1024 组、每组 1–4 项非负数或空值。默认按最大合计缩放，支持 `max`、`selected` 与 `onSelect` |

在 `plugin.toml` 设置 `abi = 9` 后，可以声明下列选项。曲线、填充、网格、参考线和鼠标反馈由 Terust 原生渲染器统一绘制。省略 `colors` 时按主题的 accent、info、warning、purple 顺序配色。旧版 `Plot`、`TimeSeriesChart` 和 `Metric` 不传新选项时沿用 ABI 8。

| 选项 | 用法 |
|---|---|
| `variant` | `Area` 平滑面积图、`Line` 直线连接采样点、`Step` 保持前值、`Bar` 分组柱状图。柱状图的时间位置必须严格递增，缺值保留对应系列的空位 |
| `grid` | 0 隐藏横向网格，2 或 4 表示等分数量 |
| `reference` | 虚线标记参考值。`TimeSeriesChart` 使用原始读数，超出可见范围时隐藏。`Plot` 使用 0 到 1 的归一化值 |
| `showLatest` | 标记最新采样，柱状图默认关闭，其他类型默认开启。关闭后仍能悬停和选点 |

`Sparkline` 和 `Metric` 支持上述四种 `variant`，用于不带坐标轴和选点的迷你图。传入最多 1024 个 0 到 1 的有限数值。

```tsx
<TimeSeriesChart series={cpu} height={160} variant="Line" grid={4} reference={80} />
<Metric label="Requests" reading="42/s" variant="Bar" values={[0.2, 0.5, 0.42]} />
```

[timeSeries](../packages/ui/time-series.tsx) 接受按时间排列、ID 严格递增的样本。每点可带 1 到 4 条曲线，时间窗口内最多 1024 个点。缺失数值用 `null`，中断后首个样本用 `gap: true`。窗口内所有有效原始读数参与平均值和峰值统计，纵轴范围只影响绘图。

纵轴上限 `max` 可以传固定数值，也可以用 `max: peak => Math.max(10, Math.ceil(peak / 10) * 10)` 按当前时间窗口内所有曲线的峰值调整。窗口内没有有效读数时，回调收到 `min`。返回值必须有限且大于 `min`。

```tsx
// 从 solid-js 导入 createSignal，从 @terust/solid 导入 timeSeries 和 TimeSeriesChart，在 render 内初始化。
const [selected, setSelected] = createSignal<number | null>(null)
const series = timeSeries([
  { id: 1, time: 10, values: [22, 48], label: "10s" },
  { id: 2, time: 12, values: [31, 50], label: "12s" }
], { end: 12, range: 10, max: 100 })
return () => <TimeSeriesChart series={series} colors={[0x57dec0, 0x76bcff]} height={140}
  selected={selected()} onSelect={setSelected} formatValue={v => v + "%"} />
```

`height` 是绘图区高度，横轴标签另占一行。密集采样可通过 `timestamp` 指定时间字段，`channels` 从已有数值数组按偏移量读取相邻指标，避免为每次刷新复制所有历史数据。可参考[服务器监控](../plugins/monitor/src/main.tsx)。

[TerminalTabs](../packages/ui/terminal-tabs.tsx) 接收 `tabs`、`active`、`collapsed` 与 `onSelect`、`onClose`、`onCollapse`。每个标签包含稳定的数字 `id`、`title` 和 `command`。插件负责更新标签数组、选择下一个标签和设置分栏。折叠时保持组件挂载，切换可见性即可保留 SSH 终端。用户关闭和终端退出都通过 `onClose(id, error?)` 通知插件。新建终端时宿主检查 `terminal.open`、点击事件和命令模板。

## Host API

`import { host } from "@terust/solid"`。所有权限和命令范围都由[宿主](plugin-host.md)复核。命令只在打开窗口时绑定的 SSH 会话上运行。

| 权限 | 方法 |
| --- | --- |
| ssh.exec | `host.ssh.exec(command)`、`host.ssh.canRepeat(command)` |
| ssh.stream | `host.ssh.stream(command, ({data, stderr}) => ...)` |
| session、theme | `host.session()`、`host.theme()` |
| timer | `host.sleep(ms)`、`host.interval(ms, fn)`，间隔 25 ms 到 24 小时 |
| storage | `host.storage.get(key)`、`.put(key, value)`、`.delete(key)` |
| clipboard.read、clipboard.write | `host.clipboard.read()`、`.write(text)` |
| ui、log | `host.confirm(text)`、`host.notify(text)`、`host.log(text)` |

在 `plugin.toml` 中声明 [命令范围](plugin-host.md#快捷入口与命令范围)。`reuse` 可直接运行，`click` 必须由点击事件触发。`host.ssh.canRepeat(command)` 查询命令能否在没有点击事件时运行。

单次调用返回带 `.cancel()` 的 Promise。权限或命令校验失败、任务取消或断线会使请求失败，业务代码应处理异常。定时循环返回停止函数。SSH 返回码在 `code` 中，标准输出和错误输出为 Uint8Array。用 `host.decodeText` 解码完整的 UTF-8 字节序列。流式输出可能在字符中间分块。

## 维护和验证

从仓库根目录运行下方命令生成 Solid SDK 和 CLI 两个 npm 包。产物在 `dist/npm/`，测试会在临时目录用本地包安装依赖、检查类型并打包计数器、Docker、Monitor 和 Gallery。单独打包可用 `npm --prefix packages run pack:plugins`。这些命令不会上传到 npm。

```sh
npm ci --prefix packages --ignore-scripts
npm --prefix packages test
```

[协议源](../crates/plugin-protocol/src/lib.rs)同时服务 Rust 和 TSX。运行 `cargo run -q -p terust-plugin-protocol --example typescript` 可查看生成的类型和有序布局。修改协议后同步更新 [TS 绑定](../packages/protocol/index.ts)，按 ABI 检查向后兼容。宿主和 JS 通过 Postcard 传递消息、扁平补丁及请求。共享的是预编译的引擎代码，每个窗口的 JS 上下文、线性内存和宿主授权都独立。单个实例线性内存上限为 8 MiB，消息上限为 2 MiB，最多 4096 个节点及 16 个并发请求。

```sh
sh runtimes/quickjs/build.sh
bun test ./packages/tests/sdk.test.ts ./packages/tests/ui.test.tsx ./packages/tests/advanced.test.tsx
bun packages/cli/index.ts build packages/tests
bun packages/cli/index.ts build plugins/tsx-gallery
cargo test --locked -p terust-plugin-protocol -p terust-plugin-runtime --all-targets --features quickjs -- --include-ignored
TERUST_PLUGIN_SCENARIO="$PWD/plugins/tsx-gallery/tests/loopback.json" cargo test --locked -p terust --features quickjs --bin terust installed_plugin_on_interactive_ssh -- --ignored
```
