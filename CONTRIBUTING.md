# 为 X-Battery 贡献设备适配

在项目根目录打开支持仓库 Skill 的客户端，例如输入 `$x-battery-adapt 我的键盘 2.4G 模式不显示电量`。也可直接按本指南手动操作。检查上游使用 `$x-battery-upstream`，只读审查改动使用 `$x-battery-review`。适配工具已集成到主程序，不要求 MCP。

在「设备反馈」中选中设备，点击「复制适配提示词」，再粘贴到项目里的编程助手。提示词仅附带可用的 VID/PID、Usage 和报告长度，需自行补充型号和连接方式。未选中设备时复制通用提示词。

## 先确定设备和目标

- 写清完整型号、连接模式、软件版本、系统看到的 VID/PID、Usage、报告长度和官方读数。优先查 [兼容表](docs/COMPATIBILITY.md) 和 [协议笔记](docs/PROTOCOLS.md)。同一接收器可能连接多个设备，同型号也可能使用不同接收器。
- 设备没出现时，先在本机用 `device-report` 获取接口清单，必要时对照拔插前后的变化。设备持有者同意后才执行实时查询。仅在确有需要时做[引导采集](docs/guided-capture.md)，不要把原始采集加入仓库。
- 新增适配尽量复用已有后端，至少给出成功样本和一个应该拒绝的反例，说明样本是实测、上游记录还是合成。附上协议来源、固定提交和许可。不得自动放宽接口校验、枚举未知写指令或对未验证型号开放写入。

## 本地构建或 Fork 构建

**本地构建**　Windows 安装 Rust GNU 和 MinGW-w64 工具链后在 PowerShell 运行以下命令。普通启动进入界面。命令行模式用管道等待 GUI 子系统返回，可用 `--offline` 复用本机依赖。

```powershell
cargo test --locked --bin x-battery adaptation:: -- --test-threads=1
cargo build --release --locked --bin x-battery
./target/release/x-battery.exe version | Out-Host
```

**无 Rust 环境**　云端构建需要 GitHub 账号。先创建仅含本次适配的独立本地分支 `adapt/<型号>`。在上传前向贡献者展示 Fork 名、实际可见性、分支、相对官方基线的所有提交和改动文件、差异及构建产物的可见范围。公开 Fork 会公开代码和提交身份。询问是否同意创建或使用此 Fork、推送已审查的分支并运行 Actions。未同意时只做本地操作，可提供脱敏补丁。

获得该次许可后，在贡献者自己的 Fork 启用 Actions，推送 `adapt/` 分支触发 **Regression checks**。检查运行的提交 SHA，下载同一 SHA 的 `x-battery-<SHA>` 构建产物。已存在该分支时核对它是否属于本次工作，禁止强推。不要为了构建提前开 PR。已上传的分支不会因为之后拒绝 PR 自动消失。

## 免编译试配

已有协议的型号请按[设备类型和品牌](protocols/README.md)定位文件。每个品牌只需维护自己的数据，构建时自动合并。渠道修订号由维护者发布时调整。

