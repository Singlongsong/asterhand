# AsterHand 自定义 API 管理（视觉 + 独立语音）

这个版本不再内置任何服务商。OpenAI、DeepSeek、阿里云百炼、OpenRouter、硅基流动、火山引擎、第三方中转站或自建服务，全部由用户在 **API 管理** 里自行填写。设置界面、首次引导、模型切换、语音选择、默认配置和所有新建/迁移后的运行路径都不再使用百炼专用逻辑或内置 Key；是否可用只由接口协议和模型本身能力决定。源码仅保留旧版 `aliyun` 字段的只读迁移兼容分支，让尚未打开新版界面的旧配置也能先启动再自动转换，转换后不再使用它。

## 1. 主视觉/操作 API

主页进入 **API 管理 → + 添加 API**：

| 字段 | 说明 |
|---|---|
| API 名称 | 自己起名，例如“我的中转站” |
| API Base URL | 例如 `https://example.com/v1`；误贴末尾 `/responses`、`/chat/completions` 或 `/models` 会自动去掉 |
| API Key | 独立 DPAPI 加密保存；编辑时留空保持原 Key |
| Model ID | 可直接手填，也可点 **一键获取可用模型** 后从列表选择 |
| 协议 | OpenAI Responses API 或 OpenAI Chat Completions API |

远程地址必须 HTTPS；只有 `127.0.0.1`、`localhost`、`[::1]` 本机回环地址允许 HTTP。保存新 API 后立即生效。列表支持 **使用**（只切换当前）、**设为默认**（加默认标记并立即使用）、**编辑**、**删除**。每个 API 独立 `[provider.<id>]` 与独立 DPAPI 槽位，改/删一个不会动其它 API；每一个都可以删除，包括从旧版本迁移来的记录。

操作测试 **测试连接与能力** 会真实发送两轮请求（默认主模型）而不是只测 `/models`：

1. 生成一张纯红色 64×64 PNG，要求模型调用 `asterhand_probe` 返回颜色和嵌套结构 `ops:[{do:'click',x:32,y:32}]`。
2. 校验：图片确实被理解（`red`）、工具调用合法、SSE 流式数据事件、嵌套结构化参数。
3. 第二轮把第一轮的工具调用和 `function_call_output`（返回 `color=blue`）发回，要求模型改用工具结果的 `blue`、`ops:[]`，验证多轮与工具结果回传。

五项全都通过才显示绿色“已验证兼容”；任何失败都展示具体原因，不会把纯文本聊天模型伪装成电脑操作模型。测试消耗两轮少量 tokens。保存新草稿后再点已保存项的“测试连接”，报告会持久化并在重启后保留。

协议适配边界：

- Responses：`POST {Base}/responses`，`stream=true` 的 `response.*` SSE；通用配置使用标准字段、无状态重放，不依赖服务端保存 `previous_response_id`。
- Chat Completions：`POST {Base}/chat/completions`，把 AsterHand 内部请求转换为 Chat `messages`（系统指令、Data URI 截图 `image_url`、assistant `tool_calls`、`tool` 回传），并把分片 `delta.tool_calls` 实时还原为原来的 Responses 事件驱动同一个 `Reader`/执行器。如果网关忽略 `stream=true` 回普通 JSON 也能读取，但探测会明确标流式未通过。仅支持现代 `tools/tool_calls`，不支持旧 `functions/function_call` 或非 OpenAI 原生协议（Anthropic/Gemini 原生格式需经中转转换）。

### 思考强度（推理强度）

每个自定义 API 都有独立的 **思考强度**：`none`（关闭，默认且推荐）、`low`、`medium`、`high`。它同时写入该 provider 的 `effort` 和 `think`，所以正常画面识别和首步规划都不会额外思考；只做看屏幕、点鼠标、打字时关闭通常最快、最省 token。编辑旧配置时缺省也按 `none` 处理。修改强度会让旧能力报告失效，需要重新测试。

- **Responses API**：使用原生 `reasoning: {"effort": "none" | "low" | "medium" | "high"}`。默认的 `none` 就是明确要求服务端不思考；如果某个中转/模型不支持 `none` 或自行忽略该字段，只能由该服务商支持范围决定，AsterHand 不会假装它已生效。
- **Chat Completions API** 没有统一的思考开关，所以编辑页另有“Chat 思考参数格式”：
  - `reasoning_effort`（默认，OpenAI 风格）：发送顶层 `reasoning_effort: "none" | "low" | "medium" | "high"`。
  - `enable_thinking`（Qwen / DashScope 兼容）：关闭发 `enable_thinking: false`，低/中/高只发 `enable_thinking: true`（该字段只有开关，没有分级）。
  - `thinking_type`（DeepSeek / 火山等 `thinking.type`）：关闭发 `thinking: {"type":"disabled"}`，低/中/高发 `{"type":"enabled"}`（同样只有开关）。
  - `omit`：不发送思考字段，使用模型默认；无法保证关闭。

