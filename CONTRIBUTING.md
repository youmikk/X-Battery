# 为 X-Battery 贡献设备适配

在项目根目录打开支持仓库 Skill 的客户端，例如输入 `$x-battery-adapt 我的键盘 2.4G 模式不显示电量`。也可直接按本指南手动操作。检查上游使用 `$x-battery-upstream`，只读审查改动使用 `$x-battery-review`。探针与正式版分开构建，不要求 MCP。

在「设备反馈」中选中设备，点击「复制适配提示词」，再粘贴到项目里的编程助手。提示词仅附带可用的 VID/PID、Usage 和报告长度，需自行补充型号和连接方式。未选中设备时复制通用提示词。

## 先确定设备和目标

- 写清完整型号、连接模式、软件版本、系统看到的 VID/PID、Usage、报告长度和官方读数。优先查 [兼容表](docs/COMPATIBILITY.md) 和 [协议笔记](docs/PROTOCOLS.md)。同一接收器可能连接多个设备，同型号也可能使用不同接收器。
- 设备没出现时，先在本机用 `device-report` 获取接口清单，必要时对照拔插前后的变化。设备持有者同意后才执行实时查询。仅在确有需要时做[引导采集](docs/guided-capture.md)，不要把原始采集加入仓库。
- 新增适配尽量复用已有后端，至少给出成功样本和一个应该拒绝的反例，说明样本是实测、上游记录还是合成。附上协议来源、固定提交和许可。不得自动放宽接口校验、枚举未知写指令或对未验证型号开放写入。

## 本地构建或 Fork 构建

**本地构建**　Windows 安装 Rust GNU 和 MinGW-w64 工具链后在 PowerShell 运行以下命令。构建脚本使用独立目录，运行回放和探针命令测试，再验证 EXE 版本。可加 `-Offline` 使用已有依赖。

```powershell
./tools/build-adaptation.ps1
./dist/adaptation/x-battery-adapt.exe version
```

**无 Rust 环境**　云端构建需要 GitHub 账号。先创建仅含本次适配的独立本地分支 `adapt/<型号>`。在上传前向贡献者展示 Fork 名、实际可见性、分支、相对官方基线的所有提交和改动文件、差异及构建产物的可见范围。公开 Fork 会公开代码和提交身份。询问是否同意创建或使用此 Fork、推送已审查的分支并运行 Actions。未同意时只做本地操作，可提供脱敏补丁。

获得该次许可后，在贡献者自己的 Fork 启用 Actions，推送 `adapt/` 分支触发 **Regression checks**。检查运行的提交 SHA，下载同一 SHA 的 `x-battery-adapt-<SHA>` 构建产物。已存在该分支时核对它是否属于本次工作，禁止强推。不要为了构建提前开 PR。已上传的分支不会因为之后拒绝 PR 自动消失。

## 免编译试配

已有协议的型号请按[设备类型和品牌](protocols/README.md)定位文件。每个品牌只需维护自己的数据，构建时自动合并。渠道修订号由维护者发布时调整。

