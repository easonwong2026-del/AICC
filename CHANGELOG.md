# Changelog

[English](CHANGELOG.en.md)

## 2.16.0 - 2026-12-02

### 全新「棱镜」应用图标（#136，关闭 #135）

- 换用蓝色「棱镜」图标，1024 × 1024 素材随仓库维护在 `macos/branding/AICC-Prism.png`；打包改为从该 PNG 生成 10 档 `AppIcon.icns`（16–1024，含 Retina），重复构建字节一致，缺 `sips`/`iconutil` 时明确报错而不是退回旧的单色占位图。
- 16 / 32 px 与浅色、深色背景已离屏核对；Finder / Dock 观感留待安装确认。

### 更新包应用内下载与 SHA-256 校验（#137）

- 设置 → 常规 → 关于与更新：清单带 `sha256` 时「下载安装包」改为应用内下载，显示进度、可取消；完成后用 CryptoKit 流式校验哈希，不匹配即删除并引导到 Release 页面，校验通过才在 Finder 中定位 DMG。
- 仅允许 HTTPS 与受信任主机（含 GitHub CDN 重定向），单包上限 200 MB 且按实际字节计数；`sha256` 在清单解码阶段校验 64 位十六进制格式。
- 退出或取消会清理临时文件，重复点击不会并发下载。

### 发布说明

- 自本版起不再内置 Python 运行时，桥接统一为 Rust `aicc-bridge`；v2.15.1 发行说明里的「内置 Python 3.14」只描述上一个发行件。

## 2.15.1 - 2026-11-27

### 控制台交互修复与 Magpie 401 兜底优化（#132）

- **账号详情页折叠区整行可点击**：新增 `ConsoleDisclosureSection` 替换全部 6 处 macOS 原生 `DisclosureGroup`（`授权详情`、`奖励`、`账号信息`、`配置详情`），点击标题文字或整行均可顺滑展开/收起，并带悬停高亮与旋转箭头。
- **一键补齐自有授权入口**：当账号仅有 Magpie 借用授权时，在「授权详情」内和旅行异常提示条上直接提供「添加自有授权」入口。
- **Magpie 401 令牌未更新兜底与明确引导**：自动旅行遇到 401 重同步后若 Magpie 文件里的令牌与刚被拒绝的令牌完全相同，存在可用自有授权时立即无感兜底切换；否则返回清晰中文提示（说明需在 Magpie 重新登录或添加自有授权），不再只显示原始 HTML 401 报错。

## 2.15.0 - 2026-11-26

### 应用内更新检查正式上线（#131）

- **更新引擎安全与可靠性加固**：`UpdateInfo` 改为前向兼容解码（预留 `sha256` / `releaseSummary`，忽略未来扩展键）；联网前先校验本机版本，同时比较 SemVer 与同版本号 `build`，并根据 `minimumSystemVersion` 校验 macOS 系统兼容性；`URLSession.bytes(for:)` 流式上限检查防止超大响应占满内存；重定向与响应强制 HTTPS + 受信任 GitHub/配置域名；`AICC_UPDATE_MANIFEST_URL` 环境变量覆盖仅限 `#if DEBUG`；SemVer 2.0.0 严格拒绝预发布数字前导零，并通过 Swift 6 严格并发零警告编译。
- **设置页、主控制台与菜单栏三端联动**：设置页「常规 → 关于与更新」展示当前版本与 Build 号、24 小时静默自动检查开关、一键检查更新/下载安装包/查看更新说明/忽略此版本；菜单栏新增「检查更新…」及新版本动态入口与 tooltip；主控制台侧边栏展示温和的内联新版本提示条。
- **发布与 CI 护栏**：新增 `scripts/validate-update-manifest.sh` 接入 CI；`scripts/release-publish.sh` 改为动态读取 `Info.plist` 中的 `LSMinimumSystemVersion`；`UpdateServiceTests` 扩充至 21 个单元测试。

### 稳定性、内存与安全泄漏治理（#127、#128、#129、#130）

- **WorkBuddy 临时登录态恢复修复（#128）**：轮换恢复成功时正确结清遗留临时恢复标记并增加 UID 不匹配保护，避免本地已有授权登录账号时仍被误标为「临时登录」。
- **全栈资源与内存泄漏修复（#129）**：清理 macOS 端管道 `readabilityHandler`、请求超时 `DispatchWorkItem`、退出时定时任务与子进程、`URLSession` 代理循环引用、登录弹窗定时器和二维码重复生成；修复 Rust `account-worker` 会话内存无界增长、HTTP 客户端重复创建、异常中断状态锁残留与明文切换快照未清理问题；修复 Python `server.py` 慢客户端阻塞 TLS 握手与锁句柄泄漏。
- **代码清理与测试恢复（#127、#130）**：拆分 Rust `handlers` 模块并消除全部编译警告；清理废弃脚本、过期 fixture 与死代码；在 `Package.swift` 中恢复 36 个被跳过的 Swift 单元测试，限制 `widget-health.log` 日志体积。

## 2.14.1 - 2026-11-26

### 修复与打磨（#124、#125）