探测请求也使用该 profile 实际保存的强度与格式；能力测试会额外核对请求体确实携带了对应的关闭字段。若中转站不识别所选格式或模型只能思考，请按服务商文档选对格式或更换模型；界面会如实显示所选值，不会暗中切换成别的字段。

## 2. 自定义语音识别 API（与视觉完全独立）

API 管理页底部是 **语音识别 API** 卡片，进入后单独填写自己的 Base URL、API Key、Model ID 和协议，**不复用任何主视觉 API 的地址或 Key**。Key 放在独立 `%USERPROFILE%\.asterhand\ASTERHAND_SPEECH_API_KEY.dat`，切换视觉 API、删除全部视觉 API 都不影响语音配置和密钥。

支持两种常见语音接口：

1. **OpenAI Audio Transcriptions**（`transcriptions`）：`POST {Base}/audio/transcriptions`，multipart/form-data 上传 `speech.wav` 与 `model`，读取响应 JSON 的 `text`。适合 Whisper 类兼容服务，如 `whisper-1`、`gpt-4o-transcribe` 或兼容网关上的 `FunAudioLLM/SenseVoiceSmall` 等（模型名以服务商 `/models` 返回及实际支持为准）。
2. **Chat Completions Audio**（`chat_audio`）：`POST {Base}/chat/completions`，发送 `messages` 里 `type:"input_audio"` 的 base64 WAV Data URL，读取 `choices[0].message.content`（字符串或文本片段数组）。用于支持这种输入格式的语音模型，例如 `qwen3-asr-flash` 或同类兼容服务。只发送通用字段 `model/messages/stream:false`，不发送某个厂商专属的 `asr_options`。

语音配置保存后写入 `settings.toml` 的 `[transcribe.custom]`（协议、模型、地址、独立 `key_env`），每个由本程序管理的视觉 provider 的 `transcribe` 固定为 `"custom"`。没有配置语音 API 时，程序仍可启动、看屏幕、控制鼠标键盘和文字输入，只是按住说话暂不可用；配置后即时作为语音后端，重启保留。可在语音页同样点 **一键获取可用模型**：使用当前输入框里的地址和 Key（编辑已保存语音配置时 Key 留空则使用独立保存的语音 Key）调用 `GET {Base}/models`。

语音识别是否支持某模型取决于该模型/网关是否真的实现上述两种协议之一；`/models` 只负责列出 ID，不代表每个列出的模型都能转写。

## 3. 一键获取可用模型

主 API 编辑页与语音编辑页的 Model ID 下都有 **一键获取可用模型**：

- 后端 `GET {Base URL}/models`，带 `Authorization: Bearer <当前输入的 Key>`；同一编辑页里 Key 留空且是已保存配置时使用该配置自己的 DPAPI Key。新草稿未填 Key 时发无鉴权请求（适合本地无 Key 服务）。
- 兼容常见返回：`{"object":"list","data":[{"id":"..."}]}`、`{"models":[{"id":"..."}]}` / `{"models":[{"name":"..."}]}`、字符串数组、对象里的 `model` 字段；去重并按名称排序。
- 前端显示已获取数量和下拉列表，点选即填入 Model ID；仍保留手输入口。若只返回一个模型且当前为空会自动选中。
- HTTP 错误/非 JSON/空列表显示明确原因；错误文本中的 Key 经 `Key::redact` 清洗，不返回给界面明文 Key。

该功能依赖服务端提供 OpenAI 风格的 `GET /models`。有的服务商不提供或路径不同，此时仍可手动填写 Model ID，不影响保存和实际调用。

## 4. 安全、持久化与数据迁移

