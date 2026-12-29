# X-Battery 隐私政策 / Privacy Policy

最后更新 / Last updated: 2026-12-28

## 中文

X-Battery 是用于读取外设电量并调整支持的鼠标参数的 Windows 本地应用。日常电量读取和设备设置离线完成。商店安装版会在每日第一次启动时通过微软官方服务静默检查更新。仅在您主动提交反馈、补充说明或查看维护者回复时，应用才连接反馈服务。应用不包含后台遥测、广告或自动崩溃上报服务。

应用通过 Windows HID 和系统接口读取型号、连接状态、电量、固件及设备提供的序列号等信息，并在您操作时修改支持的设备设置。序列号等唯一标识用于本地识别设备和保存偏好，不会加入自动生成的反馈诊断。

### 本地数据

以下数据仅保存在您的电脑上：

- 设置、语言、主题、托盘选择、设备名称和类型偏好。默认设置位于 `%APPDATA%\rog-mouse-ctl\settings.ini`。
- 电量历史，用于绘制曲线和估算续航，默认位于 `%LOCALAPPDATA%\rog-battery\history.tsv`。各设备按本地标识分别保存时间、电量、充电状态及精度，不在历史中保存用户自定义名称；每台设备保留最近 48 小时、最多 2000 条采样。
- 设备状态缓存，默认位于 `%LOCALAPPDATA%\rog-mouse-ctl\snapshot.cache`。
- 商店更新检查记录，保存在 `%LOCALAPPDATA%\rog-mouse-ctl\store-updates.json`，仅包含应用与包版本、每日尝试和最近成功检查日期、是否有更新及当日稍后提醒标记，不包含设备数据或账号凭据。
- 故障诊断与托盘日志，可能包含错误文本、设备状态或本地路径，不会自动上传。
- 由您主动保存的设备配置备份，以及自定义存储位置的路径记录。
- 通过应用提交的反馈历史、待确认的请求和回复密钥，使用 Windows DPAPI 加密保存在设置目录的 `feedback-history.dat`，由当前 Windows 用户保护。回复密钥不写入日志、诊断或公开议题。

软件问题可通过应用内反馈提交，并自行选择是否附带脱敏诊断摘要。`device-report` 等命令行报告仍可使用；本地日志和导出的报告不会自动上传。

### 本地试配和可选的 MCP 访问

选择 JSON 试配文件后，软件在本机检查模板。确认后仅监听匹配的接口一次，不安装或上传文件。复制适配提示词会使用系统剪贴板。在设备反馈中选择设备后复制时，提示词可能包含数字设备标识、接口类型及报告长度。

MCP 默认关闭。开启后，配置的客户端可以启动主程序的标准输入输出接口，读取匹配的数字接口信息、查询内置模板或回放客户端提供的样本。固定电量查询和分步采集每次都需要本机确认。此入口仅返回数字标识、电量、充电状态、步骤和传输计数等结果，原始采集帧用完即清。客户端可按其自身设置向外部服务传输信息。关闭开关后拒绝后续请求，不会撤回已经提供给客户端的信息。

### 手动检查设备适配库

仅在您主动检查设备适配库时，程序才会从 GitHub Container Registry 匿名获取签名数据包。GitHub 及其下载服务会处理 IP 地址、应用版本等必要的请求信息。程序不发送设备清单、序列号、电量或反馈内容。确认安装后，设备包保存在本机缓存中，供离线使用及故障回退。检查和安装都不需要登录 GitHub。详情请参阅 [GitHub 隐私声明](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement)。

### 微软商店更新与评价

商店安装版每日第一次启动时通过 Windows `StoreContext` 官方接口查询可用更新；网络或商店服务暂不可用时进行有限的延迟重试。查询不会自动下载或安装。更新提示只在应用首页显示，下载和安装均需您主动确认；安装前保存本地设置和电量历史。绿色版与模拟设备模式不会自动检查。