- **夜间轮换空闲探测修复（#124）**：`ioreg` 改为先窄查 `IOHIDSystem`、拿不到再回落 `ioreg -l`（绝对路径 `/usr/sbin/ioreg`），解决 macOS 26/27 下始终判「读不到空闲」导致轮换全部 `skipped` 的问题。
- **借用授权过期镜像修复（#124）**：`sync_mirror` 选中 Magpie 授权时现读 `plugin-auth.json` 的 `expires`，仅同步到期时间，避免 Magpie 续签后界面仍显示「已过期」。
- **10 分钟静默刷新与状态机收口（#125）**：引入 `ConsoleAccountsRefreshCoordinator` 与前台 10 分钟自动只读调度器，严格区分 `lastSuccessAt` / `lastAttemptAt` / `lastError`，防并发与忙循环，页头显示「账号更新于 HH:mm」。
- **授权行一致性与缓存优化（#125）**：授权列表与总览汇总统一对齐借用授权动态状态（含小数秒 ISO 8601）；`account-worker` 新增 `MagpieLoginsCache` 单次 RPC 复用读取；补充侧边栏异常微计数、快捷键（`⌘R`/`⌘,`/`⌘1~4`）与悬浮反馈。

### 墨水屏 APK（1.2.8 / #126）

- **双模式界面重构**：支持「瑞士网格」（双焦点低额卡 + `2×2` 多服务商网格，第 1 页去同质化优先展示不同服务商，一屏 6 张卡）与「桌搭时钟」（超大等宽时钟 + 低额提醒胶囊 + `2×2` 核心卡）一键切换。
- **详情页与触控导航**：点击任意卡片直达单账号详情页（顶部对齐 + 通栏进度条 + 积分标签中文去重），底栏提供 `‹ 上一页` / `下一页 ›` / `⚙`；离线态在顶栏显示反白 `OFFLINE` 胶囊与虚线重试横幅。
- **设置弹窗升级 & 正式签名发布**：实线高对比输入框、合并发现按钮、TLS 1.3 指纹显示与布局/排序/服务商筛选；APK 升至 `1.2.8-eink-v2`（`versionCode 14`，`CN=AICC Release` 签名），含 LAN HTTPS + SPKI Pinning，已在 POKE4S 真机验收。

## 2.14.0 - 2026-11-22

### 界面 V5 与菜单栏（#115–#121）

- **主控制台 UI V5 重做**：统一设计系统与四页导航（总览 / AI 账号 / 额度看板 / 任务中心），新增独立设置中心（#118）与自动计划中心（#119），收口刷新入口并对齐按状态驱动的签到/复查/登录动作（#120）。
- **常驻菜单栏图标（#121）**：提供「打开主控制台 / 设置… / 退出 AICC」，解决无 Dock 图标模式下无法退出与唤起的问题。

### WorkBuddy 夜间账号轮换（#113）

- **定时轮换多个账号，结束时回到最初那个**：22:30 登录 A → 依次切 B、C、D →
  07:00 恢复 **A**（不是 C）。本轮最初的登录态单独存一份快照，不依赖"上一站"。
- **默认关闭**，只有显式打开才动客户端；窗口、星期、参与账号、停留时长都可配；
  支持跨午夜、一天最多一轮、错过开始时间不补跑。
- **两种授权**：自有长期授权（切前真的探一次，401 就跳过并要求重新授权）；
  Magpie 临时授权（现读文件、只取 access、剩余时间不够覆盖停留就跳过）。
- **不覆盖用户**：轮换期间手动换号会立即停止计划；恢复时若当前登录不是本轮目标，
  默认拒绝而不是静默覆盖。
- **只取证不造假**：切换前后各查一次只读活跃状态，与"切换成功""授权有效"分开显示；
  不伪造活跃事件。
- 调度器活在 AICC 的账号助手进程里，**AICC 退出或 Mac 休眠时不执行**，界面如实说明。
- 数据库迁移至 v29（`workbuddy_rotation_plan` / `run` / `step`）；新增 7 个 RPC 与预演模式。

### 安装与自愈（#123）

- **确认 `/Applications` 与 `~/Applications` 均受支持**，定位首次启动卡住的根因为未公证隔离属性触发的 Gatekeeper 等待，DMG 内附 `安装说明.txt`。
- **小组件自愈改认 Bundle ID + 主二进制 cdhash**，避免双副本环境下误修旧包；失败时不再误写完成标记。

## 2.13.0 - 2026-11-18

### 成长中心 · 奖励

- **三档连登奖励可查可领**：账号详情新增「奖励」区块，展示 7 / 14 / 28 天档位状态、
  抽奖次数、补签卡余额与可补签日期（数据来自 `growth.rewards.status`，只读）。
- **三个写动作接线并加护栏**：抽奖 / 兑换 / 补签，统一走
  「实时余额预览 → 二次确认 → 本地账本 → 只发一次请求 → 回查服务端」。
  结果未知只能「回查」，不会自动重发；账本读不到时显示"无法确认"，不显示 0 条。

### 成长中心 · 活跃

- **四账号成长活跃看板**：总览页显示今日活跃、今日签到、连登天数、下一档还差几天与
  最近 7 天活跃天数；每账号 2 个成长 GET，必要时 1 次只读语义 POST（签到状态）。
