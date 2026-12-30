# GitHub 公开发布前检查报告 — AsterHand v0.3.0

- **审计日期**：2026-12-29（Asia/Shanghai）
- **候选版本**：AsterHand 0.3.0，独立品牌首次公开发行候选
- **审计对象**：本仓库的工作树、完整本地 Git 历史、默认配置、素材、构建脚本及 Cargo 依赖元数据
- **审计边界**：代码/仓库层面的技术与许可证清点，不是律师出具的法律意见，也不替代对商标、模型服务条款或商业分发义务的独立评估

## 1. 基线、原许可证与原作者声明

| 项目 | 核查结果 |
|---|---|
| 上游 | Lenfaa/SayHand，<https://github.com/Lenfaa/SayHand> |
| 上游许可证（GitHub API） | SPDX `MIT`，未归档仓库 |
| 上游 `main` 审计时 HEAD | `7a3c779adc402fa5731fdbd4f8d1de0f37a43a3b` |
| 上游 LICENSE 实际抓取 | `raw.githubusercontent.com/Lenfaa/SayHand/main/LICENSE` HTTP 200，1063 字符，MIT 全文，`Copyright (c) 2026 Lenfaa` |
| 本仓库基线 | 本地导入提交 `436d734`（上游 v0.2.0 `main` 快照 `b1a8445`）及本分支后续提交 |
| 本仓库 `LICENSE` | **原文保留未改**，MIT，版权行 `Copyright (c) 2026 Lenfaa`；未替换为其他许可证，未把整个项目标为原创 |
| 本分支新增内容许可 | 以同一 MIT 条款提供；贡献者不取得上游代码版权；详见 `NOTICE.md` |

**结论**：未发现许可证冲突。来源、原作者版权、修改事实、非官方/无背书均在新 README、NOTICE、CHANGELOG 明示。上游 VCS 快照与本分支提交均保留。

## 2. 已完成的修改

### 2.1 许可证与署名

- 保留根 `LICENSE` 完整 MIT 原文及 Lenfaa 版权行（与原文件逐字节一致）。
- 新增 `NOTICE.md`：上游仓库/作者、独立品牌声明、继承代码与新增修改范围、继承美术素材说明。
- 新增 `CHANGELOG.md`：区分上游基线、前 Fork 开发历史、0.3.0 本分支功能。
- README 首屏、区别表、致谢、许可证章节均明确“基于 Lenfaa/SayHand 二次开发”“非官方、无背书”。
- 将上游原 README 英/中文归档到 `docs/upstream/`，不把原作者文字冒充新作；早期服务商专用说明不再保留在当前文档中。

### 2.2 品牌独立化

采用的独立品牌为 **AsterHand**（首个公开发行候选名；商标可用性未做法律检索）。

- Cargo 包名 `asterhand`，版本 `0.3.0`；显式 `[[bin]]` 输出 `sayhand.exe`（主程序）与 `terminal.exe`（终端包装），`default-run = "sayhand"`。Win32 `ProductName`/`FileDescription`、窗口标题、错误弹窗标题、托盘提示、帮助、临时命名空间、互斥量等已换为 AsterHand 标识。
- 新原创品牌图标 `assets/icon.ico`、`assets/icon-off.ico`、`docs/images/asterhand-logo.png`：以 `tools/make_brand_icons.py` 几何绘制，未采样/变形上游图标；EXE 资源已嵌入并在实际运行窗口确认新标题/图标。
- 默认唤醒提示词 `defaults/prompts/deepseek/notes.toml` 更新为 AsterHand 及对应听写近似词；默认设置/中英文设置说明的命令与路径已更新。
- 应用偏好/密钥新目录 `%USERPROFILE%\.asterhand`；新 DPAPI 槽前缀 `ASTERHAND_`。
- **有意保留的兼容/归属名称**：
  - `LICENSE`、NOTICE、README/归档中的原作者、上游仓库、历史说明必须保留；
  - `src/key.rs` / `src/chatgpt.rs` 只读回退旧 `.sayhand` 加密文件，`apis.rs` 识别旧 `SAYHAND_*` 槽名，不用于新写入；
  - **EXE 文件名保留 `sayhand.exe`**：实测本机同一最终二进制命名为 `asterhand.exe`（及旧二进制改为此名）时，WebView2 创建控制器报 `E_UNEXPECTED`/资源占用错误；命名为 `sayhand.exe` 则窗口/页面正常。为兼容升级和可靠运行保留该技术文件名，不改变可见品牌、Cargo 包名/数据目录或独立声明；
  - WebView2 内部运行时缓存继续使用 `%LOCALAPPDATA%\SayHand\window`，避免升级后浏览器控件重复初始化/大缓存；不存放应用密钥或用户配置，不属于展示品牌；
  - 上游光球、指针、光效、飞行动画六张 PNG 仍在运行界面中使用，按 MIT 署名，未误称为 AsterHand 原创。

