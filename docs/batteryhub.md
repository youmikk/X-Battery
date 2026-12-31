# BatteryHub 接收器同步

## 日常维护

[工作流](../.github/workflows/batteryhub.yml)面向 `v2`。推送该分支的同步脚本、工作流或协议配置时会运行。默认分支 `main` 的 `batteryhub-schedule.yml` 每周一北京时间 09:37 调用 `v2` 的同步工作流。也可在 Actions 中手动运行 `Weekly BatteryHub sync`。相同上游快照已有未合并的同步 PR 时复用该 PR。创建更新 PR 需要仓库允许 GitHub Actions 创建拉取请求。流程不会自动合并或发布主程序。合入包含新版扩展库版本号的修改后，独立工作流会构建并发布签名扩展包。

```powershell
node tools/sync-batteryhub.mjs
node --test tools/sync-batteryhub.test.mjs
cargo test --release --locked -- --test-threads=1
```

脚本先固定 [BatteryHub](https://github.com/ferloom/Wireless-Device-Battery-Monitor) 主分支提交，再核对接收器表与 Git 树对象。只解析字面量数据。表格式不符、重复 ID、无效 ID、校验失败或一次删除超过四分之一记录时停止。可以用 `node tools/sync-batteryhub.mjs <缓存目录> <提交 SHA>` 重放，目录下的 `<提交 SHA>/` 应包含 GitHub 递归树响应 `tree.json` 和原始字节 `known_receivers.rs`。

- `protocols/upstream/batteryhub/models.json` 保留上游型号和协议映射。缺名称、新协议或未经审核的厂商组合记作 `profile: null`，不会生成查询。
- `protocols/upstream/batteryhub/source.json` 保存接收器表和驱动文件版本。驱动文件的变更仅进入报告。审查时按实际差异更新 Rust 解码和帧测试。该文件的提交号表示清单来源，不能作为解码器已同步的依据。
- `protocols/overrides/batteryhub.json` 保存需要额外保护的 ID。常规原生适配按品牌索引、内置表和发现结果自动避让。无需每次更新重新维护排重表。
- 同步有变化时，Windows 回归通过后按变更内容生成审查分支并尝试创建 PR。创建 PR 失败时任务会报错，工作流摘要保留对比链接。型号清单变化时会同步递增 `protocols/batteryhub-version.json` 中的北京时间日期版本号。协议代码和本机规则不会被同步脚本改写。

## 运行规则

1. 原生专用读取器保留设备配置权。签名包与本机规则均无法覆盖保留型号。本机被动规则默认让已覆盖该型号的官方适配接管。用户可在本机适配列表选择「用本机」覆盖可替换的签名规则，选择「用官方」可恢复，保留本机文件。
2. 兼容协议排在内置和签名适配之后，必须同时匹配 VID、PID、Usage Page、Usage、指定接口和报告长度。仅开放固定电量查询。主动读取可能需要发送 HID 查询帧，不授权写入 DPI、回报率或设备设置。原生读取超时不会触发未经确认的第二套主动命令。
3. 原生读取器和兼容协议复用同一次 HID 枚举。先按集合路径和可确认的 USB 父设备判重。同型号的不同实例分别保留。标准 HID 提供通用读数，已连接的兼容读数优先展示。上游型号匹配本身不生成待确认卡片。诊断显示实际的 BatteryHub 来源。
4. 兼容协议无响应或离线时，后台重试的最短间隔依次为 15、30、60、120 秒。成功后恢复原刷新周期，手动刷新可以提前重试。状态随读取线程销毁，不启动额外服务。
5. 兼容解码器内置于主程序。扩展型号清单默认不安装，不从客户端执行第三方代码。用户进入「适配与反馈 → 扩展适配库」选择下载安装，已安装时可以检查更新、安装新版或卸载。升级使用完整快照，允许经审核后修正或移除条目。卸载会删除扩展激活信息与已缓存的签名包。专用设备读取器、官方设备适配库和本机规则均保留。

## 发布与下载

- 修改 `protocols/batteryhub-version.json` 并推送 v2 会触发 `batteryhub-publish.yml`。按北京时间使用 yyyyMMddNN。首包为 r2026123101。打包流程从构建输出提取 `batteryhub-channel.json`，验证后使用现有设备包签名密钥签名，签名清单 ID 为 `x-battery.batteryhub`。这个包与官方设备库不互认。
- OCI 仓库沿用 `ghcr.io/youmikk/x-battery-device-pack`，扩展使用 `batteryhub-r<版本号>` 和 `batteryhub-v1`，官方稳定标签仍为 `stable-v2`。每次激活前检查签名、文件摘要、兼容版本、版本倒退和协议范围。原生适配接管时无需修改已安装扩展包。
- 默认通过 GHCR 下载。可在「下载设置」启用第三方 GitHub 下载加速，使用 gh-proxy.com 或自定义 HTTPS 前缀。两套签名文件按原始字节同步到公开的 `device-packs` 数据分支。加速服务仅收到公开文件地址，不转发 GHCR 令牌。连接失败或校验不通过时尝试直连。绿色版程序更新仅加速 EXE 文件，版本元数据和校验值仍从 GitHub 官方获取。

## 验收

- 同一接收器的多个集合只能有一个兼容读取器。两台同型号设备应分别显示。插拔、休眠、唤醒和切回官方适配后，检查原生设置及卡片数量。
- AOC GM3323D 与戴尔 MS420DS、Fury V2 共用 `1D57:FA60`。核对产品名、十档电量和充电状态，尤其检查插线后的 `03 01 40 01 0A`。仅在产品名明确为 GM3323D 时按十档解析该模式。
- Win10 增减应用按钮时检查开始菜单、任务按钮和托盘边界。测试 100%、125%、150%、200% 缩放下的快速面板和反馈输入框。离线设备从面板与托盘提示中消失，重新连接后恢复之前的选择。
