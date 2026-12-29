# NOTICE — 版权、上游致谢与二次开发范围

AsterHand 是一个独立维护的开源二次开发项目。本文件用于明确上游作品、原作者声明及本项目修改范围；它不替代或修改 [`LICENSE`](LICENSE) 中的 MIT 条款。

## 1. 上游作品与原作者

- **上游项目**：SayHand
- **原作者**：Lenfaa
- **上游仓库**：<https://github.com/Lenfaa/SayHand>
- **上游许可证**：MIT License
- **原始版权声明**：`Copyright (c) 2026 Lenfaa`

本仓库根目录的 [`LICENSE`](LICENSE) 与上游仓库的 MIT 许可证全文一致，版权行、许可授予、使用条件和免责声明均未删除、替换或改写。任何复制、修改、再分发本项目的个人或组织都应保留该文件及其中的版权与许可声明。

本仓库的本地 Git 历史以 `436d734` 导入上游 v0.2.0 的 `main`（`b1a8445`）快照；其后提交是本分支的开发历史。公开前另经 GitHub 只读核对上游 `LICENSE` 与 SPDX 元数据（2026-12-29）：上游为 MIT，原始版权为 Lenfaa。归档的上游说明位于 [`docs/upstream/`](docs/upstream/)，那是原作者文字，不属于 AsterHand 新写内容。

## 2. 独立品牌声明

**AsterHand 不是 Lenfaa 的官方发行版，也未获得 Lenfaa、OpenAI、Microsoft、DeepSeek、Alibaba 或任何模型/云服务商的赞助、认证或背书。** 原作者不为本分支的新功能、文档、二进制发行包或任何行为负责。

“AsterHand”是本分支采用的独立项目名称；上游“SayHand”名称、原作者署名和原始版权信息始终保留用于事实性溯源与致谢，不表示官方关联。原项目名称/Logo 的权利归其原权利人；本项目不主张对其拥有排他权利。

## 3. 原作者与继承代码

以下核心实现继承自 Lenfaa 的 SayHand，版权属于原作者，本分支仅在其上适配或保持兼容：

- 桌面屏幕捕获、显示器枚举、裁剪、画面跟踪、覆盖层与屏幕标注。
- 动作工具协议与执行器、键鼠输入、指针租约、暂停/确认/安全停止。
- 音频采集、VAD/语音链路、提示词机制、记忆/历史/日志/费用账本。
- Windows 窗口/托盘基础框架、设置页面原结构、上游默认提示词与测试。

仓库中未被本分支后续提交改动的源文件属于上游快照；`git diff 436d734 -- <path>` 可审查每个文件的后续变化。

### 继承的上游美术素材

- `assets/ball.png`、`assets/ball-off.png`、`assets/light.png`、`assets/pen.png`、`assets/pen-off.png`、`assets/fly.png`：源自上游 SayHand v0.2.0 快照的运行时光球与指针美术。它们按上游 MIT 许可随源代码一同保留，版权归原作者；AsterHand 不声称为原创。它们不是本次新增的品牌图标。
- 上游 README 中的旧截图不在本仓库再分发；本仓库 `docs/images/asterhand-*.png` 是新版本实际运行截图，`docs/images/icon-256.png` / `icon-off-256.png` 由新图标生成。

## 4. 本分支新增与修改

以下为 AsterHand 维护者/贡献者在 MIT 条款下新增或修改的部分；不改变原作者对上游代码的版权：

| 范围 | 本分支工作 |
|---|---|
| 自定义 API 核心 | 新增 `src/apis.rs`（配置、密钥槽、模型发现、能力探测、迁移）与 `src/chat.rs`（Chat Completions 适配） |
| 运行时集成 | 修改 `src/config.rs`、`src/conversation.rs`、`src/vision.rs`、`src/transcriber.rs`、`src/settings_window.rs`、`src/accounts.rs` 等以实现多 provider、独立语音和思考控制 |
| 前端 | 扩展内嵌 `assets/settings.html` 的 API 管理、模型选择、语音与思考强度界面；无外部 npm 依赖 |
| 品牌 | 新名称 AsterHand、`build.rs` 产品元数据、窗口/托盘/互斥量/数据目录新标识、新原创图标、独立 README；可执行文件保留 `sayhand.exe` 文件名、WebView2 内部运行时缓存保留上游目录名，均为实测兼容/升级所需的技术标识 |
| 新原创图标 | `assets/icon.ico`、`assets/icon-off.ico`、`docs/images/asterhand-logo.png` 由本项目 `tools/make_brand_icons.py` 以 Pillow 几何绘制生成，不采样或修改上游图标像素 |
| 许可证与发布工程 | 完善 `tools/third_party.py`（覆盖构建依赖并加说明）、生成 `THIRD-PARTY-LICENSES.txt`、发布文档与安全扫描 |

**关于阿里云百炼**：本分支早期确实加入过内置百炼适配（历史见 Git 与 `docs/history/`）；当前版本已按产品设计移除内置百炼入口，不再内置任何服务商或 Key。百炼仍可作为普通自定义 Responses / Chat Audio 服务接入；这不改变上游原版的功能范围。

## 5. 第三方组件

Rust crates、原生库和 Microsoft WebView2 SDK 等第三方组件不归 AsterHand 或 Lenfaa 独占；各自保留其许可证与版权。详见 [`THIRD-PARTY-LICENSES.txt`](THIRD-PARTY-LICENSES.txt) 与 [`docs/PUBLICATION_AUDIT.md`](docs/PUBLICATION_AUDIT.md)。

## 6. 再分发提示

MIT 允许使用、复制、修改、合并、发布、分发、再许可及销售，但复制或重大使用上游代码时须保留版权与许可声明。发布修改版二进制或源码包时，请一并保留 `LICENSE`、`NOTICE.md` 及适用的第三方许可证文本，并明确修改事实；不得暗示原作者官方背书。