已验证的型号可由维护者制作[签名设备包](docs/phase3.md#维护者操作)。适配工具的 `pack-verify 文件名` 离线验证签名、版本与规则。使用 `pack-check` 可从 GitHub Packages 匿名下载并验证当前发布包。两个命令均不会安装或操作设备。

使用独立适配版 EXE 即可，无需 Rust、MCP 或云端构建。单设备试配支持雷柏、LEOBOG 和杜伽的四组[被动电量协议](docs/passive.md)。试配文件限 16 KiB。适配版只在本次命令中使用模板，普通版不会安装试配文件。

用[合成示例](protocols/example-trial.json)离线检查格式，再回放一帧。预期读数为 73%，充电状态未知。这两步均不访问设备。

```powershell
$probe = './dist/adaptation/x-battery-adapt.exe'
& $probe template-check ./protocols/example-trial.json
& $probe template-replay ./protocols/example-trial.json "BB B0 00 00 00 01 49"
& $probe template-table
```

雷柏仍可使用上面的旧格式。其他品牌请复制[多厂商格式示例](protocols/example-gm5-trial.json)为 `trial.json`，每份试配文件只保留一条记录。先确认协议依据，填写型号、四位十六进制 VID 和 PID、协议、唯一 Usage 及实际 Input 字节数（含报告 ID）。回放必须提供等长帧。已有型号、重复目标、额外指令和未知协议均会被拒绝。

| 协议 | VID | Usage Page | Usage | Input 字节 | 备注 |
| --- | --- | --- | --- | --- | --- |
| `vt9` | 24AE | FF00 | 0002 或 000E | 7–4096 | 鼠标 |
| `v700` | 24AE | FF00 | 0002 或 000E | 9–4096 | 键盘 |
| `gm5se` | 248A | FF05 | 0001 | 9 | 仅 MI_02，零值表示离线 |
| `k330w` | 2F68 | FFC2 | 0002 | 65 | 报告 ID 为 00，电量为 1–100 |

例如，运行 `& $probe template-replay ./protocols/example-gm5-trial.json "09 43 00 00 00 00 00 00 00"` 应得到 67%。示例中的 F001 为模拟 PID。

持有者确认目标设备和监听操作后，退出正式版并只保留一台目标设备。运行 `& $probe template-try ./trial.json --listen`。程序只在唯一匹配接口上以只读方式等待最多 500 毫秒、32 帧，不发查询、不保存原始帧。超时可能是设备没在窗口内广播，请在有状态变化时重试。记录官方读数和实测结果，切勿据一次超时断定不支持。

### 批量检查固定查询型号

查看[固定电量查询表](docs/query-models.md)或运行 `& $probe query-table`。先按 VID、协议变体、接口和报告长度核对。产品名称必须来自实机。仅内置的配置需要提交代码审查，不能通过设备包覆盖。已开放的配置可参考[格式 3 示例](protocols/example-query.json)和[设备包说明](docs/phase3.md#多厂商数据兼容)。

运行 `& $probe pack-validate ./protocols/example-query.json` 可检查未签名数据的格式、数量和接口冲突。此命令不验签、不安装、不访问设备。固定查询会向设备发送内置请求，单设备监听和回放命令拒绝加载这类文件。正式发布前仍须实机验证和签名。

## 可选的本地 MCP 接口检查

**默认关闭**。先在同一 Windows 用户的新版普通程序中打开「设置 → 数据与存储 → 设备适配 → 允许本地 MCP 访问」。开关只记录本机许可，普通程序无需常驻。开关不会启动子进程、打开端口或注册客户端。旧版适配工具不检查此开关，请将客户端指向新版。

有些客户端会在连接或发现工具时自动拉起已配置的命令。关闭时新版工具直接退出。已连接的进程在下一次请求时复查权限并拒绝执行，空闲期间不轮询；客户端关闭标准输入后进程退出。开关只管 MCP，不影响直接运行的命令行工具。

用支持本地 stdio 的 MCP 客户端启动 `dist/adaptation/x-battery-adapt.exe`，命令参数为 `mcp`。客户端的命令路径应填本机 EXE 的绝对路径。此入口只在独立适配版提供，普通版不会自动开启服务。协议参考 [MCP 2025-06-18](https://modelcontextprotocol.io/specification/2025-06-18/basic/lifecycle)。

1. 先和设备持有者确认要检查的 VID/PID 及客户端能看到的信息。客户端可能会将工具返回值发送给模型。
2. 调用 `inspect_hid`，例如传入 `{"vid":"24AE","pid":"187B"}`。两个参数都必须是四位十六进制字符串。工具在本机枚举 HID，仅返回匹配的数字标识、Usage、报告长度和是否具备引导采集条件。最多返回 64 条，超出时 `truncated` 为 true。同一型号的多台设备可能共用 VID/PID。
3. 该工具不返回设备名称、路径、序列号和原始帧，不启动电量查询、采集或设备设置写入。需要实际读数时由设备持有者选择下方的测试步骤。

另有两个离线工具，均无需连接设备。使用前请确认样本可以交给当前 MCP 客户端。

- `lookup_template` 接收 `{"vid":"363C","pid":"ED00"}`，返回编译时登记的型号、协议、品牌文件相对路径和来源。找不到时 `template` 为 null，仍可能有独立驱动。该操作不读取运行中的设备或用户缓存。
- `replay_battery` 接收 `template` 和 `frame`。将[单型号示例](protocols/example-gm5-trial.json)整个 JSON 对象放入 `template`，`frame` 填 `09 43 00 00 00 00 00 00 00`，结果为 67%。只接受单条被动试配模板，拒绝文件路径、主动查询和多型号包，不回显帧内容。

## 用户实测

只运行自己审查并信任的构建。核对 EXE 的 SHA-256 与随附校验文件，确认提交与本次适配一致。校验和不能代替源码审查。

1. 退出正式版，以免两个进程争用接收器。双击 `x-battery-adapt.exe` 打开控制台，输入 `i` 列出接口，输入 `p` 执行只读查询，直接回车退出。也支持 `device-report` 和 `device-report --probe`。查询会访问所有受支持的设备，可能唤醒它们。此工具不打开正常 GUI、不提供设置写入、不自动提交反馈。
2. 记录识别结果，尽可能与官方工具同一时段的电量对照。分别验证充电、断连重连、休眠唤醒，必要时在设备状态改变后重新查询。未覆盖的能力保留未测，不得据此承诺支持。
3. 使用 Node.js 22 或更新版生成一次验证表。文件留在本地。不要覆盖之前的实测记录。

```powershell
New-Item -ItemType Directory -Force target | Out-Null
if (-not (Test-Path target/verification.json)) {
    node tools/adaptation-report.mjs | Set-Content target/verification.json -Encoding utf8
}
# 根据真实结果编辑 target/verification.json，再运行
node tools/adaptation-report.mjs target/verification.json
```

本表只用于电量适配。各项填写 `pass`、`fail`、`untested` 或 `na`。把额外承诺的能力（如 `charging`）加入 `goals`。测试版编译、回放、实机识别、实机电量和额外目标必须通过。存在失败项继续排查。只有持有者明确确认实测结果后才能将 `ownerConfirmed` 设为 true。返回码 0 允许预览贡献，2 表示验证不完整，1 表示输入无效。工具本身没有上传功能。

## 提交前单独询问

向贡献者展示目标仓库、基线和分支、完整提交范围、文件差异、测试结果及未测项。只加入明确列出的文件，检查提交历史、作者信息和样本，排除原始报告、序列号、蓝牙地址、账号、凭据、个人路径和无关改动。

> 本机已验证本次适配。是否将以上改动提交到 GitHub，向 youmikk/X-Battery 创建 PR？
>
> 提交 PR ｜ 仅保留本地 ｜ 继续完善 ｜ 导出补丁

- **仅在明确选择提交后**，核对 `gh auth status`，检查已有 Fork 和同一来源分支的 PR。若尚未推送，向持有者的 Fork 推送预览过的提交。比较预览与实际 SHA，发生变化时重新展示差异。目标分支用维护者指定的集成分支，未指定时用官方默认分支；不得将未发布的 v2 整条历史误带入仅针对 main 的设备适配。
- 有相同 PR 时返回现有链接，避免重复创建。新 PR 写清设备和连接方式、来源、测试数据性质、实机及未测范围，用 `Refs #编号` 关联议题，返回 PR 链接。不要直推官方 main、自动合并或关闭议题。
- **云构建许可只适用于那一次构建。** 未答复、拒绝或取消均不再上传。选择导出时仅保存已审查差异。实测没通过则继续排查，不进入成功提交询问。

## 维护者验证

```powershell
cargo test --locked --bin x-battery compatibility:: -- --test-threads=1
cargo test --locked --features adaptation --bin x-battery adaptation:: -- --test-threads=1
cargo test --release --locked -- --test-threads=1
node --test tools/upstream-review.test.mjs tools/adaptation-report.test.mjs
./tools/check-upstreams.ps1 -Repository s0ng1v/Octans
```

[发布基线](tools/compatibility/v1.6.0.json)来自 v1.6.0 的 `7b282de`，在该版生产代码上附加测试入口后记录。首批覆盖六类样本和一个通用休眠时间序列。测试使用模拟传输、合成描述符和已记录回复，未运行历史 EXE，没有访问真实 HID。回放不能证明全部设备兼容。差异按用例和字段列出，失败时写出 `target/replay-current.json`。保留历史基线，有意改变行为时应附具体用例、旧值、新值、理由和相应回归测试，单独审查。

上游检查需 Node 和已登录的 GitHub CLI。报告仅提取线索，许可按仓库元数据标注，实际复用需核对各文件的来源与许可。对比中断、历史分叉或超出分段能力时必须人工复核，不能推进[审查记录](tools/upstreams.json)。