更新查询、下载和安装由 Windows 与微软商店处理必要的应用身份、包版本、授权及连接信息，遵循[微软隐私声明](https://privacy.microsoft.com/privacystatement)。应用不会向更新服务附加外设诊断、外设唯一标识、个人设置或电量历史，不接入第三方自动更新服务。更新说明通过商店产品页查看。

评价完全自愿。仅在您点击评价按钮后打开微软商店官方评价页面，评分和评论由微软商店处理；应用不读取、保存或验证您的评价，也不以评价作为功能使用条件。

### 主动反馈

您可以选择问题类型、设备、说明和最多三张截图，并决定是否附带诊断摘要。自动生成的诊断仅包含应用及系统版本、设备原始型号、VID/PID、类型、连接、电量、适配后端及接口与查询摘要，不复制序列号、设备路径、个人路径、用户别名、个人配置或日志原文。即使关闭诊断，提交仍包含应用版本、所选设备基本信息和您填写的内容。

配置了反馈服务的版本通过 HTTPS 将所选内容发送到 X-Battery 自有反馈中继，由中继在 `youmikk/X-Battery` 仓库创建公开 GitHub 议题。问题描述、附带的诊断、截图和后续补充回复会公开展示。请勿在描述中填写您不希望公开的信息。

截图保存在反馈服务的私有 Cloudflare R2 存储桶，通过服务提供的公开图片链接显示在 GitHub 议题中。任何获得议题或图片链接的人都可以查看截图。图片不会重新编码，也不会自动清除画面中的个人内容或图片元数据，请在提交前自行检查。GitHub 和浏览器可能缓存公开内容。

回复密钥由客户端随机生成，用于查看和补充这份反馈。服务端只保存密钥的 HMAC 摘要，不将密钥写入 GitHub。反馈服务保留请求摘要、议题关联和去重记录，以处理网络中断和避免重复提交；限流使用 IP 地址的 HMAC 摘要，不在应用记录中保存原始 IP。承载服务的 Cloudflare 和 GitHub 会在提供网络服务时处理必要的连接信息，适用其各自的隐私政策。

未配置反馈服务的版本会明确提示，并提供复制内容及浏览器提交入口。浏览器提交由您自己的 GitHub 账号完成，截图需要手动添加，不会生成应用内反馈历史。应用不会转发到其他项目的反馈服务，也不会在后台自动检查回复。

### 保留与删除

启用开机自启时，绿色版使用当前用户的启动项，商店版使用 Windows StartupTask。您可以在设置中关闭，不需要管理员权限。

您可以随时删除本地数据。商店版数据由 Windows 管理；绿色版数据、自定义目录和导出的备份可能需要手动删除。删除本地反馈历史会移除回复密钥，无法再用该记录在应用内补充反馈；不会删除已公开的 GitHub 议题、评论或截图。

已提交及结果待确认的截图保留，以便查看议题；失败上传或明确被拒的提交，其已存截图在 24 小时后清理。需要删除公开反馈或截图时，请联系项目维护者；GitHub、浏览器和其他外部缓存不保证即时删除。若另外主动分享本地日志或备份，请先检查并移除序列号、个人路径等内容。

本政策更新时会修改上方日期。有关隐私的问题可通过 [GitHub issues](https://github.com/youmikk/X-Battery/issues) 联系。

## English

X-Battery is a local Windows application for monitoring peripheral batteries and changing supported mouse settings. Normal battery monitoring and device settings work offline. Store installations silently check Microsoft's official update service on the first launch each day. The app connects to the feedback service only when you submit feedback, add information, or check maintainer replies. It includes no background telemetry, advertising, or automatic crash-reporting service.

Through Windows HID and system interfaces, the app reads information such as model, connection status, battery level, firmware, and device-provided serial numbers. It changes supported settings when you request an operation. Unique identifiers such as serial numbers are used locally to distinguish devices and store preferences; they are not included in automatically generated feedback diagnostics.

### Local data

The following data stays on your computer:

- Settings, language, theme, tray selection, device names, and device type preferences. The default settings file is `%APPDATA%\rog-mouse-ctl\settings.ini`.
- Battery history for charts and runtime estimates, at `%LOCALAPPDATA%\rog-battery\history.tsv` by default. Timestamps, levels, charging state and precision are stored separately by local device key, without custom device names. Each device retains up to 2,000 samples from the last 48 hours.
- A device snapshot cache, at `%LOCALAPPDATA%\rog-mouse-ctl\snapshot.cache` by default.
- A Store update check record, at `%LOCALAPPDATA%\rog-mouse-ctl\store-updates.json`, containing only app and package versions, daily attempt and last successful check dates, update availability and the day's postponement flag. It contains no device data or account credentials.
- Diagnostic and tray logs, which may contain error messages, device status, or local paths. They are not uploaded automatically.
- Device configuration backups you explicitly save, and records of custom storage locations.
- In-app feedback history, requests awaiting confirmation, and reply keys, encrypted with Windows DPAPI in `feedback-history.dat` in the settings directory and protected for the current Windows user. Reply keys are not written to logs, diagnostics, or public issues.

Software issues can be submitted through in-app feedback, with an optional privacy-safe diagnostic summary. Command-line reports such as `device-report` remain available; local logs and exported reports are not uploaded automatically.

### Local trials and optional MCP access

The app checks trial JSON locally. After confirmation it listens once on the matching interface without installing or uploading the file. Copying a setup prompt uses the system clipboard. When copied from device feedback with a selected device, it may include numeric device IDs, interface types and report lengths.

MCP is off by default. When enabled, a configured client can start the app's standard input/output interface to inspect matching numeric interface data, look up built-in models or replay a sample the client supplies. A fixed battery query or guided capture requires local confirmation each time. These two operations return numeric identifiers, battery and charge status, step or transfer counts. Raw captured frames are discarded after use. Clients may send results to external services according to their own settings. Disabling access blocks subsequent requests and cannot recall previously shared data.

### Manual device library checks

Only when you request a device library check does the app fetch signed data from GitHub Container Registry anonymously. GitHub and its download services process request information such as the IP address and app version. The request excludes device lists, serial numbers, readings and feedback. When you confirm installation, the app caches the pack locally for offline use and recovery. No GitHub sign-in is required. See the [GitHub Privacy Statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement).

### Microsoft Store updates and reviews

Store installations query available updates through the official Windows `StoreContext` API on the first launch each day. Temporary network or Store failures receive a limited number of delayed retries. Queries do not automatically download or install anything. Update reminders appear only on Home; downloading and installing require your confirmation, and local settings and battery history are saved before installation. Portable and simulated-device modes do not check automatically.

Windows and Microsoft Store process the app identity, package version, licensing and connection information needed to check, download and install updates, under the [Microsoft Privacy Statement](https://privacy.microsoft.com/privacystatement). The app does not attach peripheral diagnostics, peripheral unique identifiers, personal settings or battery history, and uses no third-party automatic update service. Release information opens the Store product page.

Reviews are entirely optional. The official Microsoft Store review page opens only when you click the review button. Microsoft Store handles ratings and comments; the app does not read, save or verify your review, and no feature depends on reviewing.

### Feedback you choose to send

You can select an issue category and device, write a description, attach up to three screenshots, and choose whether to include a diagnostic summary. Automatically generated diagnostics contain only app and system versions, the original device model, VID/PID, type, connection, battery state, backend, and interface and query summaries. They do not copy serial numbers, device or personal paths, custom device aliases, personal settings, or raw logs. Even with diagnostics disabled, a submission includes the app version, basic details of the selected device, and the content you provide.

Builds with a configured feedback service send the selected content over HTTPS to X-Battery's own relay, which creates a public GitHub issue in `youmikk/X-Battery`. Descriptions, included diagnostics, screenshots, and subsequent replies are public. Do not include information you do not wish to disclose.

Screenshots are stored in the feedback service's private Cloudflare R2 bucket and displayed in GitHub issues through public image links served by the relay. Anyone with an issue or image link can view the screenshot. Images are not re-encoded, and personal content in the picture or its metadata is not removed automatically. Review both before submitting. GitHub and browsers may cache public content.

The client generates a random reply key to access and add information to that feedback. The server stores only an HMAC digest of the key and never publishes it on GitHub. The relay retains request digests, issue associations, and deduplication records to recover interrupted submissions and avoid duplicates. Rate limits use an HMAC digest of the IP address; the application records do not retain the raw IP address. Cloudflare and GitHub process connection information needed to provide their services under their respective privacy policies.

If the feedback service is not configured, the app explains this and offers to copy the report and open browser submission. You submit using your own GitHub account and attach screenshots manually. Browser submissions do not create in-app feedback history. The app does not forward feedback to another project's service or check for replies automatically in the background.

### Retention and deletion

When enabled, startup uses a per-user startup entry in the portable build or Windows StartupTask in the Store build. You can disable it in settings without administrator rights.

You can delete local data at any time. Windows manages Store app data. Portable data, custom directories, and exported backups may require manual removal. Deleting local feedback history removes its reply keys and the ability to use those records to reply through the app. It does not delete public GitHub issues, comments, or screenshots.

Screenshots for completed submissions and submissions awaiting confirmation are retained so issue links continue to work. Stored screenshots from failed uploads or explicitly rejected submissions are cleaned up after 24 hours. Contact the project maintainer to request removal of public feedback or screenshots; immediate deletion from GitHub, browsers, or other external caches cannot be guaranteed. Before separately sharing local logs or backups, remove serial numbers, personal paths, and other information you do not wish to disclose.

The date above changes when this policy is updated. For privacy questions, use [GitHub issues](https://github.com/youmikk/X-Battery/issues).