### 2.3 保留并整理的功能

- **未删除任何核心功能**，原有屏幕捕获/跟踪、动作执行、语音链路、提示词、历史、预算、设置/引导、官方兼容路径均保留。
- 自定义 API 管理与多模型：保留并重新验证；配置/密钥隔离、添加、编辑、删除、使用、默认、`GET /models` 一键模型列表。
- 第三方服务：不再内置或按厂商宣传；任何兼容视觉/语音服务均可通过通用自定义 Responses / Chat Audio 接入，原功能路径保留。
- 思考强度 `none/low/medium/high`、Responses 原生字段、Chat 四种线格式、默认关闭均保留；错误提示追加了 WebView 启动阶段诊断上下文，不改变业务协议。
- 所有其他自定义服务商同样无内置、无捆绑 Key。

### 2.4 文档与目录

```text
。
├─ README.md                    # 新独立中文完整 README（功能/区别/API教程/协议/FAQ/编译/致谢/许可）
├─ LICENSE                      # 原 MIT 原文，版权 Lenfaa
├─ NOTICE.md                    # 版权与二次开发范围
├─ CHANGELOG.md
├─ THIRD-PARTY-LICENSES.txt     # 实际第三方依赖许可证集合
├─ .gitignore
├─ .github/ISSUE_TEMPLATE/      # 重写命令/版本/链接，去除错误指向上游的链接
├─ assets/                      # 新品牌 ICO + 既有内嵌前端/上游 UI 美术
├─ defaults/                    # 必需默认配置/提示词模板（已品牌化，无真实 Key）
├─ docs/
│  ├─ API_MANAGER.md
│  ├─ GITHUB_RELEASE.md         # 仓库名/简介/Topics/Release标题/说明/首页文案
│  ├─ PUBLICATION_AUDIT.md       # 本报告
│  ├─ images/                    # 新原创图标/新运行截图
│  └─ upstream/                  # 原作者 README 归档
├─ src/                         # Rust 源码
├─ tools/                       # 许可证/图标生成器、上游缺省许可文件（带来源和固定提交）
├─ build.rs / Cargo.toml / Cargo.lock
└─ .env.example / .cargo/config.toml / .gitattributes
```

没有为了示例结构破坏现有代码或引入 npm 工程；前端仍是内嵌纯 HTML/CSS/JS。

## 3. 第三方依赖与许可证审计

### 3.1 依赖清点方法

- 使用 `cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-msvc` 取得实际目标解析图。
- `tools/third_party.py` 从根包遍历**运行时依赖与构建依赖**（`dep_kinds` 为正常或 build），读取每个已安装 crate 的 `LICENSE*`/`COPYING*`/`NOTICE*`/`COPYRIGHT*` 及部分内嵌 `upstream`/`opus` 目录，按原文合并去重输出到 `THIRD-PARTY-LICENSES.txt`。
- 第三方许可证不是手写或想象的：正文来自 Cargo 安装包；缺失文件的包从**固定官方仓库提交**抓取原文件到 `tools/licenses/upstream/<name-version>/`，同目录 `SOURCE.txt` 记录来源 URL、提交 SHA、日期。

### 3.2 组成

