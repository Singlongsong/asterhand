> **历史归档，不是当前使用说明。** 本文记录最初基于上游 SayHand v0.2.0 加入阿里云百炼专用适配的阶段。后续 AsterHand 已移除内置百炼入口、改为全部自定义视觉/语音 API；当前说明见 [API_MANAGER.md](../API_MANAGER.md) 和根目录 [README.md](../../README.md)。\n\n# 第三方 API 适配（阿里云百炼 / DashScope）

> **升级说明（自定义 API Manager）**：当前版本已移除内置百炼产品入口、整套视觉和语音都可以由用户自定义。设置页「API 管理」可添加、编辑、删除、测试、设为默认并切换任意 OpenAI Responses / Chat Completions 服务；语音识别单独填写 Base URL、Key、Model ID 和协议（Audio Transcriptions 或 Chat Audio）；主模型和语音都支持按 `/models` 一键获取可用模型。旧版内置百炼配置升级时自动迁移为普通可删除的用户 API，详见 [API_MANAGER.md](API_MANAGER.md)。下面关于百炼专用适配的手工说明只是旧版历史，不再代表当前产品界面。

这是 Lenfaa/SayHand 原版 v0.2.0（main `b1a8445` 快照）的本地增强版，保留 OpenAI 与 DeepSeek 原有行为，新增：

- **阿里云百炼作为一等服务商**：`api = "aliyun"`，默认 `base_url = https://dashscope.aliyuncs.com/compatible-mode/v1`，默认密钥环境变量 `DASHSCOPE_API_KEY`。
- **原生 Responses API 调用**：模型通过 `/responses` 看屏幕并流式返回函数调用；不再要求 OpenAI 或 DeepSeek 的 key。
- **兼容更多 SSE 实现**：接受 `data:{...}`（冒号后没有空格）与 `data: {...}`；若服务只在 `response.completed.response.output` 里给出完整的 `function_call`，也能收回并执行，不再必须依赖逐参数 delta 事件。
- **阿里云 Qwen3-ASR 语音转写**：`/chat/completions` + `input_audio`（base64 WAV），默认模型 `qwen3-asr-flash`，因此按住说话这条主路径也不需要 OpenAI/DeepSeek 的 ASR key。
- **设置窗口可选阿里云百炼**：首次向导、主页模型切换、账号页、语音识别选择、断开/更换 Key 都可像官方账号一样操作；key 仍由 Windows DPAPI 加密保存在 `%USERPROFILE%\.sayhand\DASHSCOPE_API_KEY.dat`。
- **其他兼容 Responses 的第三方网关**：自定义 `[provider.<name>] api = "openai" url = "https://..."` 时，只要 URL 不是官方 `https://api.openai.com/v1`，就改走普通 HTTP SSE 并本地重放上下文（原版对所有 `api = "openai"` 都尝试 OpenAI 专有 WebSocket，第三方网关一般没有）。

## 使用

1. 运行 `sayhand.exe`，首次向导选择「阿里云百炼」，粘贴百炼 API Key 后连接。也可以在现有的设置窗口：账号 → 阿里云百炼。连接时只请求免费的 `GET /models` 检查 Key。
2. 主页「模型」切到「阿里云百炼」。默认模型 `qwen3.8-flash`，如你的百炼空间用别的视觉模型，可直接改同目录 `settings.toml`：

```toml
[model]
provider = "aliyun"

[provider.aliyun]
api = "aliyun"
model = "qwen3.8-flash"          # 换成你有权限、且支持图片输入与函数调用的模型
url = "https://dashscope.aliyuncs.com/compatible-mode/v1"
key_env = "DASHSCOPE_API_KEY"
transcribe = "aliyun"
live = ""                         # 仅按住说话
effort = "none"                   # none/low/medium/high，或按模型支持的档位
think = "none"
```

- **专属业务空间 / Token Plan 网关**：把 `url` 改成你控制台给出的兼容地址（通常以 `/compatible-mode/v1` 结尾）。程序会请求 `{url}/responses`、`{url}/chat/completions`、`{url}/models`。
- **不想用设置窗口存 Key**：在 `sayhand.exe` 同目录放 `.env`，写入 `DASHSCOPE_API_KEY=sk-...`，或设同名用户环境变量。`settings.toml` 永远不接受真实 Key。
- **语音转写**：默认 `[transcribe.aliyun]` 未写时用 `qwen3-asr-flash`、北京地域地址跟随 `[provider.aliyun] url`，费用估算约 ¥0.39/小时。转写使用非流式整段请求，不支持边说边出字；松开说话键后等待识别完成。
- **成本估算**：百炼模型价格表与官方 OpenAI/DeepSeek 不同，`[provider.aliyun] price = { input=..., cached=..., written=..., output=... }` 可填每百万 token 美元单价。不填时原版会把未知模型按最贵的兜底价（输入 $8 / 输出 $40 每百万 token）保守估算，费用显示会偏高，设了 `[budget]` 上限时也可能提前停；请按你的百炼账单单价填写。
- **验证命令**（在 exe 同目录）：`sayhand.com check` 看配置/麦克风/截图；`sayhand.com prompt` 看实际发送的系统提示词。

## 边界

- 依赖百炼的 OpenAI 兼容 Responses 接口与 `/models`。请求体按原版 OpenAI 流程使用 `stream:true`、`store:false`、`reasoning.effort`、函数工具与 `previous_response_id`（仅用于本地重建上下文，不会要求服务端保存）；`detail:"original"`、`service_tier` 等 OpenAI 专有字段已对阿里云移除，`strict` 已从工具定义移除，`tool_choice` 改用百炼文档的 `allowed_tools` 强制调用。
- 百炼各模型的能力不同：必须选支持**图片输入 + 函数调用**的模型；思考强度档位也因模型而异，不支持的值请设为 `none`。
- 仅实现按住说话（`live = ""`）；百炼的常开实时语音/实时 ASR 没有接入，主页对阿里云隐藏「直接说话」。ChatGPT 订阅的 Live 逻辑原样保留给 OpenAI。
- 本补丁不是官方发布；原项目与修改部分均为 MIT。使用第三方服务时，屏幕截图、语音与文字会按你的配置发送到该服务商。
