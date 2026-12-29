# GitHub 发布信息与首页文案

> 将 `YOUR_GITHUB_USERNAME` 替换为你的 GitHub 账号；本文是提交到 GitHub 时可直接复制的内容，仓库尚未由发布整理流程推送。

## 1. 仓库名称建议

| 优先级 | 名称 | 理由 |
|---|---|---|
| 首选 | **`asterhand`** | 软件名、Cargo 包名、仓库名与数据目录一致，简短易记，独立于上游 `SayHand`；下载的 EXE 保留 `sayhand.exe` 兼容文件名 |
| 备选 | `asterhand-agent` | 名称已被占用时，用 `-agent` 明确定位桌面操作 Agent |
| 备选 | `asterhand-desktop` | 强调 Windows 桌面客户端 |
| 备选 | `asterhand-windows` | 若未来计划跨平台，可先用平台后缀 |

建议创建全新仓库（不要 fork 原仓库），默认分支 `main`。本项目是独立维护的衍生作品；若要满足 GitHub 的 fork 关系网络可另建 fork，但品牌化公开仓库建议作为新仓库发布，并在 README 首位标明来源。

## 2. 仓库 Description（简介）

**中文（推荐，约 100 字符）：**

> AsterHand：基于 SayHand（MIT）二次开发的 Windows 桌面语音 Agent。自带独立 API 管理，可接任意兼容视觉/语音模型，默认关闭思考。

**English（GitHub About 也可用）：**

> An independent, MIT-licensed Windows desktop voice agent forked from SayHand, featuring bring-your-own multimodal APIs, separate speech backends, model discovery, and thinking-off-by-default controls.

GitHub About 的 Website 可暂留空或填发布后的 Pages/文档地址；不要填上游作者仓库。README 语言与仓库默认语言均可设置为中文。

## 3. Topics 标签

```text
windows
rust
desktop-agent
computer-use
voice-assistant
speech-to-text
ai-agent
multimodal
openai-compatible
chat-completions
byok
speech-recognition
windows-automation
mit-license
```

按 GitHub Topics 习惯使用小写连字符；没必要加入 `official`、`sayhand` 等会暗示官方关系的标签。可在 GitHub About 中提及 fork 来源，但不要把品牌主描述写成“SayHand 官方”。

## 4. 首次 Release 标题

```text
AsterHand v0.3.0 — First Independent Release
```

中文页面标题可为：

```text
AsterHand v0.3.0｜首个独立版本：自定义 API、独立语音、思考默认关闭
```

Tag 推荐：`v0.3.0`（轻量 tag 或 annotated 均可）。上传源码 ZIP、可选 Windows x64 发布 ZIP；Release 资产旁附 `THIRD-PARTY-LICENSES.txt`、`LICENSE`、`NOTICE.md`、`CHANGELOG.md`。不要把带个人配置/密钥的本地运行目录打进包。

## 5. Release 更新说明（可直接粘贴）

```markdown
# AsterHand v0.3.0

**The first independent AsterHand release, based on the MIT-licensed SayHand by Lenfaa.**

> Not an official SayHand release and not endorsed by its author. Original code remains Copyright (c) 2026 Lenfaa under MIT; attribution and modification scope are documented in LICENSE, NOTICE.md and README.md.

## Highlights

- **Independent identity** — AsterHand product name, windows/tray resource metadata, original brand icon, `.asterhand` user data directory and new documentation. The executable filename remains `sayhand.exe` for verified Windows WebView2/upgrade compatibility.
- **Bring your own visual API** — add/edit/delete/use/default multiple profiles, each with its own DPAPI-encrypted key slot; no built-in provider or bundled key.
- **Responses + Chat Completions adapters** — real screenshots, structured `act` tool calls, SSE argument deltas, multi-turn tool results and a two-turn capability probe.
- **Separate speech API** — configure OpenAI Audio Transcriptions or Chat Completions Audio independently from the visual model.
- **One-click model discovery** — `GET /models`, common response shapes, choose from a dropdown or type the model ID manually.
- **Configurable thinking effort, off by default** — `none/low/medium/high` for Responses native `reasoning.effort`; Chat supports `reasoning_effort`, `enable_thinking`, `thinking.type`, or omitting the field. Default `none` favours direct screenshot recognition and action.
- **Migration safety** — old self-hosted SayHand-fork profiles and encrypted keys remain readable; legacy Bailian-only entries become ordinary editable custom profiles. Built-in Bailian is no longer required or bundled.
- **Licensing & security housekeeping** — unchanged upstream MIT text, NOTICE, CHANGELOG, third-party licence inventory, stronger `.gitignore`, public-release audit.

## Install

1. Download the Windows x64 ZIP from Assets and extract to a dedicated writable folder.
2. Run `sayhand.exe`; Windows 10 2004+ or Windows 11 x64 and WebView2 are required.
3. Open **API 管理**, add your Base URL, API Key and Model ID, fetch models or enter one manually, run **测试连接与能力**, then save.
4. Optionally configure a separate speech recognition API. No API key ships with this project.

## Verification & known limitations

See `docs/PUBLICATION_AUDIT.md` in the source archive for exact tests run, security findings and unresolved third-party licence questions. This build is not commercially code-signed. Some upstream visual regression tests require fixtures that are not publicly distributed. Model compatibility and provider behaviour (including whether `reasoning.effort: none` is honoured) must be verified with your chosen service.

## Credits

SayHand was designed and developed by Lenfaa: https://github.com/Lenfaa/SayHand. Thank you to the upstream author and all open-source dependency maintainers.
```