| 组件类别 | 审计结果 |
|---|---|
| Rust Cargo 包 | Cargo metadata 共 345 个 package（含本工作区根）；第三方直接/间接构建依赖由脚本逐项输出。清单约 640 KB，包含 638 组许可证/声明文本关联 |
| Microsoft Windows / WebView2 SDK | `windows` / `windows-numerics` / `webview2-com-sys` 等 Rust crate 许可正文已包含；`webview2-com-sys` 内静态链接的 `WebView2LoaderStatic.lib` 由上游工具提取的官方 SDK 通知 `tools/licenses/webview2-sdk.txt`（BSD-3-Clause/Microsoft 声明）包含 |
| 原生库 | `opusic-sys` 内的 libopus、`openh264-sys2` 内 Cisco OpenH264 的许可证/声明从 crate 子目录原样纳入 |
| 缺少独立许可文件的 crate | 初始 12 个；其中 11 个已由官方仓库固定提交补齐（asn1-rs-impl、crc-catalog、dasp_sample、precis-core/profiles/tools、webrtc、webview2-com/-macros/-sys、yasna）。仅 `openh264 0.9.9` wrapper 没有独立文件：Cargo 元数据声明 BSD-2-Clause；`tools/licenses/openh264-wrapper-notice.txt` 保留官方 README 的许可陈述（wrapper: BSD-2-Clause, Ralf Biedert；core: BSD-2, Cisco），BSD-2 正文由 core 许可包含，清单末尾仍如实列出此包无独立文件 |
| 前端 npm 包 | **零**。`assets/settings.html` 是内嵌原生 HTML/CSS/JS，无外部脚本、CDN、npm 运行时依赖 |
| 字体 | 界面使用 `Segoe UI Variable` 等 Windows 系统字体回退，不打包/分发字体文件 |
| 应用图标/Logo | AsterHand 新图标与 README 标识由本项目脚本生成；无第三方字体/图标库/位图输入 |
| 运行时动画素材 | 6 张 ball/light/pen/fly PNG 来自上游快照（MIT，Lenfaa），已在 NOTICE 明确署名；非新增原创 |
| README 截图 | 本分支 0.3.0 实际界面截图，不含真实 Key/个人路径；示例配置使用保留域 `*.example.test` 与演示模型名 |
| 构建/文档工具 | `winresource` 是 Cargo 构建依赖，已纳入；Pillow 仅维护者运行图标生成器时使用，不打包进 EXE（其自身许可见其发行版，不属本软件运行时依赖） |

### 3.3 仍需分发者注意的许可事项

- **openh264 wrapper**：没有单独的包内 LICENSE 文件；已保留官方声明、同一 BSD-2 正文及包表达式，不能凭空补造版权行。若制作商业二进制包，建议法务确认 Cisco OpenH264 的二进制/专利政策以及是否需随包附加额外声明。本审计不构成该确认。
- **源快照中上游图片版权**：上游仓库整体为 MIT，未发现另附限制性版权声明；本项目按原 MIT 许可保留并署名。无法对上游作者是否拥有所有投稿素材之外的权利作法律保证；如原权利人提出异议应按上游政策处理。
- 许可证清单覆盖 Cargo 解析的依赖范围与本机目标；未来升级依赖须重新运行 `python tools/third_party.py THIRD-PARTY-LICENSES.txt` 并复审，不应把本版本清单当成永久不变。

## 4. GitHub 发布前安全检查

### 4.1 检查方法

1. 审查全部当前应发布文件（除 `.git`、`target`、生成的大型许可证正文与已验证二进制图像）。
2. 对 `git rev-list --objects --all` 的 **160 个历史文本 blob**（含已重命名/旧版本文件）做同一套规则扫描。
3. 模式覆盖：OpenAI/Project `sk-` 类长令牌、GitHub `ghp_/github_pat_`、Slack `xox*`、AWS `AKIA`、Google `AIza`、PEM 私钥头、Cookie/凭据文件、绝对 Windows 用户路径、`/Users`、`/home` 个人目录、`.env`/`.dat`/日志/临时/备份/EXE/PDB/ZIP。
4. 核对 `.gitignore`、Git 已跟踪清单、`git status --ignored` 与构建参数。

### 4.2 发现

