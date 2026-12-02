# AICC · Magpie 多服务商额度伴侣

[English](README.en.md)

AICC 提供 macOS 主控制台、桌面小组件与 Android 墨水屏看板，覆盖 Magpie 全服务商额度以及 WorkBuddy / Qoder 账号管理、每日签到、成长奖励与夜间自动轮换。
其中额度路由与共享额度采集由 [Magpie](https://github.com/yetone/magpie) 负责；AICC 提供轻量化菜单栏入口（打开主控制台 / 设置… / 退出），不启动代理，也不再自带旧版 Codex / DeepSeek 独立采集器。

当前版本 **2.15.1 / macOS Build 30**，见 [Releases](https://github.com/easonwong2026-del/AICC/releases)。
Widget 的 kind 标识、共享设置域与既有实例配置保持不变，升级后不用重新添加小组件。

## 显示什么

Magpie 的额度接口有三种数据类型，AICC 全部支持，且不按服务商写死：

| 类型 | 例子 | 显示方式 |
| --- | --- | --- |
| 订阅额度 `subscription` | Codex 的 `5 hours`/`7 days`、WorkBuddy 的 `Credits`、Antigravity 的 `Gemini · 7 days` | 每个窗口一条，窗口名原样保留 |
| 套餐额度 `plan` | GLM Coding Plan、Command Code 套餐 | 同上，另显示套餐名与到期/续费 |
| 余额 `balance` | API Key / 账户余额与拆分 | 直接显示金额，**不**换算成百分比 |

服务商不是白名单：Magpie 返回什么就显示什么；新装一个社区插件，只要 Magpie 能读到额度，AICC 无需升级适配。
真实窗口名会变（Antigravity 刷新后会从 `Gemini · 7 days` 变成 `Gemini 3.8 Flash (High)`），也会重名，
所以模型里没有 `five_hour`/`weekly` 这种固定字段。

账号标识脱敏：快照只保留稳定的匿名 id 和「首字符 + `***`」的标签，邮箱、原始账号名、错误文本与凭据都不落盘。

逐服务商的验证状态见 [服务商兼容性矩阵](docs/PROVIDER-COMPATIBILITY.md)：**只有 Codex、WorkBuddy、Antigravity 在本机用真实额度验证过**。

## 主控制台

AICC 打开就是一个窗口：左侧四页（总览 / AI 账号 / 额度看板 / 签到任务），右上角齿轮进设置。

- **总览**：服务账号、授权是否正常、今天完成了多少、有哪些要手动处理；平台卡可跳到对应账号。
- **AI 账号**：左侧账号列表 + 右侧详情（基本资料 / 授权来源 / 可用能力 / 更多操作）。
  WorkBuddy 国内版与国际版、Qoder CN 与 International 各自独立；本机 Qoder 配置单独分类，不计入服务账号。
  添加账号只有一个入口：选平台 → 选授权方式（浏览器 / PAT / Magpie 导入）。
- **额度看板**：顶部切换 Magpie 额度与官方账号额度，两套数据不合并、不相加；领取操作只发生在任务页。
- **签到任务**：今日摘要 → 平台 → 任务类型，一次只看一个任务；只读检查与写入按钮分得很清楚。

- **设置中心与自动计划中心**：设置分四类收口在单一窗口；自动计划中心集中管理签到、旅行、成长、Credits 与 WorkBuddy 夜间轮换。

界面规范、设计系统与验收记录见 [主控制台 UI V5](docs/UI_V5.md)，
控制台离屏验收截图可用 `bash scripts/smoke-test-console-visual.sh` 重新生成。

## 桌面小组件

1. 安装候选 AICC App，保持 Magpie 正在运行；默认本机端口为 3425。
2. 桌面右键 → 编辑小组件 → 添加 AICC 小尺寸或中尺寸。
3. 在 AICC 设置里选「显示数量」（自动/1/2/4/全部）与「服务商」（全部或某一个）。
4. 可以关闭 AICC。Widget 直接读取本机 Magpie，不依赖 Python 桥接或宿主 App 常驻。

积分类额度只显示**还剩多少**（例如 `4694 积分`，总量放在右侧 `共 4727`），不再显示"已用 / 总量"。

设置里可以"**选择额度**"：按服务商 → 账号 → 窗口逐项勾选（例如只显示 Gemini 的 7 天额度），勾选顺序就是显示顺序；
不勾选＝自动。窗口名被上游改了导致旧勾选失效时，会跳过失效项而不是让整块空白。

小尺寸最多 2 张额度卡，中尺寸最多 4 张；每张卡是一个服务商账号，展示前两个额度窗口，窗口更多时显示 `+N`，
整屏装不下时右下角显示剩余张数。没有额度、离线、缓存、读取失败、未知服务商都有独立状态，不会因为缺 Codex 就整块不可用。
点击小组件会让宿主执行一次**全服务商**刷新并重载时间线，不再只刷 Codex。

自动时间线以 5 分钟为目标；同一 Widget 进程对同一端口限制刷新频率，实际调度由 WidgetKit 决定——
这是「请求重载」的节奏，不是实时定时器。请求失败保留同端口的匿名缓存并明确标记缓存；
源读数超过 5 分钟也标记缓存；超过 24 小时的本地快照不再当作额度显示。

桌面小组件在「有窗口在前台」时会变暗成单色（macOS 26 的 *Dim widgets on desktop*，默认自动）：
这是系统行为，AICC 已针对该渲染模式单独配色，数字仍然清晰。想让小组件一直保持全彩，可在
系统设置 → 桌面与程序坞 → 小组件 → **变暗桌面小组件** 里改成「永不」。

升级 AICC 后如果桌面小组件仍是空白，先把小组件移除再重新添加一次：macOS 会沿用升级前已经启动的
Widget 扩展进程，旧进程里是旧代码和过期缓存。

**小组件整块纯黑**（一个字都没有）是另一回事：那是 WidgetKit 没加载到扩展，而不是没有数据——真没数据时
卡片会画「未连接 Magpie」的字。AICC 每次升级后首次启动会自己清掉 App 的隔离属性、重新注册扩展并重启
`chronod`，正常情况下不需要手动处理。如果仍然纯黑，按顺序验证：

```bash
xattr -dr com.apple.quarantine /Applications/AICC.app   # 从网上下载会带隔离属性，扩展会被单独拦
codesign --verify --deep --strict /Applications/AICC.app # 必须 valid on disk
```

只要 `codesign` 报 `a sealed resource is missing or invalid`，就说明有东西被写进了 App 包内部（历史上是
`Server/data`），把它移出去后 seal 立即恢复，扩展也就能重新注册。

> 注：本轮沿用静态配置（`StaticConfiguration`）+ 共享设置域，因为当前构建方式下 App Intents 动态配置
> 无法稳定注册；Widget 种类标识与升级兼容性保持不变。

## 看板小组件（可选）

小组件库里还有一个 **AICC 看板**（`large` 尺寸），专门看 Magpie 的**用量**，与额度小组件互不影响：

| 页 | 内容 |
| --- | --- |
| 总览 | 今日成功率环 + 调用 / 错误 / 最低剩余额度 / 今日 Token |
| 请求 | 最近模型 + 状态 / 延迟 / 平均 TTFT / 今日 Token + 最近三条请求 |
| 会话 | 30 天会话数 + 总 Token / 估算费用 + 最常用模型 |
| 上下文 | 缓存命中率 + 输入 / 输出 / 缓存读 / 推理构成 |

- 四页每 15 秒自动切换，不是手势翻页（桌面小组件没有滑动）。切换由时间线驱动，
  WidgetKit 不保证准点，所以是"近似轮播"。
- 页脚三个可点按钮：`‹` 上一页、`›` 下一页、`⟳` 立即读取 Magpie。手动翻页后该页
  停住 5 分钟（页脚显示"手动"），期间数据仍每分钟刷新；到时从停住的那页继续自动轮播。
- 数据直接读本机 Magpie 的三个接口（`/v1/magpie/quotas`、`/v1/magpie/usage`、
  `/v1/magpie/usage/requests?limit=3`），用量 60 秒缓存，读取失败回退上次数值。
- 深色照搬参考项目的 AMOLED 配色（`#0B1210` 底、`#A8FF4F` 强调），浅色用同色相压深的一套；
  macOS 26 变暗态下同样切换成白 + 透明度。
- 版面与配色参考 [peterroe/magpie-usage-display](https://github.com/peterroe/magpie-usage-display)（MIT），
  见 `THIRD_PARTY_NOTICES.md`。

## 墨水屏 APK

1. 打开 AICC 设置，启用“墨水屏桥接”。此时桥接**只监听本机**（`127.0.0.1:8765` 明文 HTTP），
   墨水屏连不上 —— 这是默认状态，只用小组件时够用。
2. 要让墨水屏连接，再打开同一页的“允许局域网设备连接”。这一步会启动 **HTTPS 监听（`0.0.0.0:8767`，TLS 1.3 优先）**
   并开启 UDP 设备发现（`8766`）；关掉它会立刻停止 8767/8766、收回网络端口。
   局域网通信采用自签根证书 + **根 SPKI 指纹 Pinning**（首次配对需在 Mac 与设备端人工核对指纹，见 [BRIDGE_TLS](docs/BRIDGE_TLS.md)）。
3. APK 长按打开设置，自动发现或输入 Mac 地址，然后在 Mac 点击“生成配对码”，
   在 APK 输入 8 位码配对。有效期 2 分钟，只能使用一次。
   猜错次数按**来源 IP** 计（5 次/2 分钟），别的设备猜错不会让你的码作废；
   重新生成码会立即清零计数。APK 不需要 Magpie 网关 Key 或任何供应商凭据。
4. 可关闭 Mac 设置窗口；启用桥接时 AICC 留在后台，停用时关闭窗口即退出。登录启动可单独开启。
   从旧版本升级时，“允许局域网设备连接”默认是关的：即使之前开着桥接，也要重新确认一次。

APK 显示同样的通用额度，目前已发布 **1.2.8**（`versionCode 14`，支持 LAN HTTPS + SPKI Pinning 与双模式界面）：

- **双模式总览（瑞士网格 / 桌搭时钟）**：瑞士网格在首屏展示 2 张低额焦点卡 + `2×2` 多服务商网格（第 1 页去同质化，一屏 6 张卡）；桌搭时钟在顶部显示超大等宽 `HH:mm` 时钟、日期与重点关注胶囊，下方 `2×2` 核心额度卡。点击顶栏模式胶囊、底栏按钮或设置均可切换。
- **单账号详情**：点击任意卡片直达该账号全部窗口（顶部对齐、通栏进度条、`基础积分/额外积分/总积分` 去重，支持上/下账号切换）；低额窗口与失败状态采用 `3px` 粗框 + 反白角标高亮。
- **离线强提示 & 新版设置**：离线时顶栏显示黑底反白 `OFFLINE` 胶囊 + 虚线重试横幅；设置弹窗提供实线输入框、TLS 指纹状态与布局/排序/服务商筛选。

默认每 5 分钟同步，前台或唤醒时立即更新，后台或熄屏时暂停；支持按服务商筛选、显示 1/2/全部账号与「低额优先 / 按服务商」排序；
内容变化时才重绘，保留既有 BOOX 闪刷校准与缓存减写。
面板遵循「字重 + 灰阶」而非颜色：纸 `#F7F7F4`、墨 `#111`、次要 `#555450`、细线 `#C6C4BC`。

升级 Mac 端时请一并升级 APK：桥接默认按 schema 3 回答，新版 APK 会显式声明 `X-AICC-Schema: 3`，
旧版 APK 不会声明版本，需要靠 `?format=2` 兼容层（由调用方显式指定）。

桥接是独立的只读权限：网络设备只能读匿名额度快照，不能刷新上游、管理账号、改路由或关闭服务。
客户端用 `X-AICC-Schema: 3` 显式协商版本；旧 `codex` 结构由同一份快照派生（`?format=2`），不做字段级猜测。
配对凭据在 Mac 上以 `0600` 文件保存在 `~/Library/Application Support/AICC-Dashboard/bridge-token`（旧版本的钥匙串条目只在首次启动时尝试读取一次，之后不再访问），通过标准输入交给 `aicc-bridge`；Android 用 Keystore 加密，关闭备份与明文 HTTP（`usesCleartextTraffic=false`）。
正式版 `AICC-Poke4S-1.2.8.apk` 已附带在 [v2.14.1 Release](https://github.com/easonwong2026-del/AICC/releases/tag/v2.14.1) 中（由 `CN=AICC Release` 签名，可从官方 `1.2.7` 直接覆盖升级）。

## 开发与验收

接口证据、数据契约、刷新与安全边界见 [迁移说明](docs/MAGPIE-MIGRATION.md)；
本轮实际执行过的测试与未完成项见 [验收记录](docs/ACCEPTANCE.md)。
`Contents/Helpers/aicc-bridge` 提供本机 HTTP、局域网 rustls HTTPS 和只读额度缓存。账号、SQLite 与 CA 签发由独立的 `aicc-account-worker` 管理。Python 只用于构建与 CI 工具。

```bash
python3 -m unittest discover -s tests -v
cargo test --manifest-path bridge/Cargo.toml --locked
bash scripts/smoke-test-widget.sh
bash scripts/smoke-test-display-snapshot.sh
bash scripts/smoke-test-widget-visual.sh
bash scripts/smoke-test-dashboard-visual.sh
swift test --package-path macos/MenuBarApp
bash macos/build-aicc-swiftui.sh
bash scripts/smoke-test-bundled-server.sh dist/mac/AICC.app
bash macos/build-dmg.sh
./android/poke-dashboard/gradlew -p android/poke-dashboard test assembleRelease
```

源码开发可先运行 `cargo build --manifest-path bridge/Cargo.toml --locked`，再用 `AICC_DEV=1 bash macos/start-dashboard.sh`。直接启动时默认生成进程内临时凭据，重启后需重新配对。
`AICC_MAGPIE_URL` 只接受带端口的 loopback HTTP 地址，禁止代理、重定向、远程地址和 URL 凭据。
没有 `AICC_CODEX_SOURCE` 之类的来源切换开关，AICC 永远只读 Magpie。

PR CI 按改动范围验证 Python 工具、Rust 桥接安全边界、Swift 数据与配置、macOS App 与 Widget 沙箱、Android 单元测试与模拟器截图。
完整 DMG 验收通过 Actions 手动触发，见 [CI 流水线](docs/CI.md)。CI 候选包不代表已安装或正式发布。
保留原有用户数据目录及旧偏好，升级时只清理历史 AICC 安装器拥有的精确 LaunchAgent 身份。