## 6. 项目首页展示文案

### 首屏主标题 / Hero

> **AsterHand**  
> 看见屏幕，听懂你，替你操作 Windows。  
> 你的模型，你的 Key，你的桌面助手。

### 首屏副文案（短）

> 用自然语言操作 Windows：AsterHand 将屏幕截图交给你选择的视觉模型，把返回的工具调用变成真实鼠标键盘动作。独立的 API 管理、自定义语音后端、模型一键获取，默认关闭思考，识别画面后直接行动。基于 Lenfaa 的 SayHand（MIT）独立二次开发。

### 首页功能卡片（3–6 个）

1. **自带模型，不锁定供应商** — OpenAI Responses / Chat Completions 兼容端点自由添加；Base URL、Key、Model ID 由你掌控。
2. **真实可操作，不是聊天壳** — 截图、规划、点击/输入/热键/标注；五项能力探测验证视觉工具协议，不只是测 `/models`。
3. **语音也能完全自定义** — Whisper 风格转写或 Chat Audio，独立加密、独立切换，不绑架视觉 API。
4. **只做识别，就别浪费推理** — 每 API 可配思考强度，默认关闭；也允许你按模型选择正确的 Chat 参数格式。
5. **本地优先** — Windows DPAPI 加密密钥，没有 AsterHand 自有服务器；配置和日志掌握在自己电脑。
6. **开源透明** — MIT、保留原作者版权；Git、变更日志、依赖许可证与发布审计可逐项查验。

### 首屏行动按钮（发布后）

- 主按钮：`下载 Windows 版`
- 次按钮：`阅读 API 配置教程` → README 的“自定义 API 配置教程”
- 第三按钮：`查看更新日志` → CHANGELOG.md

### 页脚必要的法律/归属文字

> AsterHand 是基于 Lenfaa/SayHand（MIT）的独立二次开发项目，非上游官方发布，亦未获其背书。原代码版权归 Lenfaa 所有；本项目保留原始许可证和署名。OpenAI、Microsoft、DeepSeek、Alibaba 等名称仅用于说明兼容性或服务类型，商标归各自权利人。

### Open Graph / 分享卡片建议

- 标题：`AsterHand — 你可自由接入模型的 Windows 桌面助手`
- 描述：`自定义视觉与语音 API，多模型切换，默认关闭思考。MIT 开源，基于 SayHand 的独立二次开发。`
- 预览图：暂时使用 `docs/images/asterhand-logo.png` 与新界面截图组合成 1200×630；不要截入真实密钥或私聊。若后续制作，仅使用原创 AsterHand 图标和本项目截图。

## 发布前必须替换/确认

1. `YOUR_GITHUB_USERNAME`：README 克隆命令、Cargo 构建示例、设置窗口隐私按钮默认链接及 GitHub 描述中的账号占位符；正式二进制建议以 `ASTERHAND_REPOSITORY=https://github.com/<你的账号>/asterhand` 重新构建。
2. 新品牌名可在正式注册前做一次 GitHub、商标/公司名和 npm 等检索；本整理按“AsterHand”执行，未代表法律层面的商标可用性检索。
3. 仅推送源码/文档/确认有权分发的原创建模素材；不要推送本地 `target/`、`settings.toml`、`apis.toml`、`.sayhand`、`.asterhand`、日志或含真实 Key 的 Release ZIP。