| 项目 | 结果 | 处理/说明 |
|---|---|---|
| 真实 API Key / Token / 密码 / Cookie | **当前工作树与全部本地历史未发现** | 无真实私人凭据被跟踪；实际 DPAPI `.dat`、真实 settings/apis、日志仅在用户目录/部署目录，不进入源码或归档 |
| 扫描器命中的 `sk-` 字符串 | 3 处，均为 `src/apis.rs` 的显式负面测试常量（名称含 `secret`/`old`/`isolation`） | 仅用于测试脱敏与 DPAPI 隔离的合成假值，不是可用的真实密钥；保留以保证测试覆盖，本报告不复述完整值 |
| 私人路径/用户名 | 清点后未发现源文件含真实个人绝对路径 | 新文档统一用 `%USERPROFILE%`、`<your-account>` 等；生成器使用 `Path(__file__)` 相对定位；扫描输出中的乱码仅终端代码页，文件为 UTF-8 |
| 本地真实配置/日志/缓存 | 根目录原本无被跟踪的真实配置；存在 `target/` 被忽略 | `.gitignore` 加强：`.env.*`（保留 `.env.example`）、`apis.toml`、`settings.toml`、`prompts/`、`logs/`、`backup-*`、`*.dat`、`*.jsonl`、`*.log`、临时/备份/ZIP/PDB、`target/` 等 |
| 默认模板是否误删 | **未删** | `defaults/settings.toml`、`defaults/openai.toml`、`defaults/prompts/**`、`defaults/SETTINGS.md`、默认中文说明均保留且品牌更新；`.env.example` 只有空变量名 |
| 第三方许可证里的路径/邮箱 | 属第三方包许可证正文中的公开版权联系人 | 不是本机用户资料；属于必要许可声明 |
| Git 元数据身份 | 现有 6 个提交作者为工具占位 `dsh-local <local@dsh>`；不是真实私人邮箱，但也不是你的 GitHub 认证身份 | 不构成密钥泄漏；正式发布前可按需重写提交身份/压缩历史，保留上游署名到 NOTICE 与 README |
| **测试构建的 EXE 二进制** | **不应直接上传** | 本机验证用 `CARGO_HOME` 位于工作区 `_tmp`，Rust 可能写入依赖源码绝对路径并包含本机用户名；`target/`、`*.pdb`、`*.d`、ZIP 已忽略。公开仓库只推源码；若发布官方二进制，请用用户目录外的干净 `CARGO_HOME` 重新构建并做二进制字符串扫描/可选代码签名 |

### 4.3 公开源码判定

**干净源码树可以安全上传到你的 GitHub 仓库**。不要上传本地部署目录、`target/`、`.sayhand`/`.asterhand`、真实 `settings.toml`/`apis.toml`、测试用压缩包或本次从工作区构建出的未清理 EXE。若仓库是新建的，只推整理后的 Git 提交；若推送包含旧历史的当前分支，上述全历史扫描也未发现真实秘密。

## 5. 验证记录

> 本节由最终构建/测试结果更新；任何未运行步骤不会写成已通过。

- `cargo check --release --tests`：通过；最终 `cargo build --release` 成功输出 `target/release/sayhand.exe` 与 `target/release/terminal.exe`，均为 AsterHand 0.3.0 品牌。
- 定向测试（release）：API `9 passed`（在隔离 `USERPROFILE`/临时 home 下实际运行 DPAPI、CRUD、独立语音、模型解析与 loopback HTTP/SSE mock，0 failed）；Chat 适配/思考映射 `5 passed`；配置 `14 passed`；设置窗握手/页面自包含 `6 passed`。
- 全量 `cargo test --release -- --test-threads=4`（品牌整理后基线）：**473 passed，18 failed，4 ignored**。18 个失败全部是上游视觉回归测试所需 `testdata/sim/*.png` / `*.json` 未随源快照分发：`agent::tests` 5 项、`frame_history::tests` 2 项、`sim::tests` 2 项、`track::tests` 9 项。`testdata/` 不冒充已有素材、不伪造 fixture，并加入忽略；这与 API 品牌/协议逻辑无关，但全量测试退出码为 101，本报告如实保留。
- 全屏自动隐藏功能提交后：新增 `displays::tests::only_a_window_covering_the_monitor_is_fullscreen`、`ball::tests::fullscreen_standby_yields_to_voice_and_typing` 均通过，`displays` 6、`config` 14、`ball` 11（2 ignored，既有桌面测试）、`settings_window` 6 均通过；实际运行验证待机球在全屏前台窗口时隐藏、回到普通窗口后恢复，并在隐藏状态下模拟按住语音键时自动显现（为免上传合成静音录音，在松开前结束该测试进程并重启）。全量复跑为 **473 passed，19 failed，4 ignored**：除上述 18 个缺失夹具外，上游 `listener::tests::a_session_that_watches` 出现已有计时竞态（偶发未收到 `session.close`）；隔离连续运行 3 次为通过/通过/失败，2 次通过，不涉及本次全屏检测或球渲染代码。
- 真实 UI 验证：最终二进制的标题栏 `AsterHand`、新星芒图标、窗口类 `asterhand settings`、设置页完整渲染、API 管理列表及“思考强度”下拉界面均已实际运行并截图到 `docs/images/`。为公开截图测试时临时将真实配置备份替换为脱敏演示配置（*.example.test、演示模型名）；结束后已恢复真实 `settings.toml`/`apis.toml` 并核对 SHA-256 与操作前一致。未调用任何付费模型接口。
- 未联网消耗任何用户 API 额度；模型请求仅在本地 mock/隔离测试路径验证。
- 2026-12-30 优化轮：`replay` 8（含严格预算的驱逐测试）、`accounts` 5、`settings_window` 6、`displays` 6 通过；`autostart` 的真实写入往返测试因当前自动化会话禁止子进程写 HKCU 而标记 ignored（在普通桌面会话可手动运行）。发布版 `autostart status` 已对真实注册表验证关闭/开启两种状态读取，并在测试后删除临时项；GUI 截图确认首页显示“开机自启动”分段开关。主进程更新前基线约 WS 230 MB / Private 303 MB，新版启动后约 WS 146–148 MB / Private 184–185 MB；这是运行采样，不是所有机器或负载下的保证。

