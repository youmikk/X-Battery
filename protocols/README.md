# 设备型号库

按设备类型进入 [mice](mice)、[keyboards](keyboards)、[headsets](headsets) 或 [gamepads](gamepads)，再按品牌选择 JSON 文件。同品牌的不同品类分开维护，例如 [雷柏鼠标](mice/rapoo.json) 和 [雷柏键盘](keyboards/rapoo.json)。文件名仅用小写英文字母、数字和连字符。北通 Beitong 和 BETOP 共用 [beitong.json](gamepads/beitong.json)。

## 选择记录位置

| 品牌文件字段 | 用途 | 对照示例 |
| --- | --- | --- |
| `passive` | 随 EXE 内置的被动监听记录 | [LEOBOG](mice/leobog.json) |
| `queries` | 随 EXE 内置的固定电量查询，按配置名分组 | [黑爵](mice/ajazz.json) |
| `updates.devices` | 签名包累计追加的单接口被动协议 | [格式 2 的 devices 数组](example-gm5-trial.json) |
| `updates.queries` | 签名包累计追加的精确电量查询 | [格式 3 的 queries 数组](example-query.json) |

新增记录只选一个位置。适合独立更新的型号优先放入 `updates`。内置配置见[被动协议表](../docs/passive.md)和[固定查询表](../docs/query-models.md)。标记为“仅内置”的接口需代码审查，不能放入更新包。型号可横跨多个品牌共用协议，同一 VID/PID 只能登记一次。没有实机证据时保留为试配文件。

[接口配置](../src/backends/readonly_table/templates/profiles.in)中的 `profile!` 用于内置型号，`signed!` 允许官方签名包沿用已审核的电量查询。新配置默认使用 `profile!`。开放前应核对厂商、专用读取器、通配接口、报告长度和产品名称，并检查旧版能否识别该配置。BatteryHub 使用独立通道，不接受官方包中的 `bh-` 配置。

以下仅演示字段层级。示例 PID 为模拟值，不要发布。

```json
{
  "updates": {
    "devices": [
      {"vid":"248A","pid":"F001","name":"Example only","protocol":"gm5se","usages":["0001"],"input_len":9}
    ]
  }
}
```

## 检查与发布

无需修改渠道版本即可验证被动新增记录。用本次构建的主程序运行 `template-export 24AE:1235 combo.json`，再按[贡献指南](../CONTRIBUTING.md#免编译试配)检查、回放或经确认后监听。此项只针对构建时合并的被动更新记录。新记录未签名、安装前不会加入普通扫描，导出不会触发发布。

1. 在仓库根目录运行 `cargo test --locked --test catalog`。构建时自动扫描四个目录，生成内置表、来源索引和单份累计更新数据。中间文件位于 Cargo 的 `OUT_DIR`，无需提交。不要修改生成文件。
2. 运行 `cargo test --locked --bin x-battery device_pack::` 和 `cargo test --locked --bin x-battery readonly_table::templates::` 检查运行时接口条件及兼容表。调整内置记录后，用重新编译的主程序运行 `template-table` 和 `query-table` 更新对应文档。
3. 贡献者只提交相关品牌文件与验证证据。维护者发布前运行 `./tools/new-device-pack-revision.ps1` 更新 [channel-v1.json](channel-v1.json)。版本号按北京时间取日期与两位批次号，例如 `r2026123001` 是 2026 年 12 月 30 日的第 1 批。当天再次执行会递增批次，次日从 01 开始。时钟回拨或当天已达 99 批时停止。脚本只修改版本文件，保留已发布的 r1 空基线。每次发布保留此前全部追加记录。发布前核对[旧客户端版本范围](../docs/phase3.md#多厂商数据兼容)。
4. 工作流从本次提交重新构建主程序。命令 `pack-merge 新文件.json` 导出**编译时**合并的未签名数据，拒绝覆盖文件。它不读取用户电脑上的品牌目录。随后 `pack-validate` 离线检查，工作流签名一次并复验，再比对上个版本，最终更新 GitHub Packages 的 `stable-v2`。旧版继续使用 `stable-v1`。只调整品牌文件不会触发发布。

普通用户继续使用单个 EXE。已安装的签名包只追加匹配规则，不能修改内置命令、DPI 或回报率。正式签名私钥不进入仓库。

## BatteryHub 兼容清单

[同步和优先级说明](../docs/batteryhub.md)介绍了上游变更、设备归属和验收方法。
`upstream/batteryhub/` 由脚本维护。原生型号继续写进各品牌目录，特殊排除记录放在
`overrides/batteryhub.json`。为同一设备新增原生适配时无需从上游快照手工删行。
扩展库按 `batteryhub-version.json` 独立签名发布，未安装时不会参与识别。
`mice/aoc.json` 的 `shared.gm3323d` 与 Attack Shark 共用一个被动读取器。
