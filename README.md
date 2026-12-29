# AsterHand

<p align="center"><img src="docs/images/asterhand-logo.png" width="128" alt="AsterHand 品牌图标：深蓝渐变底上的金色星芒"></p>

**看见屏幕，听懂你，直接替你操作 Windows。**

AsterHand 是一个用 Rust 编写的 Windows 桌面语音/文字操作 Agent。你说要做什么，它截图理解屏幕，通过鼠标、键盘、打开应用或在屏幕上标注来完成任务。它提供独立的图形化 API 管理：自定义视觉模型和自定义语音识别模型都可以自由接入，不绑定任何单一云厂商。

> [!IMPORTANT]
> **AsterHand 是基于 [Lenfaa/SayHand](https://github.com/Lenfaa/SayHand) 的独立二次开发项目，不是原作者的官方发布，也未获得原作者或任何模型厂商的背书。** 原项目采用 MIT License；本仓库保留原始 `LICENSE` 与版权声明，详细署名见 [NOTICE.md](NOTICE.md)。

[功能](#核心功能) · [截图](#界面截图) · [与上游区别](#与上游-sayhand-的区别) · [API 教程](#自定义-api-配置教程) · [安装](#安装与运行) · [编译](#从源码编译) · [FAQ](#常见问题) · [许可证](#许可证与致谢)

---

## 界面截图

<p align="center">
  <img src="docs/images/asterhand-home.png" width="295" alt="AsterHand 设置主界面：API 管理与当前模型">
  <img src="docs/images/asterhand-api-manager.png" width="295" alt="AsterHand API 管理：多个自定义模型、独立语音识别 API">
</p>

<p align="center">
  <img src="docs/images/asterhand-reasoning.png" width="295" alt="AsterHand API 编辑：测试连接、思考强度、统一模型列表">
</p>

截图来自本仓库构建的 Windows 版本；真实 Key 不会显示在界面或截图中。

---

## 核心功能

- **语音与文字驱动**：按住说话（默认 `F8`，可改）或点击屏幕顶部光球输入文字；支持首步规划、多轮任务、确认危险操作与随时停止。
- **只看屏幕的电脑操作 Agent**：截图 → 模型返回结构化 `act` 工具调用 → 执行点击、拖动、滚动、打字、热键、打开程序等；不依赖浏览器插件，不读取控件树。
- **可中断、可观察**：执行时有独立指针覆盖层、停止按钮和任务名；用户动一下鼠标/键盘即可暂停，之后可继续。
- **全屏自动隐藏**：待机小球在其他应用全屏（F11、无边框全屏、游戏/视频）时自动隐藏，退出全屏后恢复；全屏隐藏状态下开始语音说话/转写、打开文字输入、执行任务或需要确认时立即自动显现，待机后再次隐藏。可在 `[screen] auto_hide_fullscreen` 关闭（默认开启）。
- **自定义视觉/操作 API**：在「API 管理」中自行填写名称、API Base URL、API Key、Model ID，选择 OpenAI Responses 或 Chat Completions 协议；没有硬编码服务商列表。
- **多配置持久化**：添加、编辑、删除、使用、设为默认、随时切换多个 API 与模型；每个配置有独立 DPAPI 密钥槽。
- **真实能力探测**：不是只测连通性。两轮请求验证图片理解、工具调用、SSE 流式、嵌套结构化操作和工具结果回传；不兼容时给出逐项原因。
- **完全独立的语音识别 API**：自定义语音 Base URL、Key、Model ID、协议（Audio Transcriptions 或 Chat Audio），与主视觉模型分开切换、分开加密、分开保存。
- **一键获取可用模型**：主模型与语音模型编辑页都可调用该地址的 `GET /models`，从返回列表选择自动填入 Model ID，也可手动输入。
- **思考强度可配、默认关闭**：`none`（默认）/`low`/`medium`/`high`；Responses 使用原生 `reasoning.effort`，Chat 可选 `reasoning_effort`、`enable_thinking`、`thinking.type` 或不发送。只做画面识别和操作时默认不额外思考。
- **独立品牌**：AsterHand 的名称、标题、托盘/窗口标识、应用图标、数据目录与文档均由本项目维护；新图标为原创生成，不沿用上游头像素材。为升级及 Windows WebView2 兼容，可执行文件名仍保留 `sayhand.exe`（属于技术兼容标识，不是官方关系或原作者发布）。
- **隐私优先的本地应用**：没有 AsterHand 云端服务器；配置、日志、历史在本机，密钥用 Windows DPAPI 加密。

原始界面图与动效（光球/指针等）来自上游 MIT 项目，其版权仍属原作者；详见 [NOTICE.md](NOTICE.md)。

---

## 与上游 SayHand 的区别

上游基线：[Lenfaa/SayHand](https://github.com/Lenfaa/SayHand) v0.2.0 快照（本地导入提交 `436d734`）。

| 方面 | 上游 SayHand | AsterHand 二次开发 |
|---|---|---|
| 项目身份 | SayHand / Lenfaa | 独立品牌 AsterHand；**非官方**，保留完整 MIT 署名 |
| 模型入口 | 内置 OpenAI / DeepSeek / ChatGPT 订阅体验 | 保留官方后端兼容路径；主产品入口为纯用户自定义 API |
| 阿里云百炼 | 上游没有 | 本分支早期加过内置适配，后已移除；现在百炼与其它兼容服务一样由用户自行添加（Responses 或 Chat Audio） |
| 多模型管理 | 修改配置/切换官方账号 | 图形化添加、编辑、删除、默认、临时切换多个 API；独立 `[provider.<id>]` 与 DPAPI 槽 |
| Chat 适配 | 原生主要使用 Responses | 新写 Chat Completions → Responses 事件适配：图片 Data URI、工具调用、分片流、多轮工具结果 |
| 语音识别 | 固定 OpenAI/DeepSeek（以及早期分支的百炼） | 可自定义独立视觉无关的语音 API，支持 Whisper 风格转写与 Chat Audio |
| 模型发现 | 手工填模型 ID | `GET /models` 一键拉取、下拉选择 |
| 思考控制 | 上游配置项仅部分账号/协议生效 | API 编辑页可配强度与 Chat 线格式，默认关闭且探测验证字段 |
| 品牌资源 | 原始 SayHand 名称与图标 | AsterHand 名称、新原创图标、独立数据目录；允许只读回退旧 SayHand 数据 |
| 文档与许可 | 原作者 README | 全新独立 README、API/发布文档、CHANGELOG、依赖许可证集合；上游原文归档在 `docs/upstream/` |

### 上游原有能力（版权归原作者，继续保留）

- 屏幕捕获、多显示器和局部放大/裁剪、动态画面跟踪。
- `act` 工具 schema、动作执行器、鼠标指针租约与键鼠控制、安全确认。
- 语音采集/转写管线、按住说话/开放麦克风、热键和托盘。
- 提示词与偏好记忆、任务历史、日志、费用账本、预算。
- 设置 WebView2 界面、首次引导、官方账号兼容、ChatGPT 设备登录、WASAPI/WebRTC 等。

### AsterHand 新增或修改（本项目贡献）

- `src/apis.rs`：API 配置存储、DPAPI 隔离、增删改查、默认/激活、独立语音配置、模型列表、真实能力探测、上游/百炼配置迁移。
- `src/chat.rs`：通用 Chat Completions 兼容适配层。
- `src/config.rs`、`src/conversation.rs`、`src/vision.rs`、`src/transcriber.rs`、`src/settings_window.rs` 等对接改动。
- `assets/settings.html`：独立 API 管理/编辑/语音/模型选择/思考强度界面。
- `assets/icon.ico`、`assets/icon-off.ico`、`docs/images/asterhand-logo.png`：新的 AsterHand 原创建模图标。
- 品牌重命名、发布文档、许可证工具增强及测试补充。

> 本仓库 Git 历史包含上游快照与后续提交，可逐项审计。除明确标注的上游/第三方内容外，不主张对原作者代码的版权。

---

## 自定义 API 配置教程

### 1. 打开 API 管理

启动 `sayhand.exe`。主界面（或首次引导页的「添加自定义 API」）进入 **API 管理**。全新安装默认没有任何内置服务商，列表为空是正常的。

### 2. 填写主视觉/操作模型

点击 **+ 添加 API**，填写：

| 字段 | 说明 | 示例 |
|---|---|---|
| API 名称 | 仅本机显示名，可任意 | 我的中转站 |
| API Base URL | 填兼容服务根地址，通常到 `/v1` | `https://example.com/v1` |
| API Key | 你的服务密钥，仅本机 DPAPI 保存 | 由服务商提供，README/截图中不出现真实值 |
| Model ID | 支持视觉/工具调用的模型名 | 可手填，也可点击 **一键获取可用模型** 后选择 |
| 主模型 API 协议 | Responses 或 Chat Completions | 取决于服务实际支持，不看品牌名猜 |
| 思考强度 | 默认 **关闭（none）**，只识别画面直接执行 | 需要深推理任务时再选低/中/高 |
| Chat 思考参数格式 | 仅 Chat 协议；默认 `reasoning_effort`，可按兼容层改选 | `enable_thinking`、`thinking_type`、`omit` |

填写步骤建议：

1. 先粘贴 Base URL 与 Key。
2. 点「一键获取可用模型」：AsterHand 调用 `GET {Base URL}/models`，返回模型下拉列表后点选即可填入 Model ID；服务不提供 `/models` 或列表里没有时，手动填模型 ID。
3. 选择协议；不确定时先查服务商文档或两种都测试。
4. 点「测试连接与能力」。五项全绿才说明该模型/中转满足电脑操作 Agent 的最低协议能力。
5. 点「保存配置」。新配置立即作为当前 API 使用。

> 保存后页面上的兼容报告会写入 `apis.toml`；测试草稿不落盘。更换地址、模型、协议、思考强度/格式会使旧报告失效，需要重测。

### 3. 快速示例（协议可兼容时均可自行添加）

下列只是填写格式示例，不是内置供应商或官方绑定；模型名、可用性和能力请以服务商当前 `/models` 与实测为准。

**OpenAI Responses 兼容示例**

```text
API 名称：我的 Responses 模型
API Base URL：https://你的兼容地址/v1
API Key：（你的密钥）
Model ID：（从一键获取列表选择，或手填）
协议：OpenAI Responses API
思考强度：关闭
```

**OpenAI Chat Completions 兼容示例**

```text
API 名称：我的中转站
API Base URL：https://example.com/v1
API Key：（你的密钥）
Model ID：deepseek-chat
协议：OpenAI Chat Completions API
思考强度：关闭
Chat 思考参数格式：reasoning_effort
```

**阿里云百炼作为普通自定义服务（不内置）**

```text
主视觉 API：
  Base URL：https://dashscope.aliyuncs.com/compatible-mode/v1
  Model ID：例如 qwen3.8-flash（以你的可用模型列表为准）
  协议：OpenAI Responses API
  思考强度：关闭

独立语音识别 API（可选）：
  Base URL：https://dashscope.aliyuncs.com/compatible-mode/v1
  Model ID：qwen3-asr-flash
  协议：Chat Completions Audio
  Key：该语音 API 自己的 Key
```

**本地无 Key 的 OpenAI 兼容服务**：只有本机回环 `127.0.0.1`、`localhost`、`[::1]` 可使用明文 `http://`；远程必须 HTTPS。无鉴权本地服务可不填 Key（获取模型时可匿名；保存主 API 仍以界面校验为准）。

### 4. 编辑、删除与切换

- **使用**：把当前运行的模型切到此 API，立即生效，不改默认星标。
- **设为默认**：加默认标记并立即切换。
- **编辑**：Key 留空表示保留原加密 Key；修改其它字段不影响别的 API。
- **删除**：每个用户 API 都可删除，仅清自己的配置段、密钥槽和报告；不会误删别的 API 或独立语音配置。
- 切换后进行中的任务不保证热替换，建议等当前任务结束或重新发起；能力报告针对该配置的地址/模型/强度。

### 5. 配置独立语音识别 API

在 API 管理页底部点 **配置语音识别**：

| 协议 | 实际请求 | 适合 |
|---|---|---|
| `transcriptions` / OpenAI Audio Transcriptions | `POST {Base}/audio/transcriptions`，multipart `file=speech.wav` + `model`，解析 `text` | Whisper 类兼容端点 |
| `chat_audio` / Chat Completions Audio | `POST {Base}/chat/completions`，`messages[].content[].type=input_audio`，WAV base64 Data URL，解析 `choices[].message.content` | 支持 Chat 内联音频的模型，如 `qwen3-asr-flash` |

语音页同样可一键获取模型并手选。语音 API Key 保存在独立 `ASTERHAND_SPEECH_API_KEY.dat`，**不读取主模型的 URL/Key**；切换或删除所有视觉 API 不影响已保存语音。未配置语音时仅使用文字输入或桌面观看仍可工作。

### 6. 思考强度到底发了什么

| 选择 | Responses API | Chat `reasoning_effort` | Chat `enable_thinking` | Chat `thinking_type` |
|---|---|---|---|---|
| 关闭 `none`（默认） | `reasoning:{"effort":"none"}` | `reasoning_effort:"none"` | `enable_thinking:false` | `thinking:{"type":"disabled"}` |
| 低/中/高 | 对应 `low/medium/high` | 对应字符串 | `true`（二值开关，无级别） | `{"type":"enabled"}`（无级别） |
| 自动/不发送 | — | — | — | 选择 `omit` 时不发任何思考字段，不保证关闭 |

`effort` 与 `think` 同时写入该 provider，主步骤和首步规划保持一致强度。若网关/模型不支持或忽略所发字段，只能由其实际行为决定；换兼容格式或模型后重新测试。

---

## 支持的 API 协议与能力边界

### 支持的接入形态

- **OpenAI Responses API**：`POST {Base}/responses`，`stream:true` SSE；读取 `response.output_item.added`、`response.function_call_arguments.delta/done`、`response.completed.response.output` 等；无状态全量回放对话，不依赖服务端 previous id。通用 Responses 不发送 OpenAI 官方专有 `service_tier`/`store` 扩展（仅保留标准 `reasoning`）。
- **OpenAI Chat Completions API**：`POST {Base}/chat/completions`，SSE `chat.completion.chunk`，现代 `tools[].function` / `delta.tool_calls`；也容忍服务忽略 stream 返回普通 JSON（但能力测试的流式项会失败）。不实现旧式 `functions`/`function_call`。
- **OpenAI Audio Transcriptions**：语音 multipart 上传 WAV。
- **Chat Completions Audio**：用于语音识别的内联 `input_audio`。

### 能力测试五项

使用真实临时红色 64×64 PNG，要求模型调用 `asterhand_probe` 返回颜色与嵌套操作；再把工具结果 `blue` 回传第二轮：

1. 图片输入与截图理解（颜色必须识别正确）。
2. 工具/函数调用（必须是合法结构化调用，不是纯文字）。
3. SSE 流式响应（至少多个数据事件）。
4. 嵌套结构化操作指令兼容（`do/x/y` 枚举与类型正确）。
5. 多轮对话与工具调用结果回传（第二轮采用返回的 `blue`）。

任一项失败会明确显示未通过及原因；不会把普通文本聊天模型伪装成可操作电脑的模型。测试会消耗极少量 tokens。

### 不保证 / 不支持

- 非 OpenAI 原生协议（Anthropic Messages、Gemini 原生等）需中转转换成上述协议。
- 只有文本、无视觉、无函数工具、不能流式、不能多轮工具回传的模型/中转不满足要求。
- 不保证所有“OpenAI 兼容”网关都完整实现多模态工具流；以具体配置的实测为准。
- API Key 只放 `Authorization: Bearer`，不写日志/不读回界面；第三方服务如何存储你的截图、音频和文本由其隐私政策决定。
- 上游官方 OpenAI/ChatGPT/DeepSeek 账号后端仍保留兼容，但本发行版主要支持/测试路径是自定义 API；功能是否可用取决于各服务当前政策与你的账号。

---

## 安装与运行

### 从发布包安装（推荐）

1. 在本项目的 GitHub **Releases** 下载 `AsterHand-*-windows-x64.zip`（不要使用上游 SayHand 的 Release 代替本分支版本）。
2. 右键压缩包 → 全部解压到独立、长期固定且可写的文件夹，例如 `D:\Apps\AsterHand`；不要直接在 ZIP 临时目录里长期运行，否则设置可能随临时目录清理丢失。
3. 双击 `sayhand.exe`。程序未做商业代码签名，Windows SmartScreen 可能提示未知发布者；请只运行你信任来源/自己编译的包。
4. 首次引导或主界面进入 **API 管理** 添加自己的 API；语音可选，随后按住 `F8` 或点击光球文字输入。
5. 想停止：连按两次 `Esc` 或点屏幕停止按钮。正式执行桌面操作前先了解下方安全提示。

### 终端/诊断

用 `sayhand.exe` 自带控制台子系统版本或构建出的终端包装：

```powershell
.\sayhand.exe check          # 离线检查配置、密钥槽是否可用、麦克风、显示器
.\sayhand.exe prompt         # 查看将发送给模型的提示词与工具定义
.\sayhand.exe --help         # 所有命令
```

默认设置将 prompts/ 生成在程序旁；运行状态、日志、偏好与历史写入本机 `%USERPROFILE%\.asterhand`（升级自 SayHand 版本可只读回退旧 `.sayhand` DPAPI 密钥）。WebView2 的纯运行时缓存为兼容升级仍复用 `%LOCALAPPDATA%\SayHand\window`，其中不保存 API 密钥或用户配置。本地配置模板 `defaults/` 属源码，请勿把个人的 `settings.toml`、`apis.toml`、`.env`、`logs/`、`prompts/` 提交到 Git。

### Windows 环境要求

- **Windows 10 版本 2004 或更新 / Windows 11，x64**；主要开发测试环境是 Windows 11 x64。
- 设置窗口依赖 **Microsoft Edge WebView2 Runtime**（Windows 11 通常内置；Win10 可从微软官网安装 Evergreen Runtime）。
- 麦克风输入（按住说话/常开模式）需要可用采集设备；纯文字输入可不需要。回答播放依赖系统语音。
- 截图与 UI 自动化需交互式桌面会话；锁屏、UAC 安全桌面、远程桌面切换等可能限制操作。
- 仅支持 sayhand.exe 运行的可视模型服务需要网络；API Key 与模型服务另需有效账号/额度。

### 隐私与安全

- AsterHand 没有自有服务器，不收集遥测。发送到所选视觉 API 的数据包括：屏幕截图、对话/任务文本、你的偏好、工具调用与结果；语音模式会把你选择的录音发送到独立语音 API。各第三方按其条款处理数据。
- 本机 `%USERPROFILE%\.asterhand` 保存偏好/审计历史与 DPAPI 加密密钥；`logs/` 默认不记录输入内容或截图，开启文字日志后请自行保护。
- AI 会真实点击和打字，可能看错或误操作。危险动作前确认；不要在无人看管时让它操作重要账户、财务或不可逆任务。

---

## 从源码编译

### 前置条件

- Windows x64 + Rust stable（edition 2024；本分支用 Rust 1.100.x 系列验证），`x86_64-pc-windows-msvc` 工具链。
- Visual Studio 2022 Build Tools，安装「使用 C++ 的桌面开发」。
- CMake 在 `PATH`（构建 vendored libopus）。
- 可选 NASM（更快 OpenH264 编码）。
- WebView2 Runtime 用于运行设置页。

### 构建

```powershell
# 建议把 CARGO_HOME 放在用户目录之外，避免依赖源码绝对路径带入用户名到二进制/调试信息
$env:CARGO_HOME = "D:\cargo-home"
git clone https://github.com/Singlongsong/asterhand.git
cd asterhand
cargo build --release
# 生成 target\release\sayhand.exe；同时有 src\bin\terminal.rs 构建的 terminal.exe 作为终端包装
```

发布时维护者可设置自己的仓库地址（用于设置窗「隐私」按钮）：

```powershell
$env:ASTERHAND_REPOSITORY = "https://github.com/Singlongsong/asterhand"
cargo build --release
```

生成第三方许可证清单（依赖实际安装的 crate 许可文件，不手写许可证正文）：

```powershell
python tools/third_party.py THIRD-PARTY-LICENSES.txt
```

### 测试

```powershell
$env:RUST_TEST_THREADS = "4"
cargo test --release -- --test-threads=4
# 也可只跑自定义 API/协议/配置专项
cargo test --release apis::tests:: -- --test-threads=1
```

注意：

- 上游完整测试的部分视觉基准依赖未包含在本次源快照中的 `testdata/sim/*.png` 私有夹具，因此这些特定测试会报找不到 fixture；其余可运行测试与新增 API 测试通过。详见发布检查报告。
- 可选的在线探测测试只在显式设置 `ASTERHAND_REAL_PROBE` / `ASTERHAND_REAL_SPEECH` 等环境变量时运行，普通测试不消耗额度。它们读取本机密钥，绝不写入仓库。

---

## 常见问题

**Q：为什么全新安装后一个 API 都没有？是不是坏了？**

A：不是。AsterHand 不内置任何服务商；先在 API 管理自行添加。原来的内置百炼已移除，百炼可按上文示例作为普通 Responses/Chat Audio 配置接入。

**Q：升级后为什么有一个「已迁移的 API」？我能删吗？**

A：它只是旧版本保留连接的兼容迁移结果，已没有内置地位，可以删除。若全新安装则不会出现。它会写入普通 `provider.<id>` 与 `api="responses"`，不依赖百炼专用运行路径。

**Q：每次截图都要重新设置思考强度吗？**

A：不用。每个 API 的强度保存后用于每次请求及首步规划；默认就是关闭 `none`。只要识别画面直接操作，保持关闭即可。

**Q：关闭思考了为什么模型还是表现得很慢/返回 reasoning？**

A：先确认模型/中转是否支持并遵守对应字段。Responses 可能忽略 `reasoning.effort:"none"`；Chat 要选对格式（OpenAI 风格、Qwen `enable_thinking`、`thinking.type`）。用抓包/中转日志检查实际请求体，能力探测也会校验发送字段。协议/服务端强制推理无法由客户端保证绕过。

**Q：一键获取模型失败怎么办？**

A：该功能依赖 `GET {Base URL}/models` 返回 OpenAI 风格数据；HTTP 错误会脱敏显示。若服务不提供、路径不同、或语音模型未被列出，直接手动填正确 Model ID 即可保存和调用。语音 `/models` 列出的所有模型不一定都能转写。

**Q：为什么能力测试失败但 API 显示 GET /models 成功？**

A：`/models` 只验证连通与列表；电脑操作还需要真实视觉、工具调用、流式、结构化参数和多轮工具回传。以五项报告为准，选择支持视觉 function calling 的模型与完整保留请求的中转。

**Q：支持哪些服务商？OpenRouter/硅基流动/火山/DeepSeek/OpenAI/百炼/中转站能用吗？**

A：代码不写死服务商列表；只要端点与模型实际兼容 Responses 或 Chat Completions（或语音两协议）即可添加。是否能用由该服务与你账号实测报告决定，README 不承诺所有模型兼容。

**Q：Key 在哪里保存？会进日志或 Git 吗？**

A：Key 通过 Windows DPAPI 加密在 `%USERPROFILE%\.asterhand\*.dat`，`apis.toml`/settings 只存槽位名与地址模型，不保存明文；源码默认配置与 Git 忽略规则排除了真实 `.env`、本地配置、日志、构建产物。错误信息会脱敏。

**Q：这个项目是原作者官方版吗？**

A：不是。AsterHand 是独立二次开发，遵循 MIT 保留原作者版权；原作者 Lenfaa 与上游 SayHand 不为本分支功能、Release 或行为背书。请勿把本分支问题反馈给原作者。

**Q：自定义 API 配置不工作，如何提供可公开的排错信息？**

A：贴出 AsterHand 版本、Windows 版本、协议类型、模型 ID（可脱敏）、五项能力报告文本和去掉 Key/个人路径的日志。不要上传 `settings.toml`、`apis.toml`、`.env`、`.asterhand` 或带隐私截图。

---

## 更新日志

完整记录见 [CHANGELOG.md](CHANGELOG.md)。

- **v0.3.0（AsterHand 首个公开独立版本）**：独立品牌与原创图标；纯自定义 API 管理；Responses + Chat Completions 完整视觉工具适配；独立自定义语音 API（Transcriptions / Chat Audio）；主模型与语音一键拉取模型列表；可配思考强度并默认关闭；DPAPI 隔离、兼容迁移、真实能力探测、文档与许可证整理。
- **前 Fork 开发阶段（上游 v0.2.0 基线上）**：先加入百炼原生适配，再升级多自定义 API 管理，随后按设计移除内置百炼入口并将视觉/语音统一为自定义；这些历史保留在 Git 与 `docs/history/`，不属于上游 Lenfaa 发布内容。

---

## 致谢

- **原作者 [Lenfaa](https://github.com/Lenfaa)** 设计并开发了上游 [SayHand](https://github.com/Lenfaa/SayHand)：桌面视觉 Agent 的核心理念、Windows 交互实现、动作执行器、捕获/跟踪/标注、提示词、设置体验与大量测试均源自上游。没有上游作者的 MIT 开源工作，就没有这个分支。
- 感谢 Rust 社区与所有开源 crate、OpenH264、Opus、WebView2/Windows 生态的维护者；许可证集合见 [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt)。
- OpenAI、DeepSeek、阿里云百炼、OpenRouter、硅基流动、火山引擎等名称属于各自权利人；提及仅用于说明可自行接入的兼容服务类型，不表示赞助或背书。
- 上游原始英文/中文 README 归档于 [`docs/upstream/`](docs/upstream/) 供溯源；当前安装说明以本 README 为准。

---

## 许可证与致谢

- 上游及本仓库整体适用 **MIT License**，完整原文保留在 [LICENSE](LICENSE)：`Copyright (c) 2026 Lenfaa`。不得删除、篡改该版权声明。
- AsterHand 的新增/修改部分同样以 MIT 条款发布；独立品牌、README、新功能和图标不改变上游代码的原始版权归属。详见 [NOTICE.md](NOTICE.md)。
- 第三方 Rust crate、原生库及 WebView2 SDK 的许可证正文/声明由工具从实际依赖包提取到 [THIRD-PARTY-LICENSES.txt](THIRD-PARTY-LICENSES.txt)；部分上游 crate 未随包携带独立 LICENSE 文件，清单末尾列明其 SPDX 表达式，发布/分发前请按 [docs/PUBLICATION_AUDIT.md](docs/PUBLICATION_AUDIT.md) 的未决事项复核。
- 本分支与 OpenAI、Microsoft、DeepSeek、Alibaba 等公司无隶属、赞助或官方背书关系。

---

<p align="right"><sub>AsterHand · 独立开源分支 · 基于 Lenfaa/SayHand（MIT）</sub></p>