已验证的型号可由维护者制作[签名设备包](docs/phase3.md#维护者操作)。主程序的 `pack-verify 文件名` 离线验证签名、版本与规则。使用 `pack-check` 可从 GitHub Packages 匿名下载并验证当前发布包。两个命令均不会安装或操作设备。

进入「设置 → 设备适配 → 我的本地适配」，点击「选择 JSON」，核对接口后确认监听，无需 Rust、MCP 或云端构建。单设备试配支持雷柏、LEOBOG 和杜伽的四组[被动电量协议](docs/passive.md)。试配文件限 16 KiB。试配本身和命令行均不会保存适配或上传数据。

界面试配读取到电量后，可点击「保存并启用」。在同一设置页的「我的本地适配」中可停用、再次启用、导出 JSON 或移除。个人规则保存在当前用户的应用配置目录，与官方签名设备包分开。更新或回退设备库、替换 EXE 或离线重启都会保留个人规则。如果官方后来收录同一 VID/PID，软件优先使用官方规则，个人条目仍可导出；若官方规则随后因回退而不再存在，仍启用的个人规则恢复生效。保存个人规则无需提交 PR，也不会增加设置写入权限。

试配未读到电量时，可点击「复制试配诊断」。它只包含模板要求、结果和同一 VID/PID 的接口参数，不包含其他设备、接口路径、序列号或原始报告。若同型号接口数为零，请先确认所用的模板和连接方式。

用[合成示例](protocols/example-trial.json)离线检查格式，再回放一帧。预期读数为 73%，充电状态未知。这两步均不访问设备。

```powershell
$probe = './target/release/x-battery.exe'
& $probe template-check ./protocols/example-trial.json | Out-Host
& $probe template-replay ./protocols/example-trial.json "BB B0 00 00 00 01 49" | Out-Host
& $probe template-table | Out-Host
```

雷柏仍可使用上面的旧格式。其他品牌请复制[多厂商格式示例](protocols/example-gm5-trial.json)为 `trial.json`，每份试配文件只保留一条记录。先确认协议依据，填写型号、四位十六进制 VID 和 PID、协议、唯一 Usage 及实际 Input 字节数（含报告 ID）。回放必须提供等长帧。已有型号、重复目标、额外指令和未知协议均会被拒绝。

| 协议 | VID | Usage Page | Usage | Input 字节 | 备注 |
| --- | --- | --- | --- | --- | --- |
| `vt9` | 24AE | FF00 | 0002 或 000E | 7–4096 | 鼠标 |
| `v700` | 24AE | FF00 | 0002 或 000E | 9–4096 | 键盘 |
| `gm5se` | 248A | FF05 | 0001 | 9 | 仅 MI_02，零值表示离线 |
| `k330w` | 2F68 | FFC2 | 0002 | 65 | 报告 ID 为 00，电量为 1–100 |

例如，运行 `& $probe template-replay ./protocols/example-gm5-trial.json "09 43 00 00 00 00 00 00 00" | Out-Host` 应得到 67%。示例中的 F001 为模拟 PID。

如果测试版来自包含被动新增记录的分支，可以直接从该 EXE 导出一份试配文件。下面的例子使用[上游实测帧](https://github.com/ferloom/Wireless-Device-Battery-Monitor/issues/1048)，预期为 9%，充电状态未知。导出只读取编译时合并的 `updates.devices`，不会覆盖文件、安装设备包或访问设备。不能导出主动查询。

~~~powershell
& $probe template-export 24AE:1235 ./combo.json | Out-Host
& $probe template-check ./combo.json | Out-Host
& $probe template-replay ./combo.json "BB B0 71 60 09 01 09" | Out-Host
~~~

持有者确认目标设备和监听操作后，可以在设置中选择刚导出的 JSON，或退出正式版并只保留一台目标设备，运行 `& $probe template-try ./combo.json --listen | Out-Host`。程序只在唯一匹配接口上监听最多 32 帧。7 字节 `vt9` 的 `FF00:0002` 接口等待预算为 3.5 秒，其他试配为 0.5 秒。不发查询、不保存原始帧。超时可能是设备没在窗口内广播，请在有状态变化时重试。记录官方读数和实测结果，切勿据一次超时断定不支持。

### 批量检查固定查询型号

查看[固定电量查询表](docs/query-models.md)或运行 `& $probe query-table | Out-Host`。先按 VID、协议变体、接口和报告长度核对。产品名称必须来自实机。仅内置的配置需要提交代码审查，不能通过设备包覆盖。已开放的配置可参考[格式 3 示例](protocols/example-query.json)和[设备包说明](docs/phase3.md#多厂商数据兼容)。

运行 `& $probe pack-validate ./protocols/example-query.json | Out-Host` 可检查未签名数据的格式、数量和接口冲突。此命令不验签、不安装、不访问设备。固定查询会向设备发送内置请求，单设备监听和回放命令拒绝加载这类文件。正式发布前仍须实机验证和签名。

## 可选的本地 MCP 接口检查

**默认关闭**。先在同一 Windows 用户的新版普通程序中打开「设置 → 设备适配 → 开发者工具 → 展开 → 允许本地 MCP 访问」。开关只记录本机许可，普通程序无需常驻。开关不会启动子进程、打开端口或注册客户端。旧版适配工具不检查此开关，请将客户端指向新版。

有些客户端会在连接或发现工具时自动拉起已配置的命令。关闭时新版工具直接退出。已连接的进程在下一次请求时复查权限并拒绝执行，空闲期间不轮询；客户端关闭标准输入后进程退出。开关只管 MCP，不影响直接运行的命令行工具。

用支持本地 stdio 的 MCP 客户端启动 `x-battery.exe`，命令参数为 `mcp`。客户端的命令路径应填本机 EXE 的绝对路径。直接双击主程序时不会自动开启服务。协议参考 [MCP 2025-06-18](https://modelcontextprotocol.io/specification/2025-06-18/basic/lifecycle)。

1. 先和设备持有者确认要检查的 VID/PID 及客户端能看到的信息。客户端可能会将工具返回值发送给模型。
2. 调用 `inspect_hid`，例如传入 `{"vid":"24AE","pid":"187B"}`。两个参数都必须是四位十六进制字符串。工具在本机枚举 HID，仅返回匹配的数字标识、Usage、报告长度和是否具备引导采集条件。最多返回 64 条，超出时 `truncated` 为 true。同一型号的多台设备可能共用 VID/PID。
3. 该工具不返回设备名称、路径、序列号和原始帧，不启动电量查询、采集或设备设置写入。需要实际读数时由设备持有者选择下方的测试步骤。

`query_battery` 仅支持唯一匹配的内置 CompX17 设备，参数与 `inspect_hid` 相同。`capture_battery` 还需提供整数 `step`，0 至 4 分别代表正常、接入充电、拔掉充电、关机和重新开启。每次只执行一个步骤。持有者在本机核对目标、完成对应操作并确认后才发起一次固定查询，可能唤醒设备。重新枚举后目标变化、重复或关闭权限均拒绝执行。只分享数字标识、电量、充电状态或不可用状态，采集时附加步骤和传输计数。原始帧在本机内存中用完即清。设备已关机、接口不可枚举时不能采样。

另有两个离线工具，均无需连接设备。使用前请确认样本可以交给当前 MCP 客户端。

- `lookup_template` 接收 `{"vid":"363C","pid":"ED00"}`，返回编译时登记的型号、协议、品牌文件相对路径和来源。找不到时 `template` 为 null，仍可能有独立驱动。该操作不读取运行中的设备或用户缓存。
- `replay_battery` 接收 `template` 和 `frame`。将[单型号示例](protocols/example-gm5-trial.json)整个 JSON 对象放入 `template`，`frame` 填 `09 43 00 00 00 00 00 00 00`，结果为 67%。只接受单条被动试配模板，拒绝文件路径、主动查询和多型号包，不回显帧内容。

## 用户实测

只运行自己审查并信任的构建。核对 EXE 的 SHA-256 与随附校验文件，确认提交与本次适配一致。校验和不能代替源码审查。

1. 双击 `x-battery.exe` 进入「设置 → 设备适配」，选择设备可进行诊断。要使用命令行，请先退出正在运行的 GUI 避免争用接收器。运行 `./x-battery.exe device-report | Out-Host` 列出接口。持有者同意后才运行 `./x-battery.exe device-report --probe | Out-Host` 查询全部支持的设备，可能唤醒它们。适配命令隔离日常配置和历史，不会自动提交反馈。
2. 记录识别结果，尽可能与官方工具同一时段的电量对照。分别验证充电、断连重连、休眠唤醒，必要时在设备状态改变后重新查询。未覆盖的能力保留未测，不得据此承诺支持。
3. 使用 Node.js 22 或更新版记录本次结果。先核实测试版对应的 40 位提交号，再由设备持有者在终端执行以下命令。

~~~powershell
node tools/adaptation-report.mjs --record
~~~

逐项按提示输入结果。回车默认未测。核对汇总后输入「确认实测」只代表本人核对过记录，失败项和未测项都将保留。未确认也可保存。工具只在本机创建 `target/verification.json`，文件已存在时不会覆盖。开始新一轮前请先另存旧记录。全程不访问硬件或 GitHub。

也可以手动填表。以下是手动方式，已通过问答保存时只需运行最后一条命令复查。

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

先核实测试版对应的完整 40 位提交号，填到验证表的 `testedCommit`。云端构建以 Actions 中的 SHA 为准，本地构建取编译时干净工作区的 `git rev-parse HEAD`。若适配有变动，请重新构建和核实。准备 PR 时填写 `model`（型号）、`connection`（连接方式）、`source`（公开项目及固定提交、许可、样本性质，或注明实测来源）和 `issue`（正整数或 null）。不要填写个人路径或序列号。对照结果只代表持有者填写的记录。

可用本地预览命令列出个人 Fork 的拟提交内容。先核实用户名、仓库可见性和官方目标分支，再替换示例参数。命令只读本机 Git 历史，不连接 GitHub。需在干净的 `adapt/型号` 分支运行。第一个命令用于询问云构建许可，第二个根据持有者填写的实测记录决定是否展示 PR 选项。

```powershell
node tools/adaptation-preview.mjs example public refs/remotes/upstream/v2
node tools/adaptation-preview.mjs example public refs/remotes/upstream/v2 target/verification.json
```

预览检查每个提交（含之后撤销的内容），仅自动列出常用设备后端、型号文件、兼容性代码和协议文档。合并提交、超出范围的文件、二进制、疑似隐私信息和过长历史需人工复核。命令不会核实远端账户或替你授权。即使预览成功也要逐项复查完整差异、提交信息和身份。提交或目标变化后重新预览。

向贡献者展示目标仓库、基线和分支、完整提交范围、文件差异、测试结果及未测项。只加入明确列出的文件，检查提交历史、作者信息和样本，排除原始报告、序列号、蓝牙地址、账号、凭据、个人路径和无关改动。

> 本机已验证本次适配。是否将以上改动提交到 GitHub，向 youmikk/X-Battery 创建 PR？
>
> 提交 PR ｜ 仅保留本地 ｜ 继续完善 ｜ 导出补丁

- **仅在明确选择提交后**，核对 `gh auth status`，检查已有 Fork 和同一来源分支的 PR。若尚未推送，向持有者的 Fork 推送预览过的提交。比较预览与实际 SHA，发生变化时重新展示差异。目标分支用维护者指定的集成分支，未指定时用官方默认分支；不得将未发布的 v2 整条历史误带入仅针对 main 的设备适配。
- 有相同 PR 时返回现有链接，避免重复创建。新 PR 写清设备和连接方式、来源、测试数据性质、实机及未测范围，用 `Refs #编号` 关联议题，返回 PR 链接。不要直推官方 main、自动合并或关闭议题。
- **云构建许可只适用于那一次构建。** 未答复、拒绝或取消均不再上传。选择导出时仅保存已审查差异。实测没通过则继续排查，不进入成功提交询问。

### 可选的交互式贡献命令

在个人电脑的交互式终端运行。需要 Git、Node.js 22+ 和已登录个人账号的 GitHub CLI。先在 GitHub 核对账号、Fork 的可见范围及 Actions 设置。工具只支持公开的个人 Fork。将 `example` 换成个人登录名，使用当前官方目标分支的完整历史。按需要单独选择一条命令。

~~~powershell
# 只有需要云构建时才用，需本人输入“云构建”与当前提交短号
node tools/adaptation-contribute.mjs build example refs/remotes/upstream/v2
# Actions 成功后，下载并校验相同提交的构建，只保存到 target 下的新目录
node tools/adaptation-contribute.mjs download example refs/remotes/upstream/v2
# 实测通过后单独选择，需本人输入“提交 PR”与当前提交短号
node tools/adaptation-contribute.mjs pr example refs/remotes/upstream/v2 target/verification.json
~~~

如果首次推送时 Fork 尚未启用 Actions，请在自己的 Fork 打开 Actions 并启用，进入 Regression checks → Run workflow，明确选择刚才的 `adapt/型号` 分支。完成后运行 download。它只接受该 Fork、该分支和相同 SHA 的推送或手动构建，拒绝来自 PR 的产物。

先检查终端列出的每次提交、身份和实际差异。回车取消，输入「导出补丁」仅在 target 下另存净差异。请勿代替持有者输入确认词。未确认的 build 和 pr 不联网。确认后会核对个人账号、官方基线和 Fork 来源，必要时创建公开 Fork。新建 Fork 可能尚未就绪，请先在 GitHub 查看进度。同名分支指向其他提交时请换用新的适配分支。已有相同 PR 时返回其链接。工具不会启用 Actions、强推、替你运行下载的程序或自动合并。构建没启动时先核对 Fork 的 Actions 权限，已有同一提交不会重复推送触发构建。上传中断后先查看远端状态，已成功的步骤不会自动撤销。

## 维护者验证

```powershell
cargo test --locked --bin x-battery compatibility:: -- --test-threads=1
cargo test --locked --bin x-battery adaptation:: -- --test-threads=1
cargo test --release --locked -- --test-threads=1
node --test tools/upstream-review.test.mjs tools/adaptation-report.test.mjs
./tools/check-upstreams.ps1 -Repository s0ng1v/Octans
```

[发布基线](tools/compatibility/v1.6.0.json)来自 v1.6.0 的 `7b282de`，在该版生产代码上附加测试入口后记录。首批覆盖六类样本和一个通用休眠时间序列。测试使用模拟传输、合成描述符和已记录回复，未运行历史 EXE，没有访问真实 HID。回放不能证明全部设备兼容。差异按用例和字段列出，失败时写出 `target/replay-current.json`。保留历史基线，有意改变行为时应附具体用例、旧值、新值、理由和相应回归测试，单独审查。

上游检查需 Node 和已登录的 GitHub CLI。报告仅提取线索，许可按仓库元数据标注，实际复用需核对各文件的来源与许可。对比中断、历史分叉或超出分段能力时必须人工复核，不能推进[审查记录](tools/upstreams.json)。
