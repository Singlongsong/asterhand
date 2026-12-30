# Changelog / 更新日志

本项目遵循 [Semantic Versioning](https://semver.org/lang/zh-CN/) 版本号约定（预 1.0 阶段可能发生配置字段调整，并会记录迁移方式）。  
AsterHand 的版本线与原作者 Lenfaa 的 SayHand 发布线独立；下列历史条目区分上游基线与本分支工作。

## [0.3.0] — 2026-12-29 — 首个独立 AsterHand 公开发行候选

### 独立品牌与版权

- 项目名、窗口/托盘标题、程序资源 `ProductName`/`FileDescription`、命令行帮助统一为 **AsterHand**，Cargo 包名为 `asterhand`。**可执行文件仍命名 `sayhand.exe`**（Cargo `[[bin]] name = "sayhand"`，并由 `terminal.exe` 作为终端包装）：实测本机 WebView2 对改名后的 `asterhand.exe` 初始化控制器失败，而同一新构建保留 `sayhand.exe` 文件名可正常渲染。保留 EXE 文件名也便于旧快捷方式/升级兼容；它属于技术标识，不改变独立品牌声明。
- 新原创品牌图标：`assets/icon.ico`、`assets/icon-off.ico`、`docs/images/asterhand-logo.png`；保留继承自上游的运行时光球/指针美术并按 MIT 署名。
- 应用数据目录改为 `%USERPROFILE%\.asterhand`；新 API Key 槽使用 `ASTERHAND_API_<id>_KEY` / `ASTERHAND_SPEECH_API_KEY`。WebView2 的浏览器运行时缓存目录仍复用上游内部路径 `%LOCALAPPDATA%\SayHand\window`，以保证升级兼容；它不是用户资料目录、不会写入密钥或 API 配置。
- 从本分支旧品牌升级：旧 `apis.toml` 已物化的槽位名继续有效；DPAPI 密钥与 ChatGPT 凭据在新目录缺失时只读回退旧 `%USERPROFILE%\.sayhand`，新写入只进 `.asterhand`。旧聊天历史不自动搬移。
- 保留原始 `LICENSE`（MIT，`Copyright (c) 2026 Lenfaa`）；新增 `NOTICE.md`、`CHANGELOG.md`、完整 README、发布说明与第三方许可证清单；归档上游 README 到 `docs/upstream/`。

### 自定义模型与协议

- 移除所有内置服务商入口；全新安装不生成任何内置 API，所有服务均为用户配置。
- 新增 API 管理器：独立配置的名称、Base URL、Model ID、Responses/Chat Completions 协议、DPAPI 密钥槽、能力报告；支持添加、编辑、删除、使用、设为默认及重启持久化。
- 新增 Chat Completions 视觉/工具适配：图片 Data URI、现代 `tools/tool_calls`、SSE 工具参数分片还原、多轮 assistant/tool 回传、非流式 JSON 回退。
- 自定义 API 的 Responses 请求不发送官方账号专有扩展；按所选协议实际发送标准请求。
- 一键模型列表：`GET {Base}/models`，兼容常见 OpenAI 风格模型结构，下拉选择或手动填写；错误信息密钥脱敏，支持独立语音端点。

### 独立语音 API

- 主视觉与语音后端完全解耦：语音自己的 Base URL、API Key、Model ID、协议；删光视觉 API 不影响语音。
- 支持 OpenAI Audio Transcriptions multipart WAV 与 Chat Completions Audio（内联 WAV Data URL）。
- 旧配置自动迁移为普通可删除的 visual profile + 通用 Chat Audio 语音；旧内置账号代码只保留兼容路径，不再出现在主界面。

### 思考强度

- 每个视觉 API 新增持久化思考强度 `none`（默认，关闭）/ `low` / `medium` / `high`，同时写入 `effort` 与 `think`，主步骤和首步规划一致，适合“只识别画面、直接操作”。
- Responses：原生 `reasoning.effort`。
- Chat：可选默认 `reasoning_effort`（包含关闭时的 `"none"`）、`enable_thinking: false|true`、`thinking.type: disabled|enabled`、或不发送（不保证关闭）。
- 能力探测与真实传输使用配置值；变更强度使旧报告失效。界面明确告知二值格式没有级别、`omit` 不保证关闭及服务端可能忽略字段的边界。

### 质量、文档与发布工程

- 新增全屏自动隐藏：其他应用全屏且 AsterHand 处于待机时隐藏悬浮球，退出全屏自动恢复；隐藏状态下语音输入/转写、文字输入框、执行任务或确认会立即显现，回到待机后重新隐藏。`[screen] auto_hide_fullscreen` 默认开启可关闭。
- 内存优化：屏幕“刚才一闪而过”的回放缓存上限从 96 MB 降至 32 MB；单个时刻超过预算时也会丢弃，保证上限真实生效。内存紧张时可在设置中把 `[model] film = false` 完全关闭该可选缓存。
- 新增「开机自启动」开关（设置首页，默认关闭）：仅操作当前用户 HKCU Run 注册表项，直接启动当前可执行文件，无需管理员权限。
- GitHub/README 改为协议与能力介绍，不再按云服务商做示例或宣传；移除过时历史适配文档，`film` 设置说明同步更新。
- 新增/扩充单元、隔离 DPAPI 集成、真实 loopback HTTP 测试；见 README 与发布检查报告。
- `tools/third_party.py` 覆盖运行时与构建期 Cargo 依赖并从安装包原样提取许可证正文；生成 `THIRD-PARTY-LICENSES.txt`。
- 强化 `.gitignore` 与 GitHub issue 模板；清理私有/个人路径文档，新增 GitHub 发布文案与审计记录。

### 已知限制

- 上游部分测试依赖未随此快照分发的私有视觉 fixture（`testdata/sim/*.png`），这些特定测试不能独立运行；其余测试见审计报告。
- 12 个 Cargo 包未随 crate 附独立许可文件，只在清单中列出声明表达式，发布前需要人工确认随附/原生库许可；详见审计报告。
- Responses 中转是否遵守 `reasoning.effort:"none"` 无法由客户端强制；某些模型仍可能返回隐藏推理。
- Windows x64 桌面；非 OpenAI 原生协议不直接支持；未做商业代码签名。

## 本分支早期开发历史（均在 SayHand 品牌下，早于 0.3.0）

### Fork 0.2.x — 自定义 API 管理器与推理控制

- `a7959f0` 加入自定义 API 管理、Responses 与 Chat Completions 网关适配。
- `0a4ae17` 使 API 与语音完全自定义；加入 `/models` 一键获取及旧配置迁移。
- `7a45fb5` 明确旧配置迁移兼容边界。
- `b65a6a8` 加入每 API 思考强度，默认关闭，并覆盖四种 Chat 参数格式；仍使用旧品牌与旧数据目录。
- 早期曾尝试内置第三方服务适配，该方案后来被上述纯自定义架构完全取代；Git 历史保留该探索记录，当前文档不再按服务商展开。

## 上游基线

### SayHand v0.2.0 — Lenfaa

- 本仓库导入提交 `436d734`，对应上游 Lenfaa/SayHand `main` 的 `b1a8445` 快照。
- 原始功能、作者与许可说明见归档 [`docs/upstream/README.en.md`](docs/upstream/README.en.md)、上游仓库与原始 `LICENSE`。本文件不将上游工作记作 AsterHand 新增。