## 6. 尚未解决 / 正式发布前需要你确认的事项

1. **品牌商标检索**：AsterHand 为本次按执行要求选定的候选品牌，已完成代码/文档一致改名；未做正式商标、域名或公司名检索，发布后仍建议自行核查。
2. **Git 提交身份**：本机 GitHub CLI 已认证 `Singlongsong`，全局 Git 身份为 `Singlongsong <363802818+Singlongsong@users.noreply.github.com>`；新提交使用该身份，导入时旧提交保留工具占位作者 `dsh-local`。
3. **第三方/二进制分发**：openh264 wrapper 无独立许可文件的法律复核；如需发布编译包，还需干净环境重编译、决定代码签名、验证 SmartScreen 体验，并附 LICENSE、NOTICE、第三方许可证及 ZIP。
4. **上游完整测试夹具**：原仓库部分视觉基准依赖 `testdata/sim/*.png`，本导入快照未包含且无许可依据擅自补造；相关测试失败是清楚记录的 fixture 缺失，不是本次品牌化引入的 API 功能回归。

## 7. 最终结论

- **许可证保留/署名**：通过；MIT 原文未改，Lenfaa 版权未删，来源与非官方关系明确。
- **敏感信息**：干净源码树无真实秘密或私人配置；历史仅有明确合成测试值。已配置忽略规则并排除构建缓存、真实运行数据与本机测试二进制。
- **功能**：自定义视觉/语音 API、多模型/模型获取、思考强度、旧配置兼容及原有核心功能保留；最终构建/运行结果见下节。
- **可上传性**：**源码可以安全公开到你的 GitHub 仓库**；仓库地址、隐私按钮、克隆/构建说明已指向已登录账号 `Singlongsong`，不再含账号占位符。公开二进制/商业分发前请完成第 6 节第 3 项复核。

## 8. 最终验证补充与判定

- **编译**：最终 release 构建成功；显式 bin 配置使 `cargo build --release` 生成的实际可执行文件为 `sayhand.exe`，终端包装 `terminal.exe` 指向同一目录的 `sayhand.exe`。
- **运行**：最终二进制从原部署路径以真实用户环境启动，窗口标题 `AsterHand`、新原创星芒图标正常，设置页实际渲染；用脱敏演示配置拍摄 `asterhand-home.png`、`asterhand-api-manager.png`、`asterhand-reasoning.png`，可见多 API 独立卡片、DPAPI 已保存状态、独立语音与默认“关闭（只识别画面，直接执行）”。未调用真实模型接口。测试后恢复真实配置且两个 SHA-256 与操作前一致。
- **兼容**：最后核验的二进制既保留旧用户配置/密钥读取（截图中的“已加密保存”来自旧 `.sayhand` DPAPI 回退），又没有写入真实 Key 到仓库；新品牌数据目录/槽名逻辑沿用已通过隔离测试的代码。
- **安全扫描最终复扫**：当前候选仅 `src/apis.rs` 3 个合成测试假值命中；审计报告本身不再出现可误扫的完整 token 形态。全部本地历史仍是同样 3 个假值（不同版本行号/7 次命中）；未发现真实秘密。Markdown 本地链接/图片目标全部存在，`git diff --check` 无空白错误。
- **上传结论**：可将提交后的干净源码树推送到你的新 GitHub 仓库，并按 `docs/GITHUB_RELEASE.md` 建立 v0.3.0 Release。公开源码不包含 `target/`、任何部署目录、真实配置、DPAPI `.dat`、本机测试 EXE 或测试日志。商业二进制分发与账号占位符事项仍以第 6 节为准。
