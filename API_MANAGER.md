# SayHand 自定义 API 管理

SayHand 0.2.0 API Manager 版允许把任意 **OpenAI 兼容接口**作为电脑操作 Agent 的视觉/操作模型。服务商名称不写死在代码里：只需填写 API 名称、API Key、API Base URL、Model ID，并选择协议。

## 使用

1. 启动 SayHand，打开设置；主页有 **API 管理**，首次引导页有 **自定义 API**。
2. 点击 **+ 添加 API**，例如：

   | 字段 | 示例 |
   |---|---|
   | API 名称 | 我的中转站 |
   | API Base URL | `https://example.com/v1` |
   | Model ID | `deepseek-chat` |
   | 协议 | OpenAI Chat Completions API |
   | API Key | 该服务签发给你的 Key |

3. 点击 **测试连接与能力**。测试会真实发送两轮请求并逐项显示结果（见下）。
4. 点击 **保存配置**。新保存的 API 立即成为当前使用中的 API，重启后仍然保留。可以继续添加其它 API。
5. 在列表里：
   - **使用**：立即切换到该 API 与模型，不重启；其它配置和密钥不动。
   - **设为默认**：给它加默认星标并立即使用。之后切换临时使用的 API 不会丢掉默认标记；删除当前/默认配置时也会优先回退到有效配置。
   - **编辑**：改名、换地址、换模型或换协议；Key 留空表示保留原 Key。改动模型/地址/协议会使旧能力报告失效，需要重新测试。
   - **测试连接**：重新验证已保存的配置，结果写入该配置并显示。
   - **删除**：只删除这个 API 的配置、`[provider.<id>]` 段和它独占的 DPAPI 槽位。内置百炼受保护，不能删除，但可以编辑名称、地址、模型和 Key。

Base URL 填到版本根路径即可（如 `https://xxx/v1`）；误贴末尾 `/responses` 或 `/chat/completions` 会自动去掉。远程地址必须 HTTPS，只有本机回环地址允许 HTTP，避免 Key 明文过网。

## 支持的两类协议

- **OpenAI Responses API**：`POST {Base URL}/responses`，`stream=true` 的 SSE `response.*` 事件。按 SayHand 原有工具调用事件读取（`response.output_item.added`、`response.function_call_arguments.delta/done`、`response.completed`）。通用 Responses 配置使用标准 `tool_choice: "required"`、无需 `service_tier`，并采用无状态回放（不依赖服务端 `previous_response_id` 记忆）。
- **OpenAI Chat Completions API**：`POST {Base URL}/chat/completions`，`stream=true` 的 `chat.completion.chunk` SSE。适配层把 SayHand 的指令、多模态用户消息、助手 `tool_calls`、`tool` 结果转成 Chat `messages`；把流式 `delta.tool_calls`（可跨多个分片）重新拼成原有的 Responses 事件，直接驱动同一个 `Reader`/执行器。所以不是只支持文字聊天：屏幕截图作为 `image_url: {url: "data:image/...;base64,..."}` 输入，工具参数流式增长时依然可以在完整到达前提前执行动作。若网关忽略 `stream=true` 直接返回普通 `chat.completion` JSON，适配器也能读取，但能力测试会把“未观察到 SSE 流式响应”明确标为未通过。

Chat 适配只发送通用字段：`model/messages/stream/tools/tool_choice/max_tokens`；不发送只属于 OpenAI 官方专有的 `store/service_tier/reasoning` 等字段。`tool_choice` 使用 `auto`，因为部分兼容服务拒绝 `required`；系统提示和工具描述仍要求模型调用 `act`。只接受标准 `tools[].function` 与 `delta.tool_calls`，不实现各家私有的函数调用协议。模型自身的思考内容不会成为可见文本或动作。

不写死任何厂商：OpenAI、DeepSeek、阿里云百炼、OpenRouter、硅基流动、火山引擎、各类中转站等，只要某个模型及其部署真正提供上述两种兼容协议之一即可自行添加。模型是否“能聊天”不等于“能操作电脑”，最终以能力测试为准。

## 真实能力测试说什么

测试不是 `/models` 连通性检查，也不是只发一句“你好”。它生成一张纯红色 64×64 PNG，发送给所填端点，并要求通过名为 `sayhand_probe` 的函数返回：

- 图片主色的枚举值 `color`；
- 一个嵌套结构化桌面操作数组 `ops`，其中包含 `{do:"click", x:32, y:32}`。

第一轮结果逐项判定：

1. **图片输入与截图理解**：工具参数里的颜色必须正确为 `red`；只连通但看不见图、拒收图片或颜色错误都不通过。
2. **工具 / 函数调用**：必须实际返回 `sayhand_probe` 且 arguments 是合法 JSON；纯文字回复不通过。
3. **流式响应（SSE）**：必须收到至少两个数据事件（Chat 还统计参数增量片段）；普通 JSON 或单个事件不算流式通过。
4. **SayHand 结构化操作指令**：嵌套 `ops` 的字段/枚举/坐标必须符合要求，验证模型不是只会返回扁平文本或任意字符串参数。

随后把第一轮的 `function_call` + `function_call_output`（内容 `color=blue`）按无状态重放方式发回第二轮，要求模型再次调用工具并把颜色改为工具返回的 **blue**、`ops` 为空数组。这一轮同时检验：

5. **多轮对话与工具结果回传**：必须是 `blue`（而不是继续看图报 `red` 或索性只回文字），证明工具调用历史与 `tool`/`function_call_output` 回传路径对这个服务有效。

