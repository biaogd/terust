[Terust](../README.zh-CN.md) · [English](guide.md) · 简体中文

# 桌面使用指南

**Vault** 是 Terust 一起打开的主机、密钥、脚本等数据。建议首次试用时用空库。示例域名均为虚构，请替换为自己有权访问的主机。

截图来自 macOS 预览版，使用独立的演示数据。正式版 v0.2.1 从 **Vaults → Agent Activity** 查看调用，预览版从顶部 **Agents** 进入。

## 安装与升级

从 [GitHub Releases](https://github.com/biaogd/terust/releases/latest) 选择对应的安装包，打开前请[核对 SHA-256](release.md#安装与校验)。Windows 和 Ubuntu 安装包未签名，macOS 应用采用临时签名，未经 Apple 公证。

| 平台 | 安装方式 | 默认 Vault 目录 |
| --- | --- | --- |
| macOS · Apple Silicon | 将 Terust 拖入“应用程序” | `~/Library/Application Support/Terust` |
| Windows · x64 | 运行安装程序，从开始菜单启动 | `%LOCALAPPDATA%\Terust` |
| Ubuntu 24.04 · amd64 | [使用 apt 安装 DEB](release.md#windows-与-ubuntu) | `$XDG_DATA_HOME/terust` 或 `~/.local/share/terust` |

**升级前**退出 Terust 和 MCP 客户端，备份包含 `vault.sqlite3` 的整个 Vault 目录。请保留对 macOS 钥匙串、原 Windows 账户（DPAPI）或 Linux Secret Service 密钥环的访问权限。只复制数据库无法恢复已保存的凭据。

Terust v0.2.2-beta.3 首次打开旧库时会迁移到 v32，通过 MCP 或命令行启动也会触发迁移。v0.2.2-beta.2 及更早版本无法打开升级后的数据库。请保留可回退的备份，使用新记录类型前先更新所有配对设备。同一 Vault 只能由一个桌面进程打开。`TERUST_DATA_DIR` 只更换数据目录，Shell 和 Agent 配置仍属于当前系统用户。

### 应用内更新

已经安装公开版 v0.1.1 的用户需要先手动升级一次，安装带有更新功能的版本。点击 **Settings → Version**，macOS 也可以使用 **Terust → Check for Update**。分发版默认每天向 GitHub 查询最新正式版，可在更新窗口关闭自动检查。请求不包含 Vault 数据和账号凭据，GitHub 会收到常规 HTTPS 请求及来源 IP。

点击标签栏的 **Update** 查看说明。**Later** 暂时关闭窗口，**Skip This Version** 只隐藏这个版本的提醒，仍可手动检查。点击 **Download** 后会校验更新清单签名、文件大小和 SHA-256，下载过程中可以取消。缺少签名清单的版本仅提供发布页入口。

确认安装前请保存工作、结束传输并退出 MCP 客户端。macOS 应用必须放在 `/Applications`，更新时交换应用包，保留旧版在同目录的隐藏文件夹 `.terust-update-*` 中，随后重启。Windows 需要完成当前用户安装向导。Ubuntu 需在桌面软件安装器中确认并重新打开 Terust。桌面没有 DEB 处理程序时，按[手动安装步骤](release.md#windows-与-ubuntu)使用 apt。

### 在 macOS 从源码构建（可选）

[Windows](../README.zh-CN.md#windows) 和 [Linux](../README.zh-CN.md#linux) 请参阅对应的构建说明。Apple Silicon Mac 使用 Rust 1.100.0 和 Xcode Command Line Tools。GPUI 在运行时编译 Metal 着色器。只有部署同步服务或执行部分开发检查时才需要 Node.js。

在源码根目录执行以下命令。

```sh
xcode-select -p
rustc --version
cargo --version
./scripts/build-app.sh --release
open target/release/Terust.app
```

第一项检查失败时，运行 `xcode-select --install`。缺少 Cargo 时可用 [rustup](https://rustup.rs/) 安装 Rust。脚本对应用包做本地临时签名。接入 MCP 前建议把应用放到固定位置，例如“应用程序”目录。之后若移动应用，请修复 Agent 配置中的启动路径。

| 目的 | 命令 |
| --- | --- |
| 用临时空库试用 | `TERUST_DATA_DIR="$(mktemp -d)" cargo run --locked -p terust` |
| 使用日常 Vault | `cargo run --locked -p terust` |
| 生成调试应用包 | `./scripts/build-app.sh` 后运行 `open target/Terust.app` |

## 连接服务器

1. 点击 **Vaults → Hosts → New host**，输入主机名或 IP 地址、用户名和便于识别的标签。SSH 端口留空时继承分组设置，未设置则使用 22。
2. 选择密钥或使用密码认证。需要托管密钥时，在 **Vaults → Keychain → New key** 选择 **Import from key file**，也可从菜单选择 **Generate key**。本机生成密钥后，还需要自行把公钥部署到服务器。
3. 关闭填好的抽屉保存，双击主机卡片。先通过服务器控制台等可信渠道核对 SSH 指纹，再选择 **Add and continue**。根据提示输入登录密码或密钥口令。
4. 选中卡片后按 **E** 编辑。临时连接时，可在 Hosts 搜索框输入 `ssh demo@api-east.example.com` 并点击 **Connect**。

![主机列表、分组与快速连接栏](screenshots/hosts.jpg)

**指纹变化时先停止连接。** 向管理员独立核实变更后，可在 **Vaults → Known Hosts** 用 ⌘F（Windows 和 Linux 用 Ctrl+F） 搜索，移除已失效的指纹，下次连接重新核对。右键 **Convert to Host** 会创建不带凭据的主机。导入 OpenSSH `known_hosts` 会建立本机信任，请只选可信文件。程序会跳过哈希名称、通配模式、证书机构、已撤销密钥和存在歧义的记录。

### SSH 断网与恢复

系统报告网络不可用时，终端显示 **Network unavailable** 并暂停输入。网络切换时，Terust 会先探测原 SSH 连接，仍有响应就继续使用。若系统显示网络可用，但服务器持续无响应，SSH 每 5 秒探测一次，通常约 20 秒判定超时。

开启 **Settings → Terminal → Autoreconnect** 后，已中断的会话在路由可用时会在原标签尝试一次重连。旧输出会保留，新 Shell 无法还原远端进程状态。Terust 不会重发之前的命令或 Snippet。中断前的操作可能已经生效，请先确认结果再决定是否重新执行。重连失败或关闭自动重连时可点 **Start over**。

### 从 CSV 导入主机

在 **New host** 旁的下拉菜单选择 **Import**。拖入小于 16 MiB 的 CSV，核对警告和勾选的记录，再点击 **Import**。`Hostname/IP` 是必填列，协议只接受 SSH 或留空。端口无效时会使用 22。重复的行可能生成重复主机。

```csv
Label,Hostname/IP,Protocol,Port,Username,Groups,Tags
API,api-east.example.com,ssh,22,demo,Lab/East,"api,staging"
Database,db.example.com,ssh,2222,demo,Lab/East,postgres
```

分组路径用斜杠分层，多个标签用逗号分隔并用双引号包住整格。可选的 `Password` 列是明文，建议导入后在应用里添加凭据。

## 终端与文件

标签栏放不下所有会话时，点击 **…** 搜索已打开的标签。将指针停在右上角的云朵图标上可查看同步状态，点击图标打开 **Settings → Synchronization**。

预览版中，Vim 开启鼠标模式后可以接收滚轮事件。退出 Vim 后，滚轮恢复浏览终端历史。若程序未启用括号粘贴（bracketed paste），含换行的粘贴会被整段拦截，包括仅在末尾多一个回车的命令。看到 **Paste blocked** 时，请检查内容并移除换行后重试。

按 **⌘T**（Windows 和 Linux 用 **Ctrl+Shift+T**） 或点击 **+** 打开新标签页，搜索主机、最近连接和已打开的标签页。最近连接最多保留 50 台已保存的 SSH 主机，仅存本机，关闭日志后仍会更新。**Settings → Theme** 控制全局外观，**Settings → Terminal** 设置字体、终端配色、输入习惯和新会话使用的 `TERM`。主机单独选定的主题优先，清除后恢复继承。

| Mac 快捷键 | Windows 和 Linux | 操作 |
| --- | --- | --- |
| ⌘L · ⌘⌥S | Ctrl+Shift+L · Ctrl+Alt+S | 打开本地终端或选择串口设备 |
| ⌘K · ⌘J | Ctrl+Shift+K · Ctrl+Shift+J | 打开命令面板或 Jump To |
| ⌘F · ⌘. | Ctrl+Shift+F · Ctrl+. | 搜索终端内容或切换侧栏 |
| ⌘= · ⌘− · ⌘0 | Ctrl+= · Ctrl+− · Ctrl+0 | 放大、缩小或重置字号 |
| ⌘P · ⌘⇧S | Ctrl+Shift+P · Ctrl+Shift+S | 打开端口转发或命令片段 |
| ⌘W · ⌘, | Ctrl+Shift+W · Ctrl+, | 关闭标签页或打开设置 |

**Settings → Shortcuts** 支持 Mac、PC 和禁用方案。点击动作后按新组合键，Esc 取消，Delete 清除。开启 Autocomplete 后，在可识别的提示符后输入至少两个字符可补全命令名。**Import shell history** 默认关闭。开启后，补全功能从本机 Bash 和 Zsh 历史文件末尾各读取最多 256 KiB，在内存中提取命令名。

**SFTP** 分左右两栏。在主机选择器中双击已保存的主机，先打开目标目录，再在来源侧选中文件，选择 **Copy to target directory**。核对方向，重名时选择 **Skip** 跳过或 **Replace** 替换。关闭前检查传输队列。macOS 可在 **Settings → SFTP** 中移除文件关联。Windows 和 Linux 使用系统默认应用打开支持的本地文档。

单文件上传和下载可在传输队列中暂停或继续。开启 **Settings → Terminal → Autoreconnect** 后，断线时队列会显示下次重连的倒计时。登录需要交互时，请手动继续。恢复上传时会从服务器读回已传部分进行校验，消耗相应的下载流量。校验失败时请先核对两端文件，再选择 **Restart** 从头传输。

退出前请完成或取消传输。退出应用后断点失效，服务器上可能残留临时文件。目录、服务器之间的复制和 MCP 传输不支持续传。

桌面 SFTP 上传和远程复制会逐个处理文件，包括文件夹里的文件。新文件沿用来源的普通读写执行权限，目标服务器的创建策略（如 umask）可能进一步收紧权限。Windows 本地文件没有 Unix 权限位，新上传的普通文件默认仅本人可读写，只读文件仅本人可读。目录本身沿用服务器的创建规则。

选择 **Replace** 时保留目标文件原有的普通权限、所有者和用户组，无法保留时停止替换。旧版本上传后若文件已经变为 `0600`，请在远端窗格右键按需编辑权限。此修复不会推断历史权限。特殊权限位、ACL 和扩展属性不在复制范围内。

## 端口转发

点击 **Vaults → Port Forwarding → New forwarding**，选类型，通过 **Hosts** 选择 SSH 主机，填完必填项后关闭表单保存。右键规则选择 **Connect** 启动，**Disconnect** 停止。规则同步到其他设备后不会自动启动。

| 类型 | 监听位置 | 示例 |
| --- | --- | --- |
| Local 本地 | 本机 | 连接本机的 `127.0.0.1:15432`，通过 SSH 主机访问它自身的 `127.0.0.1:5432`。 |
| Remote 远程 | SSH 主机 | 从远端的 8080 端口访问本机上 3000 端口的预览服务。 |
| Dynamic 动态 | 本机 | 在需要代理的应用里配置 SOCKS 地址 `127.0.0.1:1080`，无需固定目标。 |

![本地数据库端口转发示例](screenshots/forwarding.jpg)

只允许监听机器自身访问时，绑定回环地址。绑定所有网卡可能把服务暴露给其他设备。启动失败时，检查端口占用、目标是否可达，以及服务器是否允许转发。

## 复用命令

![按用途整理的片段包与常用诊断命令](screenshots/snippets.jpg)

- 在 **Vaults → Snippets** 填写标签和脚本，片段库自动保存。按 **E** 编辑，双击或按 Enter 运行。未指定目标时会弹出主机选择器，默认记住所选目标。已有目标时，运行操作可能直接建立 SSH 连接并发送脚本。
- 在终端侧栏展开片段，**Paste** 先粘贴以便检查，**Run** 直接发送到当前会话。侧栏编辑后需要点 **Save**。
- **Shell History** 列出最近的 Bash 和 Zsh 命令，点击一条就会保存为片段。开启同步后，片段中的敏感参数也会同步，即使未开启凭据同步。删除片段包也会删除包内片段。

## 查看 Agent 任务

在 **Settings → MCP** [接入客户端并授权测试主机](mcp.md#首次接入)。选择 **Ask Before Execution** 后，普通命令会在当前标签弹出审批浮窗。收起浮窗后，点击顶栏的盾牌角标重新打开。

预览版的 **Agents → Overview** 显示在线客户端、正在运行的任务和近期异常。选择 **Activity** 查找已结束的操作，或在 **Host access** 检查每个客户端的主机权限。详见[跨主机任务示例](mcp.md#agents-任务视图)。

## 日志与排错

**Settings → Logs → Personal** 默认关闭。开启后记录新建的本地、SSH 和串口会话。终端回显可能包含敏感信息。输出、用户与主机信息、书签及备注加密保存在本机。日志保存文本，全屏程序的重绘效果可能与原画面不同。

在 **Vaults → Logs** 选择会话，点 **Saved** 栏的书签长期保留，点 **Add a comment** 编辑备注。回车或失焦保存，Esc 取消。每个目标保留最近一次已结束的普通会话，书签另存。每条保留最近约 1 MiB 文本，省略号表示较早的内容已裁剪。关闭日志会保留已有记录。**Delete existing logs** 经确认后会清除内容、书签和备注。

| 现象 | 排查方法 |
| --- | --- |
| 重启后主机列表为空 | 检查数据目录和分组选项。每次执行临时试用命令都会新建空目录。 |
| 新设备找不到密钥 | 外部密钥路径留在本机，请重新绑定文件并检查 Vault 的凭据同步策略。 |
| 同步一直等待 | 完成编辑，在两台设备分别点击 [Sync now](sync-design.md#怎样确认同步完成)。 |
| Agent 已连接但找不到主机 | 为对应客户端[核对主机指纹并保存授权](mcp.md#在-mcp-页面核对主机)。 |

[返回 Terust](../README.zh-CN.md) · [安全说明](../SECURITY.md#安全说明)