- 程序目录（与 `settings.toml` 同目录）的 `apis.toml`：只保存显示名、协议、Base URL、Model ID、生成的 provider id、Key 槽位名和最近能力报告，不含 Key 明文。
- 新安装中每个视觉 API 独立 `%USERPROFILE%\.asterhand\ASTERHAND_API_<id>_KEY.dat`；语音独立 `%USERPROFILE%\.asterhand\ASTERHAND_SPEECH_API_KEY.dat`；均使用 Windows DPAPI（当前 Windows 用户绑定）并由 `Safe::put/get/cut` 管理。界面状态只返回 `hasKey`，从不读回 Key。错误信息脱敏，Key 只放请求 `Authorization` 头，不进 URL、配置、日志。
- **从 SayHand 品牌前缀版本升级**：新版本的应用数据目录为 `%USERPROFILE%\.asterhand`。已有 DPAPI 密钥/登录文件在新目录缺失时可只读回退到旧 `%USERPROFILE%\.sayhand`；已在 `apis.toml` 中记录旧 `SAYHAND_API_*` / `SAYHAND_SPEECH_API_KEY` 槽名的配置继续可用，删除密钥时新旧槽一并清除。新建的 API 和语音只使用 AsterHand 槽名。
- `apis.toml` 先写 `.part` 再原子替换；settings 更新只改目标行。重启重新读盘，配置、密钥槽、默认/当前选择、语音配置、测试报告均保留。
- **从上一版升级**：上一版的内置百炼不是直接丢弃，而是自动迁移为普通用户配置——普通 `Responses` API（名字“已迁移的 API”，无内置标志，可编辑/删除/设为默认），以及独立的通用 `ChatAudio` 语音配置（`qwen3-asr-flash`）。旧语音 Key 从原 DPAPI 槽一次性复制到新的独立语音槽，原 Key 保留给迁移后的视觉配置。迁移后 `apis.toml` 不再含 `builtin`，`settings.toml` 使用 `api="responses"`、`transcribe="custom"` 和 `[transcribe.custom]`。若从更早版本只有 `settings.toml` 没有 `apis.toml` 也同样迁移。全新安装不创建任何 API，也不再写入内置百炼配置。
- 旧版官方 OpenAI/ChatGPT/DeepSeek 账号入口仍保留在后端兼容路径中；界面不再显示内置阿里云百炼入口（首次引导、模型切换、旧语音选择均已移除）。新用户直接走自定义 API 即可。

## 5. 测试与验证

- Chat 适配：截图/工具/多轮回传转换、分片 `delta.tool_calls` 驱动 `Reader`、非流式 JSON 回退。
- 真实 loopback HTTP/SSE：Chat 与 Responses 两种主模型协议各发两轮，检查 Bearer、`/v1/chat/completions` 或 `/v1/responses`、图片 Data URI、工具调用与第二轮工具结果；`GET /models` 成功解析排序、错误脱敏。
- 隔离临时 Windows 用户下的 DPAPI 集成测试：全新安装无内置、两套视觉 API 独立保存/编辑/删除、默认与临时切换、独立语音保存/改协议不改视觉、删除全部视觉后语音 Key 和配置仍在、真实 `Config::load` 解析生成配置、能力报告重启持久化、旧百炼 store/settings 自动迁移后普通删除且语音保留。
- 语音转写器原有 DeepSeek/OpenAI 测试保留；实际用离线合成的 16 kHz WAV（“Open Notepad and type hello world.”）调用通用 `ChatAudio` 后端，`qwen3-asr-flash` 未借助任何 `aliyun` 专用运行时，0.90 秒返回可匹配的英文转写（“Open Notepad and type "Hello World."”，输出中有一个换行）。OpenAI Whisper 风格的 multipart `/audio/transcriptions` 由保留的原有测试和自定义配置解析共同覆盖。
- 思考控制：单元测试覆盖四种 Chat 参数格式/强度映射；真实 loopback HTTP 探测断言 Chat 请求含 `reasoning_effort:"none"`、Responses 请求含原生 `reasoning.effort:"none"`；隔离 DPAPI 集成测试断言默认保存为 `effort="none"`、`think="none"`，修改为高强度和 `enable_thinking` 后 `Config::load` 与 settings.toml 一致，且只改目标 profile。
- 实际已配置的 `qwen3.8-flash` 通过普通自定义 `Responses` 配置（`api="responses"`，非 `aliyun`）运行能力探测，五项全部通过（约 2.0 秒）。
- 最终 GUI 实测：API 管理显示普通可删除的自定义配置与独立“语音识别 API / Chat Audio”卡片；主模型和语音编辑页的“一键获取可用模型”都实际从已配置的 DashScope `/models` 拉回 197 个 ID；升级用户的旧 DPAPI 槽可读取，新建配置写入 AsterHand 独立槽位。