五项全部通过才显示绿色“已验证兼容”；任何一项失败都会显示红色报告、具体失败原因和“该模型不能作为 SayHand 主视觉操作模型”。网络/鉴权错误也作为连接失败直接显示。报告只包含模型输出片段、状态与耗时，不包含 Key。测试或保存不会阻止你稍后重试；但未经通过验证的模型可能在实际操作中无法执行动作，界面不会把它伪装成兼容。

测试真实发送到所填端点，会消耗该服务少量 tokens（两轮，含一张极小图和工具 schema）。代理服务若把 `/v1/responses` 或 `/v1/chat/completions` 错误路由到别的接口、剥离图片、丢弃工具历史、返回非标准事件，报告会如实失败。

## 安全与持久化

- 程序所在目录（与 `settings.toml` 同目录，即 `Home`）下的 `apis.toml`：仅保存显示名、协议、Base URL、Model ID、生成的 provider id、Key 槽位名和最近测试报告。**没有 Key 明文**。请先把程序解压到固定可写目录再长期使用；从压缩包临时目录直接运行时 Windows 可能在退出后清理该目录。
- `%USERPROFILE%\.sayhand\SAYHAND_API_<id>_KEY.dat` 等：每个自定义 API 独立一个 Windows DPAPI 槽位（`CryptProtectData`，绑定当前 Windows 用户），由 `Safe::put/get/cut` 写入/清除；设置页只拿得到 `hasKey: true/false`，从不把 Key 读回界面。内置百炼继续沿用原有 `DASHSCOPE_API_KEY.dat`，原 Key 不迁移、不覆盖。
- 运行时配置仍由原有 `[provider.<id>]` / `[model].provider` 驱动：每个 API 有独立段，修改/删除一个只改它自己的段，不改其它段。`apis.toml` 先写 `.part` 再原子替换。重启只重新读这两个文件，因此配置、默认/当前选择和密钥长期保留。
- 编辑已有 API 时 Key 留空不会覆盖旧密钥；删除只清掉该 profile 独占槽位。
- 错误信息先经过 `Key::redact`，不打印 Key；测试请求只把 Key 放进 `Authorization: Bearer` 头，不写入 URL/日志/状态。页面本身 CSP `default-src 'none'` 且不加载任何外部资源；新增的 API 管理代码不发起网页请求，网络请求都发生在 Rust 后端测试函数中。
- 不做明文凭据导出：迁移到另一 Windows 用户/机器后需要在界面重新填 Key。

## 保留的原有功能与独立语音

- 内置阿里云百炼配置在首次打开 API 管理时从现有 `settings.toml` 无损接纳，运行时仍用 `aliyun` 专用适配（DashScope Responses + `qwen3-asr-flash`）。原有 `[provider.aliyun]` 字段、Key、提示词目录和设置都保留。
- 语音识别独立于主视觉模型：API 管理页底部“语音识别”可选 `阿里云百炼 qwen3-asr-flash` / `OpenAI gpt-transcribe` / `DeepSeek asr`，对应原有 `[transcribe.*]` 后端与各自原始凭据。所选服务写入受管 API 段的 `transcribe`，与主 `api/model/url/key_env` 分开；切换主视觉 API 不会改变语音选择，换视觉模型也不会换 ASR 模型。
- 原有 OpenAI 官方账号 / ChatGPT 订阅 / DeepSeek 官方账号入口仍保留在主设置页，不强制迁移。若当前启用自定义 API，主页会显示模型名及 API 管理入口；切回官方账号可继续使用原账号页。
- 截屏尺寸、屏幕标注、鼠标键盘执行器、`act` 等工具 schema、多轮 `telling_all`、错误修复、记忆偏好等均沿用原实现。Chat Completions 只是新增同一内部事件协议的另一条传输/格式适配。

## 已知边界

- 只有官方兼容的 Responses 或 Chat Completions 形态被支持；Anthropic Messages、Gemini 原生 generateContent 等非 OpenAI 协议需由中转站转换为兼容格式后再添加。
- 未实现 Chat 的旧式 `functions`/`function_call` 字段（只支持现代 `tools`/`tool_calls`）、仅文本模型、或没有函数工具/图像能力的服务无法作为 SayHand 主模型；测试会报告失败。
- Chat Completions 通常不保证前缀缓存命中，长任务费用与上下文长度、供应商计费有关；UI 兼容性报告不包含价格。
- 我们没有各个商业服务商的实测 Key，因此自动化用真实 loopback HTTP/SSE 网关验证两种协议、图片、分片工具调用与两轮回传；对用户已配置的阿里云百炼可运行 UI “测试连接”或文档所述的真实探测确认账户/模型的实际表现。
- 连接测试只能证明探测时该端点和模型满足五项能力，不保证中转站后续不换模型或降低流式/工具支持；更换地址或模型后请重新测试。

## 本次构建的验证记录（2026-12-29）

- Release 单元测试新增项全部通过：Chat 请求转换与分片流到 `Reader`、Chat 忽略 `stream` 时的 JSON 回退、Responses SSE、两种协议的 loopback 真实 HTTP 两轮探测（含截图 Data URI、Bearer 头、第二轮回传 `tool_call_id`/`function_call_output`）、DPAPI 隔离的 API 增删改/默认与临时切换/重启持久化/报告持久化/真实 `Config::load`。
- 真实阿里云百炼已配置账户（`qwen3.8-flash`，华北2）：通过五项能力探测，耗时约 **2.5 秒**；第一轮识别红色并返回完整结构化 `ops`，第二轮正确采用工具结果 `blue`。这次探测会消耗两轮少量 token。
- 原版官方 OpenAI/DeepSeek 外网账户未在本次交付中重新登录消耗额度；DeepSeek 无状态多轮前缀回放的原测试已恢复通过，原有 Provider 行为保持不变。