- **签到与活跃分开算**：签到结论分「已签（本地）/ 已签（服务端）/ 未签到 / 签到失败 /
  未确认」，本地记录只认存储层的 `claimed` / `already`；本地已确认时不发任何查询请求。
- **七种诊断各带动作**：`active` / `checkin_only` / `checkin_unverified` / `inactive` /
  `stale_stats` / `unknown` / `needs_auth`。未知不催人，延迟不催人，授权问题提示重新授权。
- **不伪造活跃**：不模拟客户端、不批量发对话、不做"一键活跃"；需要活跃时只提醒去官方
  客户端真实使用一次，回来后刷新回查。

### 可靠性

- 活跃判定补 45 组组合矩阵、跨日、离线、401/网络失败、多账号归属、连登只取服务端、
  连续刷新无写操作、debug 探针只在开发构建注册等回归。
- 签到状态查询只有 404 才换路径；401/403/429/5xx/超时都不重试、不刷令牌、不发签到写请求。

### CI

- 按路径过滤 + 并发取消，PR 全量检查墙钟从约 15 分钟降到约 7 分钟。

## 2.12.2 - 2026-10-27

### macOS

- **修复桌面小组件整块纯黑**：桥接把运行数据写进了 App 包内部的 `Contents/Resources/Server/data/`，
  ad-hoc 签名是逐文件哈希，多出 `host_id` 与 `magpie_last_success.json` 之后
  `codesign --verify --deep --strict` 报 `a sealed resource is missing or invalid`。seal 一坏，
  macOS 就不再登记 Widget 扩展（chronod 注册表里查不到），桌面只剩系统画的空壳黑框，没有任何文字。
- **根因**：`EINK_DATA_DIR` 未设置时 `collectors/magpie.py` 退回「脚本同级 `data/`」，安装态下就是 App 包。
  现在解析结果只要落在任意 `.app` 内部就强制改道 `~/Library/Application Support/AICC-Dashboard/data`
  并记一行 stderr；源码目录仍用 `./data`，显式指定仍优先。
- **升级后自愈**：构建号变化后的首次启动会递归清掉自身 bundle 的 `com.apple.quarantine`、
  `pluginkit -a` 重新注册扩展、重启 `chronod`，每步写一行 `~/Library/Logs/AICC-Dashboard/widget-health.log`。
  只动自己的扩展和用户级 `chronod`。
- **修复升级后 App 卡死**：桥接密钥原存在登录钥匙串条目里，ACL 绑定签名身份；ad-hoc 重建后 cdhash 变，
  `SecItemCopyMatching` 会等一个 `LSUIElement` 应用无法显示的授权框，App 于是永久卡在启动阶段。
  密钥改存 `~/Library/Application Support/AICC-Dashboard/bridge-token`（0600），旧条目只在迁移时读一次
  且带 2 秒硬超时。
- **发版自检**：`validate-widget-bundle.sh` 新增「bundle 内不得存在 `Server/data`」与
  「`codesign --verify --deep --strict` 必须通过」两条断言；`smoke-test-bundled-server.sh`
  新增「在 `.app` 内不带 `EINK_DATA_DIR` 启动服务器，断言不写进 bundle」。
- **测试**：`tests/test_magpie.py` 新增 `DataRootTests`（5 项）；`WidgetInstallationTests`（6 项）覆盖
  App Translocation 路径判定。

### 文档

- 两份 README 补充「小组件纯黑」与「升级后空白」两种故障的区分和排查命令。

## 2.12.1 - 2026-10-26

### 墨水屏 APK

- **修复「配对了却不显示数据」**：发现流程不带凭据探测，会把候选标成需要配对；随后带 token 复探虽然取到了快照，
  却没有清掉这个标记，App 于是丢弃刚拿到的数据并要求重新配对。IP 变化、路由器重启、单次轮询超时都会走到这条路径。
  复探成功现在会清除标记。
- **修复刷新永久停摆**：刷新中的互斥标志只在成功路径复位，任何意外异常都会让它一直为真，之后再也不刷新。
  改为在 `finally` 复位。
- **修复启动瞬间的「Magpie 暂无额度」**：桥接要等第一次读 Magpie 回来才有数据，落在这个窗口里的刷新会把空快照画满屏，
  然后干等一整个刷新周期。空结果现在 15 秒后重试，最多 4 次。
- 新增 `reProbeWithStoredCredentialClearsPairingFlag` 单测；APK 版本 `1.2.7-pencil-home`（versionCode 13）。

### 构建与文档

- `scripts/release-publish.sh` 的仓库地址与清单里的链接改从 `remote.origin.url` 解析，fork 不会把包传到上游。
- 两份 README 的版本号与实际发布对齐。

## 2.12.0 - 2026-10-26

### macOS

- **新增 AICC 看板小组件**（large）：四页自动轮播 —— 总览（成功率环、调用、错误、最低剩余、今日 Token）、
  请求（最近模型、状态、延迟、平均 TTFT、今日 Token、最近三条请求）、会话（30 天会话数、总 Token、估算费用、
  最常用模型）、上下文（缓存命中率与 token 构成）。
- 看板页脚新增 `‹` / `›` / `⟳` 三个控件：手动翻页停住 5 分钟并显示"手动"，`⟳` 立即读 Magpie；
  不点则回到自动轮播。控件走 `aicc-widget://board/next|previous` 深链交给主机 App 投递翻页请求
  （桌面小组件的 `Button(intent:)` 需要 Xcode 生成的 App Intents 元数据，手工打包下点击会被系统静默丢弃），
  代价是点一下会短暂唤起 AICC。
- 看板排版重做字号层级：正文改用固定点数（原先从 480 网格缩放后落到 9pt 下限），卡片小标题、最近请求行、
  页脚与摘要整体放大一级；页脚固定在底边，翻页时控件不再位移。浅色模式下卡片补了 1px 描边，
  未连接时状态改为灰色、成功率环留空。
- 额度小组件最小字号从 8 / 8.5 提到 9 / 9.5。
- 数据直接读 Magpie 的 `/v1/magpie/usage` 与 `/v1/magpie/usage/requests`，用量 60 秒缓存；
  指标口径与 [peterroe/magpie-usage-display](https://github.com/peterroe/magpie-usage-display) 一致。
- 深色 / 浅色两套配色，dark 沿用参考项目的 AMOLED 色值；macOS 26 变暗态单独适配。
- 看板可读性再调：区块标签 / 卡片标题 / 请求行 / 页脚整体上调一档（正文 11→12pt），大数字不动；
  页脚控件 22→27pt 并换成更亮的底色与可见描边，"手动"改为琥珀色胶囊徽章；总览环形与右侧卡片等高、
  会话页把「最常用模型」提到卡片下方，消掉页面中部的空洞。
- 新增 `scripts/smoke-test-board-visual.sh`（33 张离屏渲染）与 `UsageModelTests`（7 项解析测试）、
  `BoardCommandTests`（翻页请求的投递与幂等语义）。

## 2.11.0 - 2026-10-21

### 通用额度

- **不再只认 Codex**：数据契约升到 `schema_version: 3`，保留 Magpie 返回的任意服务商、任意窗口名；`subscription` / `plan` / `balance` 三类全部支持，取消 `provider == "codex"` 过滤与 `five_hour` / `weekly` 写死映射。
- **按真实语义展示**：服务商自己的 `display` 优先，其次剩余百分比，都没有就显示未知；余额不换算成百分比；没有重置时间不推算。积分类窗口只报**剩余**（`4650 积分`，`共 4727`），不再出现「已用 / 总量」。
- **账号匿名**：展示快照、缓存与日志只保留稳定匿名 id 与首字符标签，邮箱、原始账号名与凭据不落盘。
- **桥接**：本机 Magpie 只读接口，新增 `X-AICC-Schema` 版本协商，旧 `codex` 结构仅在 `format=2` 时返回。

### macOS 桌面小组件

- **卡片改为通用额度**：一个账号多个窗口，Small 2 张、Medium 4 张，溢出显示 `+N`；单账号页放大居中。
- **可以选择额度**：设置里新增「选择额度…」，按服务商 → 账号 → 窗口勾选，勾选顺序即显示顺序；窗口被上游改名导致勾选失效时跳过而不是整块空白。
- **配色**：每个服务商一个色相（Codex 蓝、WorkBuddy 绿、Antigravity 紫…），未知服务商用 id 哈希取色；剩余 ≤15% 进度条转琥珀。
- **两处真问题**：取数改为「先读缓存（`?kept=1`）并落盘，再刷新」，刷新失败不再让整块回退占位符；适配 macOS 26 的 accented（变暗）渲染，卡片改为半透明白 + 不透明白字，不再出现白块吞字。

### 墨水屏 APK（1.2.6）

- **整屏重做**：总览页 = 焦点卡（自动选剩余最少的窗口，超大数字 + 上标单位 + 粗进度条 + `2 时 34 分后重置`）+ 三行摘要；窗口 ≥3 的账号另有详情页，平铺全部窗口，同名窗口用 pool 区分（`7 天 · Gemini`）。
- **修掉旧版排版问题**：分隔线压住「重置」文字、44pt 与 18pt 基线错位、`+5 个窗口` 无法展开、缺少总量、`重置 未知` 重复三次、框内框外双页脚、品牌 `AI COMMAND` 与 AICC 不一致。
- **单位中文化**：`credits → 积分`、`5 hours → 5 小时`、`7 days → 7 天`。

### 版本

- AICC 2.11.0，macOS Build 16；APK 1.2.6（versionCode 12，与既有安装同一证书，可直接覆盖升级）。

## 2.10.2 - 2026-10-04

### macOS

- **修复桌面 Widget 停止同步**：主程序与小组件扩展都编译配置和刷新 Intent，并分别打包与实际 Swift 类型匹配的 App Intents 元数据，修复系统按主程序身份恢复既有配置时找不到 Intent 的问题。
- **构建回归检查**：同时验证两个包的配置参数、指标枚举、后台刷新与二进制类型；新增缺少主程序元数据和类型标识错配的失败回归，避免扩展包检查通过而桌面无法刷新。
- **版本**：AICC 2.10.2，macOS Build 15；保留既有 Widget 实例配置，Android 版本不变。

## 2.10.1 - 2026-10-01

### macOS

- **桌面 Widget 重设计**：Small 两卡与 Medium 四格采用等宽等高布局、原生圆角底色和统一数字层级，支持浅色／深色及中英文。
- **信息精简**：去掉冗余 AICC 标题、正常状态点和 W 前缀，隐藏已满的次级 5h 额度；活动账号通过字重区分，手动刷新移至右下角。
- **异常与回退**：保留不足的 5h 百分比、缓存、不可用及登录提示；多账号缺少周额度时明确回退到 5h，异常摘要不显示原始诊断码。
- **验证**：视觉检查覆盖 364 种组合，并检查卡片边界对称；将现有视觉检查加入 Swift CI。
- **版本**：AICC 2.10.1，macOS Build 14；Android 版本不变。

## 2.10.0 - 2026-09-30

### macOS

- **OpenCodex Account Pool**：读取完整 Codex 账号池，保留每个账号的独立 Weekly / 5h 额度、重置时间、Reauth 和缓存状态；pinned 模式优先显示活动账号，auto 模式保留源顺序且不伪造活动账号。支持 `AICC_CODEX_SOURCE=auto / opencodex / app-server`，自动模式检测到 OpenCodex 后不会因临时失败切回旧版单账号源。
- **强制刷新与缓存恢复**：手动刷新强制更新账号池额度，并发请求共用采集任务；超时或失败保留最近成功账号池并明确标记 stale。启动时使用常规采集，旧 `codex app-server` 模式与账号池缓存隔离，并修复额度请求 ID 登记竞态和重复请求。
- **Dashboard 信息层级**：保留 Codex 主额度视觉，支持单账号全宽、双账号双列、多账号双列 Grid；新增“自动 / 1 / 2 / 全部”显示偏好，标题显示真实池规模。紧凑多账号卡片隐藏 Reset，单账号保留完整 Weekly Reset；Google 保持 Weekly / 5h 紧凑进度条，WorkBuddy / DeepSeek 降为辅助状态卡，正常时不再显示秒级时间或重复在线文字，异常时显示明确状态。
- **OpenCodex 控制区**：合并重复品牌文案，压缩状态、开关与仪表盘入口，保留原有启停与打开逻辑。
- **Widget 多账号一致性**：保留 Small 两指标、Medium 四槽位的独立实例配置；使用完整账号池和统一 resolver，pinned 显示活动账号，auto 显示自动模式。通过共享 snapshot 传递显示账号偏好，刷新后保留设置，兼容旧快照；数据层保留 Reset，展示层按空间简化，Google / WorkBuddy / DeepSeek 遵循同一紧凑层级。
- **本地化与回归**：补齐中英文账号显示及 Widget 文案；覆盖账号池、显示模式、Reauth、0%、未知值、缓存和共享偏好回归，修复 flake8 格式错误，CI 五个 job 全部验证。
- **版本与分发**：AICC 2.10.0，macOS Build 13。沿用 v2.9.0 的 ad-hoc 签名方式，未经 Apple 公证；需要 macOS 14+、Apple Silicon 和 Python 3.10+，DMG 不含 Python 解释器。

### Android / Poke4S

- Android 源码与行为未变，继续使用 v2.9.0 已发布的 `AICC-Poke4S-1.2.6.apk`（`1.2.6-pencil-home` / versionCode 12），本次不重复发布 APK。

## 2.9.0 - 2026-09-28

### macOS

- **桌面 Widget 独立实例自定义 (Per-widget Customization)**：全面升级 macOS Widget 为 `AppIntentConfiguration` 与 `AppIntentTimelineProvider` 原生配置体系，继续保持 `com.aieink.dashboard.menubar.widget` 唯一标识，兼容 2.8.0 已有 Widget 无缝升级；支持用户在桌面右键 Widget → 编辑“AICC”选择每个实例展示的指标（Small 支持 2 项指标，Medium 支持 4 项槽位指标）。
- **统一轻量展示层与自适应卡片**：建立 `WidgetMetricOption` 与 `MetricCardView` 统一展示层抽象，提供配额卡片（Codex / Google）与余额卡片（WorkBuddy / DeepSeek）自适应布局；支持确定性防重复规范化机制与优雅 fallback，默认配置 100% 保持 2.8.0 原有视觉体验。
- **完整国际化与测试覆盖**：新增主要指标/次要指标/左上/右上/左下/右下及各项品牌本地化资源；新增 AppIntent 配置编码恢复、重复正规化、缺失/陈旧/离线降级等测试，以及全覆盖自动化视觉回归。
- **后端生命周期加固**：Codex worker 异常退出后自动恢复；连接超时与健康、就绪状态处理更稳健，并修复内置服务的生命周期问题。

### Android / Poke4S

- Poke4S 多次广播并收集全部发现回复，对每个候选验证 AICC 健康与状态接口；旧地址失效时自动迁移到已验证的新地址，多台健康服务器时提供选择。
- 服务端发现回复保留旧字段，并增加协议、稳定主机 ID、实例 ID、主机名、平台和版本；旧客户端继续可用。
- 离线缓存始终明确显示 OFFLINE；保留 Google 额度卡片。BOOX 固件拒绝应用主动亮屏，透明屏保仍为静态画面，持续显示最新额度需使用常亮模式。
- **版本**：AICC 2.9.0，macOS Build 12；Android `versionCode` 12、`versionName` `1.2.6-pencil-home`。

## 2.8.0 - 2026-09-13

- **Google 额度支持与重构**：新增 `collectors/google.py`，统一解析 OpenCodex 的 `Gem (Weekly)` 与 `Gem` 额度窗口；采用 Weekly 周额度作为主视觉指标（大字号百分比与进度条），5 小时额度作为次级辅助指标，两窗口配对各自独立的重置时间；当 5 小时耗尽时以红色醒目提示，无周额度时明确降级提示“Google 5小时额度”。
- **桌面小组件全面集成 Google 额度**：macOS Small 与 Medium 双尺寸 Widget 原生支持 Google 额度展示，与 Codex 保持一致的信息层级与设计语言；优化排版间距与紧凑排版，彻底避免“缓存/Cached”标签挤压截断标题。
- **数据流与快照一致性保证**：统一通过后端 `server.py` 与 `services/collector_manager.py` 供给数据并纳入 `display_revision` 版本控制；移除 `OpenCodexController` 中冗余的私有额度轮询链路，Menu bar 与 Widget 严格共享 `WidgetDisplaySnapshot`，支持离线缓存与故障安全降级。
- **DeepSeek 稳定性与容错增强**：支持保留 last-known-good 余额；在网络波动、超时、DNS/TLS 解析异常或 API 临时返回错误时不再直接清空已有余额，而是安全标记为 stale/cached 状态，待网络恢复后无缝恢复 fresh/live。
- **并发强制刷新与生命周期隔离**：重构 `CollectorManager` 刷新调度，合并并发传入的多次 force refresh 请求，避免突发多次拉取；引入 generation 周期隔离，确保超时后的新 force generation 能够正确接管，避免迟到的过期结果污染最新状态。
- **版本**：AICC 2.8.0，macOS Build 11；Android/Poke4S 保持稳定的 `1.2.5-pencil-home` / versionCode 11。
## 2.7.1 - 2026-08-29

- **macOS Widget 重设计**：中尺寸 Widget 改为适合横向尺寸的左右布局；Codex 每周额度成为主视觉指标，居中展示大字号百分比与真实进度条、重置时间和 5 小时额度；WorkBuddy 积分与 DeepSeek 余额作为右侧次级指标对称排布。
- **Widget 信息收口**：删除中尺寸顶部冗余标题、底部更新时间、以及缓存年龄和连接状态等辅助文字；服务异常时保留稳定占位，不把诊断和错误信息暴露到桌面；右上角保留轻量化刷新按钮。
- **Widget 兼容性**：保留手动刷新、15 分钟 timeline、last-success 缓存与 stale fallback；向下兼容 2.7.0 保存的旧 Widget 快照缓存。
- **macOS runtime 收口**：正式安装统一使用 DMG App + SMAppService + ServerManager + bundled Python Server；退休 legacy LaunchAgent production runtime，并保留精确安全的一次性旧服务迁移。
- **版本**：AICC 2.7.1，macOS Build 10；Android/Poke4S 继续使用独立的 `1.2.5-pencil-home` / versionCode 11。

## 2.7.0 - 2026-08-28 (Release Candidate)

- **macOS 桌面 Widget**：新增 WidgetKit 小尺寸和中尺寸 Widget；小尺寸显示 Codex/WorkBuddy，中尺寸显示 Codex、WorkBuddy、DeepSeek 和 System
- **Widget 刷新与缓存边界**：支持手动刷新时间线；AICC App 启动或状态变化时通知 WidgetKit；Widget 只读取固定的 `/api/status`，Server 暂时不可达时保留最近成功数据并标记 stale，首次安装无缓存时显示占位符
- **Codex 额度修复**：按实时 `account/rateLimits/read` 的窗口时长识别 5 小时和 weekly 额度，保留多 bucket、稀疏 weekly 更新和无窗口时长时的旧字段回退
- **运行时收口**：DMG App 的正式本机端点固定为 `127.0.0.1:8765`；内置 Server 的 `aicc-server.log` 和 `aicc-server-error.log` 启动前限制为最多 1 MiB，日志处理失败不影响 Server 启动；App/Server build identity 校验继续防止旧后端复用
- **版本**：AICC 2.7.0，macOS Build 9；Android/Poke4S 继续使用独立的 `1.2.5-pencil-home` 版本

## 2.6.0 - 2026-08-27

- **OpenCodex 更新管理**：可检查已安装 OpenCodex 版本、查看新版本并执行一次性更新；更新后刷新版本和运行状态，运行中的 OpenCodex 更新前会提示可能短暂重启
- **macOS 稳定性**：优化菜单栏和 Settings 行为，保持 System、Codex、WorkBuddy、DeepSeek、OpenCodex 状态显示稳定
- **架构精简**：删除无实际使用价值的旧 Provider、Manifest 和 legacy compatibility 路径，同时保留真实数据采集及 Poke4S/Android `/api/status` 兼容
- **版本**：AICC 2.6.0，macOS Build 5；Android/Poke4S 本版本未变更，正式 Release 只发布 macOS 产物

## 2.5.0 - 2026-07-31

- **动态 Provider 架构（P1）**：新增 Provider Manifest v1 规范化层，所有采集器只负责原始数据，展示层只消费 Manifest；`GET /api/providers`、`GET /api/providers/<id>`、`POST /api/providers/<id>/refresh`、`POST /api/providers/<id>/actions/<kind>` 四个新端点；Action 由后端白名单映射（refresh / reconnect / diagnostics），Manifest 永远不能下发 endpoint、shell 命令、脚本路径或远程 URL
- **安全边界**：Provider ID 严格校验 `[a-z0-9][a-z0-9_-]{0,63}`；Manifest 剥离 Token、Cookie、API Key、WorkBuddy 原始账户对象和 `balance_diagnostic` 内部对象；错误信息截断脱敏；写操作仅限 localhost
- **WorkBuddy 2.4.4 链路冻结**：`127.0.0.1:9223` bridge、主 renderer 选择、DevTools/tdoc/MCP 排除、MessageChannel daemon transport、`auth:getAccountUsage`、`usageLeft/usageTotal/usageUsed/refreshAt`、120 秒自动更新、`force=true`、自动恢复、失败缓存全部保持不变；仅在原始结果外层增加 Manifest Adapter，并新增通道回归测试
- **额度字体与信息层级修复**：Codex Weekly 主数字放大至 30–38pt（进度条加粗、5 Hour 降为次级）；WorkBuddy 积分与 DeepSeek 余额主数字放大至 28–36pt 并与单位分层；新增统一 `DashboardTypography` 设计 Token，主数字按长度自适应且不会退化到小号正文
- **macOS 动态卡片**：新增通用 `ProviderCard`/`ProviderMetricView`/`ProviderStateBadge`/`ProviderActionMenu`，由 Manifest 数组驱动；新增内置 Provider 不再需要专属 Swift 模型、卡片或设置开关
- **设置迁移**：旧 `menuBarShowWorkBuddy`/`menuBarShowDeepSeek` 等开关自动迁移为 `provider_order` + `hidden_providers` 动态集合；设置页支持动态排序、显示/隐藏、单独刷新、诊断与恢复默认顺序
- **示例 Provider**：开发模式（`AICC_DEV_PROVIDERS=1`）内置示例额度 Provider，通过插件式 `manifest()` 接口自动出现在 API、设置页和动态卡片，默认不污染正式界面
- **Android/Poke4S 兼容**：`/api/status` 原字段完全保留，现有 APK 继续正常工作；动态化方案见 `docs/provider-architecture.md`
- **版本统一 2.5.0**：VERSION、PACKAGE.json、Info.plist（CFBundleShortVersionString、CFBundleVersion）同步更新

## 2.4.4 - 2026-07-31

- **真实环境根因确认**：WorkBuddy 5.3.5 的账户菜单实际显示 `5,343.37`，但安装版 2.4.3 的 9223 CDP bridge 未监听，AICC 因而落回旧 `Manual balance`；本机 CodeBuddy CLI 是编码代理 CLI，不提供账户积分读取接口
- **安全余额读取增强**：账户 API 支持积分字段别名；API 字段无效或抛错时继续使用受限 DOM fallback，支持同一行、相邻节点、千位分隔和小数格式
- **诊断可见性**：WorkBuddy 返回安全的 `balance_error_code`/`balance_error`，区分 bridge、renderer、API、菜单触发器、解析和超时错误；不读取或传输认证信息
- **安装版重连修复**：将 `start-workbuddy-monitored.sh` 打包到 `AICC.app/Contents/Resources/Server/macos/`，并在构建与 bundled smoke test 中校验可执行性；仅用户主动重连时启动/重启 WorkBuddy
- **重连通道可靠性**：重连脚本改用进程级退出/启动（不再依赖 Apple Events 自动化权限，避免静默失败），启动后校验 9223 桥和主渲染页面，失败时返回具体错误码；卡片在未连接时显示“设置 → 重连 WorkBuddy”操作提示
- **CDP 目标选择**：优先连接 WorkBuddy 主渲染页面（`renderer/index.html`），避免误连文档/MCP 等内嵌 WebView 导致积分 API 不可用
- **自动修复读取通道**：恢复 2.3.x 的 WorkBuddy 监控行为（原 LaunchAgent，现内置在 AICC 服务器内）：发现 WorkBuddy 已运行但未开放本地桥时，每个进程自动重启一次并带上调试参数；WorkBuddy 未运行时绝不启动，可用 `WORKBUDDY_AUTO_HEAL=0` 关闭
- **版本统一 2.4.4**：VERSION、PACKAGE.json、Info.plist 同步更新

## 2.4.3 - 2026-07-31

- **修复 WorkBuddy 实时积分缓存**：同一 CDP 页面 target 在超过 120 秒后会重新读取余额，不再因为页面会话未变化而永久复用旧值
- **贯通手动刷新**：`POST /api/refresh` 将 `force=true` 传递到 WorkBuddy 采集器，手动刷新会立即绕过采集器缓存
- **安全的失败回退**：CDP 读取失败时保留最近成功积分，并返回连接状态、更新时间、缓存年龄和过期标记；不读取、保存或传输 Token/Cookie
- **跨端显示修复**：macOS 使用千位分隔和小数显示真实积分，显示连接/缓存及最近更新时间；Android/Poke4S 兼容新的状态字段
- **并发保护**：同一时间只允许一个 WorkBuddy 采集任务运行，菜单读取仍只在页面余额不可见时短暂打开并恢复用户菜单

## 2.4.2 - 2026-07-29

- **修复 OpenCodex 登录 Shell 环境**：`ocx ensure` 和 `ocx stop` 现在通过 `/bin/zsh -lc` 执行，确保用户的 `.zprofile`、Homebrew、npm-global 路径和 `CODEX_CLI_PATH` 可用
- **安全的命令注入保护**：检测到的 `ocx` 二进制路径通过专用的 `AICC_OCX_PATH` 环境变量传递，不直接拼接到 Shell 命令字符串中，避免空格、引号等特殊字符导致的注入风险
- **仅影响生命周期命令**：`ocx status --json` 和 `ocx --version` 继续直接执行，无需加载 Login Shell；操作后的状态确认逻辑不变
- **命令构造测试覆盖**：新增 `OCXCommandBuilder` 单元测试，覆盖 `/bin/zsh -lc` 参数、特殊字符路径和受限制的命令集
- **版本统一 2.4.2**：VERSION、PACKAGE.json、Info.plist（CFBundleShortVersionString、CFBundleVersion）同步更新

## 2.4.1 - 2026-07-29

- **OpenCodex 控制简化**：删除 Codex Desktop / ChatGPT 客户端启动和联动功能；AICC 不再启动或监听 codex/chatgpt 应用
- **OpenCodex 真实状态**：状态检测基于 CLI 运行时发现，支持动态端口和仪表盘 URL；面板可见时 8-10 秒轻量检查，面板关闭后停止轮询
- **OpenCodex 控制**：菜单栏显示真实状态（未安装/检查中/已停止/启动中/运行中/停止中），开关反映真实运行状态；新增独立"打开 OpenCodex 仪表盘"操作行
- **移除系统健康面板项**：菜单栏面板和设置中删除重复的系统健康行；Python 后台 `/api/health/*` 接口完整保留用于服务监督
- **移除 Codex 客户端联动设置**：删除三项桌面客户端联动偏好及相关实现
- **移除 Swift 端重复健康轮询**：删除 APIService.startHealthRefresh 和独立 health Task；ServerManager 的 60 秒监督保持不变
- **版本统一 2.4.1**：VERSION、PACKAGE.json、Info.plist 同步更新；About 页面动态读取 CFBundleShortVersionString
- **SwiftPM 核心包**：新增 `macos/MenuBarApp/Package.swift`，支持编译状态模型和 ProcessRunner 并运行单元测试
- **CI 增强**：新增 Swift 核心测试步骤；新增静态引用检查确保已删除符号无残留
- **资源测量脚本**：新增 `scripts/measure-resources.sh`，支持可重复的内存/RSS/CPU/FD 基线测量
- **清理死文件**：删除 main.m.bak、main.m.bak2、build-menubar-app.sh

## 2.4.0 - 2026-07-28

- SwiftUI 进程级单实例保护，防止重复菜单栏入口
- 新增 PythonServiceSupervisor：自动恢复、指数退避、5 次失败熔断
- Provider 统一超时（默认 8 秒）与失败隔离
- 新增 `/api/health/live`、`/api/health/ready` 分层健康状态
- 刷新周期默认 120 秒；菜单栏沿用只读缓存
- 升级脚本增加版本 manifest 校验和健康检查后自动回滚
- 统一 DMG 命名为 `AICC-2.4.0.dmg`
- Developer ID 签名与 Apple Notarization 支持

## 2.3.1 - 2026-07-27

- 修复：`CODEX_CLI_PATH` 环境变量未传递导致 codex_monitor 无法连接 Codex CLI，使用旧 Manual 兜底数据
- 修复：`status.json` 只初始化一次不更新，菜单栏始终显示旧数据；新增 `_periodic_save()` 后台线程每 30 秒持久化收集器数据
- 修复：Python 3.9 下 `mkdir(exist_ok=True)` 无法创建嵌套目录，改为 `mkdir(parents=True, exist_ok=True)`
- 修复：app 启动不再依赖外部 `macos/start-dashboard.sh` 脚本，直接通过 NSTask 调用 python3 server.py
- 移除：旧 LaunchAgent 配置（com.aieink.dashboard / com.aieink.workbuddy-monitor / com.aieink.log-maintenance），服务完全由 app 管理
- macOS: 新增 `BUNDLE_SERVER=1` 构建模式，server.py + collectors + services + web 全部内置到 app bundle

## 2.3.0 - 2026-07-20

- Add a native 128 KB macOS menu bar app for starting, stopping, restarting, and monitoring the local dashboard service.
- Show cached Codex quota directly in the menu bar without triggering a quota refresh or collector run.
- Add a generated monochrome macOS app icon and a reproducible build path (historically `macos/build-menubar-app.sh`, superseded by `build-aicc-swiftui.sh`).
- Add `macos/build-dmg.sh` for a self-contained drag-to-Applications DMG whose bundled server stores runtime data in Application Support and can publish into a separate releases directory.
- Ship Android 1.2.5 Pencil Home UI with the final Poke4S home layout, larger quota typography, corrected reset-credit expiry fallback, and fixed charging status text.
- Document that the menu bar app is built into `dist/mac/AICC.app` first, with `/Applications` installation kept as an explicit user action.

## 2.2.2 - 2026-07-18
