//! Custom API management.
//!
//! Provider settings are just data: display name, OpenAI-compatible base URL, model ID and protocol
//! (Responses or Chat Completions). The settings sections used by the runtime are generated from this store,
//! so adding, editing or removing one API never rewrites another one. API keys never live in the store:
//! each profile gets its own DPAPI-protected slot under `%USERPROFILE%\.asterhand`.
use crate::config::{self, Api, with_line};
use crate::key::{Key, Safe};
use crate::prompts::read_text;
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::collections::{BTreeMap, HashSet};
use std::io::Cursor;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const STORE: &str = "apis.toml";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    Responses,
    Chat,
}

impl Default for Protocol {
    fn default() -> Self {
        Self::Responses
    }
}

impl Protocol {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Responses => "responses",
            Self::Chat => "chat",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Responses => "OpenAI Responses API",
            Self::Chat => "OpenAI Chat Completions API",
        }
    }

    fn parse(s: &str) -> Result<Self> {
        match s.trim().to_lowercase().as_str() {
            "responses" | "openai_responses" | "openai-responses" | "openai responses api" => Ok(Self::Responses),
            "chat" | "chat_completions" | "openai_chat" | "openai-chat" | "chat completions" | "openai chat completions api" => Ok(Self::Chat),
            _ => bail!("API 协议只能是 OpenAI Responses API 或 OpenAI Chat Completions API"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceProtocol {
    /// `POST {base}/audio/transcriptions`, multipart/form-data with `file`, `model` and optional hints (Whisper-compatible).
    Transcriptions,
    /// `POST {base}/chat/completions`, JSON Chat audio-input content (`input_audio` with base64 WAV Data URL).
    ChatAudio,
}

impl Default for VoiceProtocol {
    fn default() -> Self {
        Self::Transcriptions
    }
}

impl VoiceProtocol {
    fn as_str(self) -> &'static str {
        match self {
            Self::Transcriptions => "transcriptions",
            Self::ChatAudio => "chat_audio",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Transcriptions => "OpenAI Audio Transcriptions（/audio/transcriptions）",
            Self::ChatAudio => "Chat Completions Audio（/chat/completions）",
        }
    }

    fn parse(s: &str) -> Result<Self> {
        match s.trim().to_lowercase().as_str() {
            "transcriptions" | "audio_transcriptions" | "openai_transcriptions" | "openai-audio-transcriptions" => Ok(Self::Transcriptions),
            "chat_audio" | "chat-audio" | "chat" | "chat_completions" | "chat-completions" => Ok(Self::ChatAudio),
            _ => bail!("语音协议只能是 Audio Transcriptions 或 Chat Completions Audio"),
        }
    }
}

/// How a custom Chat Completions endpoint is told about reasoning. There is no single standard field across compatible gateways.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatReasoning {
    /// Top-level `reasoning_effort: "none" | "low" | "medium" | "high"` (OpenAI-style).
    #[serde(alias = "openai")]
    ReasoningEffort,
    /// Top-level `enable_thinking: false | true` (Qwen / DashScope compatible mode).
    #[serde(alias = "qwen")]
    EnableThinking,
    /// Top-level `thinking: {"type":"disabled" | "enabled"}` (DeepSeek / Volcengine-style switches).
    #[serde(alias = "thinking")]
    ThinkingType,
    /// Send no reasoning field at all; the model keeps its own default. Cannot guarantee thinking is off.
    #[serde(alias = "omit")]
    Omit,
}

impl Default for ChatReasoning {
    fn default() -> Self {
        Self::ReasoningEffort
    }
}

impl ChatReasoning {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ReasoningEffort => "reasoning_effort",
            Self::EnableThinking => "enable_thinking",
            Self::ThinkingType => "thinking_type",
            Self::Omit => "omit",
        }
    }

    fn parse(s: &str) -> Result<Self> {
        match s.trim().to_lowercase().as_str() {
            "reasoning_effort" | "reasoning-effort" | "openai" => Ok(Self::ReasoningEffort),
            "enable_thinking" | "enable-thinking" | "qwen" | "dashscope" => Ok(Self::EnableThinking),
            "thinking_type" | "thinking-type" | "thinking" | "deepseek" | "volcengine" => Ok(Self::ThinkingType),
            "omit" | "none" => Ok(Self::Omit),
            _ => bail!("Chat 思考参数格式不受支持"),
        }
    }
}

/// One independent user-configured speech recognition backend. It never shares credentials with visual profiles.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Voice {
    pub base_url: String,
    pub model: String,
    pub protocol: VoiceProtocol,
    pub key_env: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_test: Option<Health>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub protocol: Protocol,
    pub base_url: String,
    pub model: String,
    pub key_env: String,
    /// Per-request reasoning effort: none (default, recommended for screen actions) | low | medium | high.
    #[serde(default = "default_effort")]
    pub effort: String,
    /// Wire format for reasoning switches on Chat Completions endpoints. Responses ignores it and uses native `reasoning.effort`.
    #[serde(default)]
    pub chat_reasoning: ChatReasoning,
    /// Only read from stores written by the previous release; migrated to an ordinary editable profile and then removed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub builtin: Option<String>,
    /// Result of the last successful probe request saved for this profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_test: Option<Health>,
}

fn default_effort() -> String {
    "none".into()
}

impl Default for Profile {
    fn default() -> Self {
        Self { id: String::new(), name: String::new(), protocol: Protocol::default(), base_url: String::new(), model: String::new(), key_env: String::new(), effort: default_effort(), chat_reasoning: ChatReasoning::default(), builtin: None, last_test: None }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Store {
    /// Starred/default profile.
    default: String,
    profiles: BTreeMap<String, Profile>,
    /// Independent visual-agnostic speech recognition backend. Unknown legacy `voice = "..."` keys are ignored on read.
    #[serde(default)]
    speech: Voice,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Check {
    pub id: String,
    pub label: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Health {
    pub ok: bool,
    pub tested_at: u64,
    pub latency_ms: u64,
    pub summary: String,
    pub checks: Vec<Check>,
}

fn store_path(home: &Path) -> std::path::PathBuf {
    home.join(STORE)
}

fn lock_path(home: &Path) -> std::path::PathBuf {
    home.join("apis.lock")
}

fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn read_store(home: &Path) -> Result<Option<Store>> {
    let path = store_path(home);
    if !path.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&path).with_context(|| format!("无法读取 {}", path.display()))?;
    let text = text.trim_start_matches('\u{feff}');
    let store: Store = toml::from_str(text).with_context(|| format!("{} 格式错误", path.display()))?;
    Ok(Some(store))
}

fn write_store(home: &Path, store: &Store) -> Result<()> {
    std::fs::create_dir_all(home).with_context(|| format!("无法创建 {}", home.display()))?;
    let text = format!("# AsterHand API Manager — provider addresses and model IDs only. API keys are stored encrypted under %USERPROFILE%\\.asterhand.\n{}", toml::to_string_pretty(store)?);
    let tmp = home.join("apis.toml.part");
    std::fs::write(&tmp, text).with_context(|| format!("无法写入 {}", tmp.display()))?;
    let path = store_path(home);
    std::fs::rename(&tmp, &path).with_context(|| format!("无法保存 {}", path.display()))?;
    let _ = std::fs::remove_file(lock_path(home));
    Ok(())
}

fn raw_str(table: &toml::Value, key: &str) -> Option<String> {
    table.get(key).and_then(toml::Value::as_str).map(str::trim).filter(|s| !s.is_empty()).map(String::from)
}

fn runtime_api(p: &Profile) -> Api {
    match p.protocol {
        Protocol::Responses => Api::Responses,
        Protocol::Chat => Api::Chat,
    }
}

fn generated_id(store: &Store) -> String {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    for n in 0..1000u32 {
        let id = format!("api_{:x}_{:x}", nanos & 0xffff_ffff_ffff, n);
        if !store.profiles.contains_key(&id) {
            return id;
        }
    }
    format!("api_{:x}", nanos)
}

fn generated_key_env(id: &str) -> String {
    format!("ASTERHAND_{}_KEY", id.to_uppercase().replace(['-', '.'], "_"))
}

fn env_file(home: &Path) -> std::path::PathBuf {
    home.join(".env")
}

/// Read `[model] provider` from settings.toml without needing a valid whole configuration (the editor may be mid-change).
fn active_id(home: &Path) -> String {
    let text = std::fs::read_to_string(home.join("settings.toml")).unwrap_or_default();
    let text = text.trim_start_matches('\u{feff}');
    toml::from_str::<toml::Value>(text).ok().and_then(|v| v.get("model").and_then(|m| m.get("provider")).and_then(toml::Value::as_str).map(String::from)).unwrap_or_default()
}

fn has_key(home: &Path, p: &Profile) -> bool {
    Key::load(&p.key_env, &env_file(home)).is_ok()
}

/// First use: adopt the existing settings, including the preserved Alibaba Cloud Bailian section, into the store.
fn bootstrap(home: &Path) -> Store {
    let mut store = Store::default();
    let text = std::fs::read_to_string(home.join("settings.toml")).unwrap_or_default();
    let text = text.trim_start_matches('\u{feff}');
    let doc = toml::from_str::<toml::Value>(text).unwrap_or_else(|_| toml::Value::Table(Default::default()));
    let active = doc.get("model").and_then(|m| m.get("provider")).and_then(toml::Value::as_str).unwrap_or("").to_string();
    if let Some(providers) = doc.get("provider").and_then(toml::Value::as_table) {
        for (id, sec) in providers {
            if id == "openai" || id == "deepseek" {
                continue;
            }
            let api_name = raw_str(sec, "api").unwrap_or_else(|| id.clone());
            let protocol = match api_name.to_lowercase().as_str() {
                "aliyun" | "dashscope" | "bailian" | "responses" | "openai" | "openai-responses" | "openai_responses" => Protocol::Responses,
                "chat" | "openai-chat" | "openai_chat" | "chat-completions" | "chat_completions" => Protocol::Chat,
                _ => continue,
            };
            let Some(url) = raw_str(sec, "url") else { continue };
            let Some(model) = raw_str(sec, "model") else { continue };
            let key_env = raw_str(sec, "key_env").unwrap_or_else(|| match api_name.to_lowercase().as_str() {
                "aliyun" | "dashscope" | "bailian" => "DASHSCOPE_API_KEY".into(),
                _ => generated_key_env(id),
            });
            let builtin = matches!(api_name.to_lowercase().as_str(), "aliyun" | "dashscope" | "bailian").then(|| "aliyun".to_string());
            // No built-in provider is created any more. An existing Bailian connection from the previous release is
            // adopted once as an ordinary, editable, deletable user profile (and its key is copied to the independent speech slot).
            let name = if builtin.is_some() { "已迁移的 API".to_string() } else { id.clone() };
            store.profiles.insert(id.clone(), Profile { id: id.clone(), name, protocol, base_url: url.trim_end_matches('/').into(), model, key_env, builtin, ..Profile::default() });
        }
    }
    if store.profiles.contains_key(&active) {
        store.default = active;
    }
    store
}

/// The previous release shipped a built-in Bailian profile and voice backend. Turn it into ordinary user data:
/// generic Responses profile with no special runtime, and an independent generic Chat-Audio voice entry whose key is
/// copied from the old DPAPI slot once. After this runs `builtin` is gone from apis.toml and the product has no built-ins.
fn migrate_legacy(home: &Path, store: &mut Store) -> Result<bool> {
    let legacy: Vec<Profile> = store.profiles.values().filter(|p| p.builtin.is_some()).cloned().collect();
    if legacy.is_empty() {
        return Ok(false);
    }
    for old in &legacy {
        if store.speech.base_url.is_empty() {
            if let Some(safe) = Safe::usual() {
                if let Some(raw) = safe.get(&old.key_env) {
                    if safe.put(config::SPEECH_KEY_ENV, &raw).is_ok() {
                        store.speech = Voice { base_url: old.base_url.clone(), model: "qwen3-asr-flash".into(), protocol: VoiceProtocol::ChatAudio, key_env: config::SPEECH_KEY_ENV.into(), last_test: None };
                    }
                }
            }
        }
        if let Some(p) = store.profiles.get_mut(&old.id) {
            p.builtin = None;
            if p.name == "阿里云百炼" || p.name == "已迁移的 API" {
                p.name = "已迁移的 API".into();
            }
            p.protocol = Protocol::Responses;
        }
    }
    let profiles: Vec<Profile> = store.profiles.values().cloned().collect();
    for p in &profiles {
        write_provider(home, store, p)?;
    }
    if !store.speech.base_url.is_empty() && !store.speech.model.is_empty() {
        write_speech(home, &store.speech)?;
    }
    Ok(true)
}

fn load(home: &Path) -> Result<Store> {
    if let Some(mut store) = read_store(home)? {
        if migrate_legacy(home, &mut store)? {
            write_store(home, &store)?;
        }
        Ok(store)
    } else {
        let mut store = bootstrap(home);
        if migrate_legacy(home, &mut store)? {
            // settings and apis.toml are both rewritten by the migration
        }
        write_store(home, &store)?;
        Ok(store)
    }
}

fn profile_view(home: &Path, store: &Store, active: &str, p: &Profile) -> Json {
    json!({
        "id": p.id,
        "name": p.name,
        "protocol": p.protocol.as_str(),
        "protocolLabel": p.protocol.label(),
        "baseUrl": p.base_url,
        "model": p.model,
        "effort": p.effort,
        "chatReasoning": p.chat_reasoning.as_str(),
        "hasKey": has_key(home, p),
        "isDefault": store.default == p.id,
        "isActive": active == p.id,
        "lastTest": p.last_test,
        "endpoint": match runtime_api(p) { Api::Chat => config::at(&p.base_url, "chat/completions"), _ => config::at(&p.base_url, "responses") },
    })
}

/// Everything the API management page renders. Never includes a key, only whether one is available.
pub fn state(home: &Path) -> Json {
    match load(home) {
        Ok(store) => {
            let active = active_id(home);
            let profiles: Vec<Json> = store.profiles.values().map(|p| profile_view(home, &store, &active, p)).collect();
            let configured = !store.speech.base_url.is_empty() && !store.speech.model.is_empty();
            let key_env = if store.speech.key_env.is_empty() { config::SPEECH_KEY_ENV } else { &store.speech.key_env };
            json!({
                "profiles": profiles, "default": store.default, "active": active,
                "speech": {
                    "configured": configured, "baseUrl": store.speech.base_url, "model": store.speech.model,
                    "protocol": store.speech.protocol.as_str(), "protocolLabel": store.speech.protocol.label(),
                    "hasKey": configured && Key::load(key_env, &env_file(home)).is_ok(), "lastTest": store.speech.last_test,
                }
            })
        }
        Err(e) => json!({"profiles": [], "default": "", "active": active_id(home), "speech": {"configured": false, "hasKey": false}, "error": format!("{e:#}")}),
    }
}

fn clean_name(s: &str) -> Result<String> {
    let s = s.trim();
    if s.is_empty() || s.chars().count() > 64 || s.chars().any(|c| c.is_control()) {
        bail!("API 名称不能为空，最长 64 个字符，且不能包含换行或控制字符");
    }
    Ok(s.to_string())
}

fn clean_url(s: &str, protocol: Protocol) -> Result<String> {
    let mut s = s.trim().trim_end_matches('/').to_string();
    if s.is_empty() || s.len() > 2048 || s.chars().any(|c| c.is_whitespace() || c.is_control() || c == '"' || c == '\'') {
        bail!("API Base URL 必须是 http:// 或 https:// 开头的完整地址，不能包含空白或引号");
    }
    let lower = s.to_lowercase();
    if !lower.starts_with("http://") && !lower.starts_with("https://") {
        bail!("API Base URL 必须是 http:// 或 https:// 开头的完整地址");
    }
    if lower.starts_with("http://") {
        // Plain HTTP sends the key in the clear; only loopback development endpoints may use it.
        let authority = s.split("://").nth(1).unwrap_or("").split('/').next().unwrap_or("");
        let host = authority.split(':').next().unwrap_or("");
        if !(matches!(host, "127.0.0.1" | "localhost") || authority.starts_with("[::1]")) {
            bail!("API Key 不能通过明文 HTTP 发送到远程地址，请使用 https://（本机回环地址可用 http://）");
        }
    }
    // Friendly with users who paste the full endpoint instead of its base.
    for suffix in ["/chat/completions", "/responses", "/audio/transcriptions", "/models"] {
        if s.to_lowercase().ends_with(suffix) {
            s.truncate(s.len() - suffix.len());
            break;
        }
    }
    if s.is_empty() || s.ends_with("://") {
        bail!("API Base URL 不完整");
    }
    let _ = protocol;
    Ok(s)
}

fn clean_model(s: &str) -> Result<String> {
    let s = s.trim();
    if s.is_empty() || s.len() > 200 || s.chars().any(|c| c.is_control() || c == '"' || c == '\'') {
        bail!("Model ID 不能为空，最长 200 个字符，且不能包含换行或引号");
    }
    Ok(s.to_string())
}

fn parts_of(m: &Json) -> Result<(String, String, String, String, Protocol)> {
    let s = |k: &str| m[k].as_str().unwrap_or("").trim().to_string();
    let protocol = Protocol::parse(m["protocol"].as_str().unwrap_or("responses"))?;
    Ok((s("name"), s("baseUrl"), s("model"), m["id"].as_str().unwrap_or("").trim().to_string(), protocol))
}

fn write_provider(home: &Path, _store: &Store, p: &Profile) -> Result<()> {
    let path = home.join("settings.toml");
    let mut text = read_text(&path)?;
    let q = |s: &str| serde_json::to_string(s).expect("string");
    let lines: [(&str, String); 10] = [
        ("api", q(runtime_api(p).name())),
        ("auth", q("api_key")),
        ("model", q(&p.model)),
        ("effort", q(&p.effort)),
        ("think", q(&p.effort)),
        ("reasoning", q(p.chat_reasoning.as_str())),
        ("url", q(&p.base_url)),
        ("key_env", q(&p.key_env)),
        ("live", q("")),
        ("transcribe", q(config::CUSTOM_TRANSCRIBE)),
    ];
    let section = format!("provider.{}", p.id);
    for (k, v) in lines {
        text = with_line(&text, &section, k, &v).map_err(anyhow::Error::msg)?;
    }
    crate::prompts::write_text(&path, &text)?;
    Ok(())
}

/// Materialise the independent speech backend in settings.toml. The visual provider only names `transcribe = "custom"`.
fn write_speech(home: &Path, v: &Voice) -> Result<()> {
    let path = home.join("settings.toml");
    let mut text = read_text(&path)?;
    let q = |s: &str| serde_json::to_string(s).expect("string");
    let key_env = if v.key_env.is_empty() { config::SPEECH_KEY_ENV } else { v.key_env.as_str() };
    let lines = [("protocol", q(v.protocol.as_str())), ("model", q(&v.model)), ("url", q(&v.base_url)), ("key_env", q(key_env)), ("streaming_model", q(""))];
    for (k, val) in lines {
        text = with_line(&text, "transcribe.custom", k, &val).map_err(anyhow::Error::msg)?;
    }
    crate::prompts::write_text(&path, &text)?;
    Ok(())
}

fn remove_section(text: &str, section: &str) -> (String, bool) {
    let header = format!("[{section}]");
    let mut out = vec![];
    let mut skipping = false;
    let mut removed = false;
    for line in text.lines() {
        let t = line.trim();
        if t == header {
            skipping = true;
            removed = true;
            continue;
        }
        if skipping && t.starts_with('[') && t.ends_with(']') {
            skipping = false;
        }
        if !skipping {
            out.push(line);
        }
    }
    (out.join("\n").trim_end().to_string() + "\n", removed)
}

fn set_active(home: &Path, id: &str) -> Result<()> {
    let path = home.join("settings.toml");
    let text = read_text(&path)?;
    let q = serde_json::to_string(id).expect("string");
    let text = with_line(&text, "model", "provider", &q).map_err(anyhow::Error::msg)?;
    crate::prompts::write_text(&path, &text)?;
    Ok(())
}

fn remove_provider(home: &Path, id: &str) -> Result<()> {
    let path = home.join("settings.toml");
    let text = read_text(&path)?;
    let (text, _) = remove_section(&text, &format!("provider.{id}"));
    crate::prompts::write_text(&path, &text)?;
    Ok(())
}

fn fallback(store: &Store, excluding: &str) -> String {
    if !store.default.is_empty() && store.default != excluding && store.profiles.contains_key(&store.default) {
        return store.default.clone();
    }
    store.profiles.keys().find(|k| k.as_str() != excluding).cloned().unwrap_or_default()
}

/// Create or update one profile. A non-empty `key` replaces only this profile's protected key slot.
pub fn save(home: &Path, m: &Json) -> Result<()> {
    let mut store = load(home)?;
    let (name, base_url, model, id, protocol) = parts_of(m)?;
    let name = clean_name(&name)?;
    let model = clean_model(&model)?;
    let effort_text = m["effort"].as_str().unwrap_or("none").trim().to_lowercase();
    let effort = match effort_text.as_str() {
        "none" | "low" | "medium" | "high" => effort_text,
        other => bail!("思考强度不支持 \"{other}\"，可用：none（关闭）、low、medium、high"),
    };
    let chat_reasoning = ChatReasoning::parse(m["chatReasoning"].as_str().unwrap_or("reasoning_effort"))?;
    let existing = if id.is_empty() { None } else { store.profiles.get(&id).cloned() };
    let mut p = if let Some(old) = existing.clone() {
        old
    } else {
        let new_id = if id.is_empty() { generated_id(&store) } else { id.clone() };
        if !new_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') || new_id.len() > 48 || store.profiles.contains_key(&new_id) {
            bail!("API 配置 ID 无效或已存在");
        }
        Profile { id: new_id.clone(), key_env: generated_key_env(&new_id), ..Profile::default() }
    };
    let final_protocol = protocol;
    let base_url = clean_url(&base_url, final_protocol)?;
    let key = m["key"].as_str().unwrap_or("").trim();
    let is_new = existing.is_none();
    if is_new && key.is_empty() {
        bail!("请填写 API Key");
    }
    if !key.is_empty() {
        let _ = Key::from(&p.key_env, key)?;
        Safe::usual().context("找不到 USERPROFILE，无法安全保存 API Key")?.put(&p.key_env, key).map_err(|e| anyhow!("无法保存 API Key：{e:#}"))?;
    } else if !has_key(home, &p) {
        bail!("请填写 API Key");
    }
    p.name = name;
    p.protocol = final_protocol;
    p.base_url = base_url;
    p.model = model;
    p.effort = effort;
    p.chat_reasoning = chat_reasoning;
    // Any change invalidates an old compatibility certificate.
    if existing.as_ref().is_some_and(|old| old.base_url != p.base_url || old.model != p.model || old.protocol != p.protocol || old.effort != p.effort || old.chat_reasoning != p.chat_reasoning) {
        p.last_test = None;
    }
    write_provider(home, &store, &p)?;
    store.profiles.insert(p.id.clone(), p.clone());
    if is_new || store.default.is_empty() {
        store.default = p.id.clone();
        set_active(home, &p.id)?;
    }
    write_store(home, &store)?;
    Ok(())
}

pub fn delete(home: &Path, id: &str) -> Result<()> {
    let mut store = load(home)?;
    let Some(p) = store.profiles.get(id).cloned() else { bail!("找不到要删除的 API 配置") };
    // Every profile is owned by the user now, including one migrated from the old built-in Bailian entry.
    store.profiles.remove(id);
    if let Some(safe) = Safe::usual() {
        let _ = safe.cut(&p.key_env, &env_file(home));
    }
    remove_provider(home, id)?;
    let active = active_id(home);
    if store.default == id {
        store.default = fallback(&store, id);
    }
    if active == id {
        let next = if !store.default.is_empty() { store.default.clone() } else { fallback(&store, id) };
        if next.is_empty() {
            let text = read_text(&home.join("settings.toml"))?;
            let text = with_line(&text, "model", "provider", "\"openai\"").map_err(anyhow::Error::msg)?;
            crate::prompts::write_text(&home.join("settings.toml"), &text)?;
        } else {
            store.default = next.clone();
            set_active(home, &next)?;
        }
    }
    write_store(home, &store)?;
    Ok(())
}

/// Make this profile the model AsterHand uses now.
pub fn activate(home: &Path, id: &str) -> Result<()> {
    let mut store = load(home)?;
    if !store.profiles.contains_key(id) {
        bail!("找不到 API 配置");
    }
    set_active(home, id)?;
    if store.default.is_empty() {
        store.default = id.into();
    }
    write_store(home, &store)?;
    Ok(())
}

/// Star this profile as the default API and use it now.
pub fn set_default(home: &Path, id: &str) -> Result<()> {
    let mut store = load(home)?;
    if !store.profiles.contains_key(id) {
        bail!("找不到 API 配置");
    }
    store.default = id.into();
    set_active(home, id)?;
    write_store(home, &store)?;
    Ok(())
}

/// Save the independent custom speech API. The key goes into its own DPAPI slot, never into visual profiles or apis.toml.
pub fn save_voice(home: &Path, m: &Json) -> Result<()> {
    let mut store = load(home)?;
    let base_url = clean_url(m["baseUrl"].as_str().unwrap_or(""), Protocol::Chat)?;
    let model = clean_model(m["model"].as_str().unwrap_or(""))?;
    let protocol = VoiceProtocol::parse(m["protocol"].as_str().unwrap_or("transcriptions"))?;
    let key = m["key"].as_str().unwrap_or("").trim();
    // Existing installations from the SayHand-branded fork keep their already-materialised slot name; new installs use AsterHand.
    let key_env = if store.speech.key_env.is_empty() { config::SPEECH_KEY_ENV.to_string() } else { store.speech.key_env.clone() };
    if !key.is_empty() {
        let _ = Key::from(&key_env, key)?;
        Safe::usual().context("找不到 USERPROFILE，无法安全保存语音 API Key")?.put(&key_env, key).map_err(|e| anyhow!("无法保存语音 API Key：{e:#}"))?;
    } else if Key::load(&key_env, &env_file(home)).is_err() {
        bail!("请填写语音识别的 API Key");
    }
    store.speech = Voice { base_url, model, protocol, key_env, last_test: None };
    write_speech(home, &store.speech)?;
    write_store(home, &store)?;
    Ok(())
}

fn model_ids(raw: &Json) -> Vec<String> {
    let list = raw.as_array().or_else(|| raw["data"].as_array()).or_else(|| raw["models"].as_array());
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for item in list.into_iter().flatten() {
        let id = match item {
            Json::String(s) => Some(s.trim()),
            _ => item["id"].as_str().or_else(|| item["name"].as_str()).or_else(|| item["model"].as_str()).map(str::trim),
        };
        if let Some(id) = id.filter(|s| !s.is_empty()) {
            if seen.insert(id.to_string()) {
                out.push(id.to_string());
            }
        }
    }
    out.sort_by_key(|s| s.to_lowercase());
    out
}

/// One-click `GET {Base URL}/models` for either a visual draft or the independent speech draft.
/// Uses the typed key when present, otherwise the saved DPAPI slot of that exact profile/speech backend.
pub async fn fetch_models(home: &Path, m: &Json) -> Json {
    let target = m["target"].as_str().unwrap_or("visual");
    let fail = |e: String| json!({"target": target, "ok": false, "models": [], "error": e});
    let Ok(base) = clean_url(m["baseUrl"].as_str().unwrap_or(""), Protocol::Chat) else {
        return fail("请先填写合法的 API Base URL（https，或本机回环地址 http）".into());
    };
    let id = m["id"].as_str().unwrap_or("");
    let typed = m["key"].as_str().unwrap_or("").trim();
    let store = match load(home) {
        Ok(s) => s,
        Err(e) => return fail(format!("无法读取配置：{e:#}")),
    };
    let saved_env = match target {
        "speech" => config::SPEECH_KEY_ENV.to_string(),
        _ => store.profiles.get(id).map(|p| p.key_env.clone()).unwrap_or_default(),
    };
    let key = if !typed.is_empty() {
        match Key::from("ASTERHAND_MODEL_LIST_KEY", typed) {
            Ok(k) => Some(k),
            Err(_) => return fail("API Key 含有空白或非法字符".into()),
        }
    } else if !saved_env.is_empty() {
        Key::load(&saved_env, &env_file(home)).ok()
    } else {
        None
    };
    let http = match reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_secs(10)).timeout(Duration::from_secs(30)).build() {
        Ok(c) => c,
        Err(e) => return fail(format!("无法创建网络客户端：{e}")),
    };
    let url = config::at(&base, "models");
    let mut req = http.get(&url).header("Accept", "application/json");
    if let Some(k) = &key {
        req = req.header("Authorization", k.bearer());
    }
    let scrub = |s: &str| key.as_ref().map_or_else(|| s.to_string(), |k| k.redact(s));
    let response = match req.send().await {
        Ok(r) => r,
        Err(e) => return fail(format!("获取模型列表失败：{}", scrub(&format!("{e}")))),
    };
    let status = response.status();
    let text = match response.text().await {
        Ok(t) => t,
        Err(e) => return fail(format!("读取模型列表失败：{}", scrub(&format!("{e}")))),
    };
    if !status.is_success() {
        let detail: String = scrub(&text).chars().take(500).collect();
        return fail(format!("模型列表接口 HTTP {}：{}", status.as_u16(), detail.trim()));
    }
    let raw: Json = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(_) => return fail("模型列表接口返回的不是合法 JSON（需要 OpenAI 兼容的 GET /models）".into()),
    };
    let models = model_ids(&raw);
    if models.is_empty() {
        return fail("接口已连通，但响应里没有可用模型 ID（支持 data[].id、models[].id/name 或字符串数组）".into());
    }
    json!({"target": target, "ok": true, "models": models})
}

fn probe_tool() -> Json {
    json!({
        "type": "function",
        "name": "asterhand_probe",
        "description": "Report the result of a visual desktop capability probe as structured data.",
        "parameters": {
            "type": "object",
            "properties": {
                "color": {"type": "string", "enum": ["red", "green", "blue"], "description": "Dominant color of the attached image."},
                "ops": {
                    "type": "array",
                    "description": "Structured desktop operations.",
                    "items": {
                        "type": "object",
                        "properties": {"do": {"type": "string", "enum": ["click"]}, "x": {"type": "integer"}, "y": {"type": "integer"}},
                        "required": ["do", "x", "y"],
                        "additionalProperties": false
                    }
                }
            },
            "required": ["color", "ops"],
            "additionalProperties": false
        }
    })
}

fn red_png() -> String {
    let img = image::RgbImage::from_pixel(64, 64, image::Rgb([240, 10, 10]));
    let mut buf = Cursor::new(Vec::new());
    if image::DynamicImage::ImageRgb8(img).write_to(&mut buf, image::ImageFormat::Png).is_err() {
        return String::new();
    }
    format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(buf.into_inner()))
}

const PROBE_SYSTEM: &str = "You are being tested for a computer-use agent. Use the provided function when asked. Follow the requested argument names, types and values exactly. Do not send a normal text reply.";
const PROBE_ONE: &str = "The attached 64x64 image is a solid color. Call the function asterhand_probe exactly once. Set color to the image's dominant color. Set ops to one operation: {\"do\":\"click\",\"x\":32,\"y\":32}, the center of the image. Output only the function call.";
const PROBE_TWO: &str = "The function result is now available in this conversation. Call asterhand_probe exactly once again. Set color to the color string returned by the function result, and set ops to an empty array []. Output only the function call.";

fn probe_request(p: &Profile, second: Option<(&str, &str)>) -> Json {
    let image = red_png();
    let first_content = json!([{"type": "input_text", "text": PROBE_ONE}, {"type": "input_image", "image_url": image}]);
    let input = match second {
        None => json!([{"role": "user", "content": first_content}]),
        Some((call_id, args)) => json!([
            {"role": "user", "content": first_content},
            {"type": "function_call", "id": format!("fc_{call_id}"), "call_id": call_id, "name": "asterhand_probe", "arguments": args},
            {"type": "function_call_output", "call_id": call_id, "output": "{\"color\":\"blue\",\"status\":\"ok\"}"},
            {"role": "user", "content": [{"type": "input_text", "text": PROBE_TWO}]}
        ]),
    };
    let mut body = json!({"model": p.model, "stream": true, "reasoning": {"effort": p.effort}, "tool_choice": "required", "instructions": PROBE_SYSTEM, "tools": [probe_tool()], "input": input});
    if runtime_api(p) == Api::Chat {
        body["asterhand_chat_reasoning"] = json!(p.chat_reasoning.as_str());
    } else {
        body["store"] = json!(false);
    }
    body
}

async fn read_sse(response: reqwest::Response) -> Result<(Vec<Json>, bool)> {
    use futures_util::StreamExt;
    let (mut buf, mut stream, mut values, mut saw_sse) = (vec![], response.bytes_stream(), vec![], false);
    let parse = |line: &[u8], values: &mut Vec<Json>, saw: &mut bool| {
        let line = line.trim_ascii();
        let Some(data) = line.strip_prefix(b"data:") else { return };
        let data = data.trim_ascii_start();
        if data.is_empty() || data == b"[DONE]" {
            return;
        }
        *saw = true;
        if let Ok(v) = serde_json::from_slice::<Json>(data) {
            values.push(v);
        }
    };
    while let Some(chunk) = stream.next().await {
        buf.extend_from_slice(&chunk?);
        while let Some(pos) = buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = buf.drain(..=pos).collect();
            parse(&line, &mut values, &mut saw_sse);
        }
    }
    if !buf.is_empty() {
        parse(&buf, &mut values, &mut saw_sse);
    }
    if !saw_sse {
        let trimmed = buf.trim_ascii();
        if trimmed.starts_with(b"{") {
            if let Ok(v) = serde_json::from_slice::<Json>(trimmed) {
                values.push(v);
            }
        }
    }
    Ok((values, saw_sse))
}

fn upsert_call(map: &mut BTreeMap<String, (String, String, String, String)>, item: &Json) {
    let call_id = item["call_id"].as_str().or_else(|| item["id"].as_str()).unwrap_or("").to_string();
    let id = item["id"].as_str().filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(|| format!("fc_{call_id}"));
    let name = item["name"].as_str().unwrap_or("").to_string();
    let args = match &item["arguments"] {
        Json::String(s) => s.clone(),
        Json::Null => String::new(),
        other => other.to_string(),
    };
    map.insert(id.clone(), (id, call_id, name, args));
}

fn responses_calls(events: &[Json]) -> Vec<Json> {
    let mut map: BTreeMap<String, (String, String, String, String)> = BTreeMap::new();
    for ev in events {
        match ev["type"].as_str().unwrap_or("") {
            "response.output_item.added" | "response.output_item.done" => {
                let item = &ev["item"];
                if item["type"] == "function_call" {
                    let id = item["id"].as_str().or_else(|| item["call_id"].as_str()).unwrap_or("").to_string();
                    if ev["type"] == "response.output_item.added" {
                        map.entry(id.clone()).or_insert_with(|| (String::new(), String::new(), String::new(), String::new()));
                    }
                    let entry = map.entry(id).or_insert_with(|| (String::new(), String::new(), String::new(), String::new()));
                    if entry.0.is_empty() {
                        entry.0 = item["id"].as_str().or_else(|| item["call_id"].as_str()).unwrap_or("").to_string();
                    }
                    if let Some(c) = item["call_id"].as_str().filter(|s| !s.is_empty()) {
                        entry.1 = c.into();
                    }
                    if let Some(n) = item["name"].as_str().filter(|s| !s.is_empty()) {
                        entry.2 = n.into();
                    }
                    if ev["type"] == "response.output_item.done" || !item["arguments"].as_str().unwrap_or("").is_empty() {
                        entry.3 = item["arguments"].as_str().unwrap_or("").into();
                    }
                }
            }
            "response.function_call_arguments.delta" => {
                if let Some(id) = ev["item_id"].as_str() {
                    let entry = map.entry(id.into()).or_insert_with(|| (id.into(), String::new(), String::new(), String::new()));
                    entry.3.push_str(ev["delta"].as_str().unwrap_or(""));
                }
            }
            "response.function_call_arguments.done" => {
                if let Some(id) = ev["item_id"].as_str() {
                    let entry = map.entry(id.into()).or_insert_with(|| (id.into(), String::new(), String::new(), String::new()));
                    entry.3 = ev["arguments"].as_str().unwrap_or("").into();
                }
            }
            "response.completed" => {
                for item in ev["response"]["output"].as_array().into_iter().flatten().filter(|i| i["type"] == "function_call") {
                    upsert_call(&mut map, item);
                }
            }
            _ => {}
        }
    }
    map.into_values().filter(|(_, _, name, _)| !name.is_empty()).map(|(id, call_id, name, args)| {
        let call_id = if call_id.is_empty() { id.clone() } else { call_id };
        json!({"id": id, "call_id": call_id, "name": name, "arguments": args})
    }).collect()
}

fn responses_text(events: &[Json]) -> String {
    let mut text = String::new();
    for ev in events {
        match ev["type"].as_str().unwrap_or("") {
            "response.output_text.delta" => text.push_str(ev["delta"].as_str().unwrap_or("")),
            "response.completed" => {
                let full: String = ev["response"]["output"].as_array().into_iter().flatten().filter(|i| i["type"] == "message").filter_map(|i| i["content"].as_array()).flatten().filter_map(|c| c["text"].as_str()).collect();
                if !full.is_empty() {
                    text = full;
                }
            }
            _ => {}
        }
    }
    text
}

struct Outcome {
    calls: Vec<Json>,
    streaming: bool,
    content: String,
    detail: String,
}

async fn probe_once(http: &reqwest::Client, p: &Profile, key: &Key, internal: Json) -> std::result::Result<Outcome, String> {
    let api = runtime_api(p);
    let (url, body) = if api == Api::Chat {
        (config::at(&p.base_url, "chat/completions"), crate::chat::request_body(&internal))
    } else {
        (config::at(&p.base_url, "responses"), internal)
    };
    let sent = http.post(&url).header("Authorization", key.bearer()).header("Content-Type", "application/json").json(&body).send().await.map_err(|e| key.redact(&format!("网络错误：{e}")))?;
    let status = sent.status();
    if !status.is_success() {
        let text = sent.text().await.unwrap_or_default();
        let cleaned: String = key.redact(&text).chars().take(600).collect();
        return Err(format!("HTTP {}：{}", status.as_u16(), cleaned.trim()));
    }
    if api == Api::Chat {
        let mut stream = crate::chat::ChatStream::new(sent);
        let mut completed: Option<Json> = None;
        loop {
            match stream.next().await {
                Ok(Some(v)) => {
                    if v["type"] == "response.completed" {
                        completed = Some(v["response"].clone());
                    }
                    if v["type"] == "error" {
                        return Err(key.redact(&v["message"].as_str().unwrap_or("服务返回 error 事件").to_string()));
                    }
                }
                Ok(None) => break,
                Err(e) => return Err(key.redact(&format!("读取流失败：{e:#}"))),
            }
        }
        let response = completed.ok_or_else(|| "流在 response.completed 之前结束".to_string())?;
        let calls: Vec<Json> = response["output"].as_array().into_iter().flatten().filter(|i| i["type"] == "function_call").cloned().collect();
        let events = stream.data_events();
        let deltas = stream.argument_deltas();
        Ok(Outcome { calls, streaming: events >= 2, content: stream.content().to_string(), detail: format!("收到 {events} 个 SSE 数据事件，{deltas} 个参数增量片段") })
    } else {
        let (events, saw_sse) = read_sse(sent).await.map_err(|e| key.redact(&format!("读取流失败：{e:#}")))?;
        let calls = responses_calls(&events);
        let content = responses_text(&events);
        let streaming = saw_sse && events.len() >= 2;
        Ok(Outcome { calls, streaming, content, detail: format!("收到 {} 个 Responses 事件（{}）", events.len(), if saw_sse { "SSE" } else { "非 SSE/普通 JSON" }) })
    }
}

async fn run_probe(p: &Profile, key: &Key) -> Health {
    let started = Instant::now();
    let labels = [
        ("image", "图片输入与截图理解", "等待测试"),
        ("tools", "工具 / 函数调用", "等待测试"),
        ("streaming", "流式响应（SSE）", "等待测试"),
        ("structured", "AsterHand 结构化操作指令", "等待测试"),
        ("multiturn", "多轮对话与工具结果回传", "等待测试"),
    ];
    let http = match reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).connect_timeout(Duration::from_secs(10)).timeout(Duration::from_secs(120)).build() {
        Ok(c) => c,
        Err(e) => return Health { ok: false, tested_at: now_secs(), latency_ms: 0, summary: format!("无法创建网络客户端：{e}"), checks: vec![] },
    };
    let first = match probe_once(&http, p, key, probe_request(p, None)).await {
        Ok(o) => o,
        Err(e) => return Health { ok: false, tested_at: now_secs(), latency_ms: started.elapsed().as_millis() as u64, summary: format!("连接测试失败：{e}"), checks: vec![Check { id: "connection".into(), label: "连接与鉴权".into(), ok: false, detail: e }] },
    };
    let mut details: Vec<(&str, bool, String)> = vec![];
    let call = first.calls.iter().find(|c| c["name"] == "asterhand_probe");
    let parsed = call.and_then(|c| serde_json::from_str::<Json>(c["arguments"].as_str().unwrap_or("")).ok()).filter(|v| v.is_object());
    let tools_ok = call.is_some() && parsed.is_some();
    let tools_detail = if tools_ok {
        format!("模型返回了 asterhand_probe 工具调用，参数：{}", call.map(|c| c["arguments"].as_str().unwrap_or("")).unwrap_or("").chars().take(180).collect::<String>())
    } else if let Some(c) = first.calls.first() {
        format!("收到工具调用 {}，但不是要求的 asterhand_probe 或参数不是合法 JSON：{}", c["name"].as_str().unwrap_or("?"), c["arguments"].as_str().unwrap_or("").chars().take(180).collect::<String>())
    } else {
        let said: String = first.content.chars().take(160).collect();
        format!("模型没有返回工具调用{}", if said.is_empty() { String::new() } else { format!("，只返回了文字：{said}") })
    };
    details.push(("tools", tools_ok, tools_detail));
    details.push(("streaming", first.streaming, first.detail.clone()));
    let args = parsed.as_ref();
    let color = args.and_then(|a| a["color"].as_str()).unwrap_or("");
    let image_ok = tools_ok && color == "red";
    let image_detail = if image_ok {
        "正确识别纯红色测试图片（颜色参数 = red）".to_string()
    } else if tools_ok {
        format!("模型看到了图片并调用了工具，但颜色参数为 {:?}，应为 red；视觉理解或指令遵循不符合要求", color)
    } else {
        "未完成：模型未按要求返回带颜色判断的工具调用".to_string()
    };
    details.push(("image", image_ok, image_detail));
    let op = args.and_then(|a| a["ops"].as_array()).and_then(|a| a.first());
    let structured_ok = tools_ok && op.is_some_and(|o| o["do"] == "click" && o["x"].as_i64() == Some(32) && o["y"].as_i64() == Some(32));
    let structured_detail = if structured_ok {
        "合法 JSON 参数中的 ops 正确包含结构化点击 {do:click,x:32,y:32}".to_string()
    } else if let Some(a) = args {
        format!("工具参数能解析，但结构化指令不符合预期：{}", a["ops"].to_string().chars().take(180).collect::<String>())
    } else {
        "未完成：没有可解析的结构化工具参数".to_string()
    };
    details.push(("structured", structured_ok, structured_detail));
    let mut multi_ok = false;
    let mut multi_detail = "未执行：第一轮没有返回可回传的工具调用".to_string();
    if let Some(c) = call {
        let call_id = c["call_id"].as_str().filter(|s| !s.is_empty()).unwrap_or("");
        if !call_id.is_empty() {
            let second = probe_once(&http, p, key, probe_request(p, Some((call_id, c["arguments"].as_str().unwrap_or("{}"))))).await;
            match second {
                Ok(o) => {
                    if let Some(c2) = o.calls.iter().find(|c| c["name"] == "asterhand_probe") {
                        let args2 = serde_json::from_str::<Json>(c2["arguments"].as_str().unwrap_or("")).ok();
                        let color2 = args2.as_ref().and_then(|a| a["color"].as_str()).unwrap_or("");
                        let ops2 = args2.as_ref().and_then(|a| a["ops"].as_array());
                        multi_ok = color2 == "blue" && ops2.is_some_and(|a| a.is_empty());
                        multi_detail = if multi_ok {
                            "第二轮成功读取 function_call_output（颜色变为工具返回的 blue），多轮工具结果回传正常".into()
                        } else {
                            format!("第二轮返回了工具调用，但参数未使用工具结果：{}", c2["arguments"].as_str().unwrap_or("").chars().take(180).collect::<String>())
                        };
                    } else {
                        let said: String = o.content.chars().take(140).collect();
                        multi_detail = format!("第二轮未返回工具调用{}", if said.is_empty() { String::new() } else { format!("，只返回文字：{said}") });
                    }
                }
                Err(e) => multi_detail = format!("第二轮请求失败：{e}"),
            }
        } else {
            multi_detail = "未执行：第一轮工具调用缺少 call_id".into();
        }
    }
    details.push(("multiturn", multi_ok, multi_detail));
    let latency = started.elapsed().as_millis() as u64;
    let failed: Vec<String> = labels.iter().filter_map(|(id, label, _)| details.iter().find(|(i, ok, _)| i == id && !ok).map(|_| (*label).to_string())).collect();
    let ok = failed.is_empty();
    let summary = if ok {
        format!("兼容：图片理解、工具调用、流式 SSE、结构化操作指令和多轮工具结果回传全部通过（{:.1} 秒）", latency as f64 / 1000.0)
    } else {
        format!("不兼容或未通过：{}。该模型不能作为 AsterHand 主视觉操作模型。", failed.join("、"))
    };
    Health { ok, tested_at: now_secs(), latency_ms: latency, summary, checks: labels.iter().map(|(id, label, _)| {
        let (ok, detail) = details.iter().find(|(i, _, _)| i == id).map(|(_, o, d)| (*o, d.clone())).unwrap_or((false, "未测试".into()));
        Check { id: (*id).to_string(), label: (*label).to_string(), ok, detail }
    }).collect() }
}

/// Test a saved profile (no draft fields) or an unsaved draft. The key is only used for this request and never returned.
pub async fn test(home: &Path, m: &Json) -> Health {
    let draft = m["draft"].as_bool() == Some(true);
    let store = match load(home) {
        Ok(s) => s,
        Err(e) => return Health { ok: false, tested_at: now_secs(), latency_ms: 0, summary: format!("无法读取 API 配置：{e:#}"), checks: vec![] },
    };
    let profile = if draft {
        let Ok((name, base_url, model, id, protocol)) = parts_of(m) else {
            return Health { ok: false, tested_at: now_secs(), latency_ms: 0, summary: "连接测试未发送：API 协议不受支持".into(), checks: vec![] };
        };
        let old = if id.is_empty() { None } else { store.profiles.get(&id).cloned() };
        let protocol = if old.as_ref().is_some_and(|p| p.builtin.as_deref() == Some("aliyun")) { Protocol::Responses } else { protocol };
        let Ok(base_url) = clean_url(&base_url, protocol) else {
            return Health { ok: false, tested_at: now_secs(), latency_ms: 0, summary: "连接测试未发送：API Base URL 不合法（需 http(s):// 开头；远程地址必须使用 https）".into(), checks: vec![] };
        };
        let Ok(model) = clean_model(&model) else {
            return Health { ok: false, tested_at: now_secs(), latency_ms: 0, summary: "连接测试未发送：Model ID 为空或不合法".into(), checks: vec![] };
        };
        let effort = m["effort"].as_str().unwrap_or("none").trim().to_lowercase();
        if !matches!(effort.as_str(), "none" | "low" | "medium" | "high") {
            return Health { ok: false, tested_at: now_secs(), latency_ms: 0, summary: "连接测试未发送：思考强度只能是 none、low、medium、high".into(), checks: vec![] };
        }
        let Ok(chat_reasoning) = ChatReasoning::parse(m["chatReasoning"].as_str().unwrap_or("reasoning_effort")) else {
            return Health { ok: false, tested_at: now_secs(), latency_ms: 0, summary: "连接测试未发送：Chat 思考参数格式不受支持".into(), checks: vec![] };
        };
        match old {
            Some(mut p) => {
                p.name = if name.is_empty() { p.name } else { name };
                p.base_url = base_url;
                p.model = model;
                p.protocol = protocol;
                p.effort = effort;
                p.chat_reasoning = chat_reasoning;
                p
            }
            None => {
                let id = generated_id(&store);
                let key_env = generated_key_env(&id);
                Profile { id, name, protocol, base_url, model, key_env, effort, chat_reasoning, ..Profile::default() }
            }
        }
    } else {
        let id = m["id"].as_str().unwrap_or("");
        match store.profiles.get(id).cloned() {
            Some(p) => p,
            None => return Health { ok: false, tested_at: now_secs(), latency_ms: 0, summary: "找不到要测试的 API 配置".into(), checks: vec![] },
        }
    };
    // A draft keeps its existing key slot when editing; a brand new draft uses the temporary generated slot name.
    let key = match m["key"].as_str().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => match Key::from(&profile.key_env, raw) {
            Ok(k) => k,
            Err(_) => return Health { ok: false, tested_at: now_secs(), latency_ms: 0, summary: "连接测试未发送：API Key 含有空白或非法字符".into(), checks: vec![] },
        },
        None => match Key::load(&profile.key_env, &env_file(home)) {
            Ok(k) => k,
            Err(_) => return Health { ok: false, tested_at: now_secs(), latency_ms: 0, summary: "连接测试未发送：尚未填写该 API 的 Key".into(), checks: vec![] },
        },
    };
    let health = run_probe(&profile, &key).await;
    if !draft {
        if let Ok(mut fresh) = load(home) {
            if let Some(saved) = fresh.profiles.get_mut(&profile.id) {
                saved.last_test = Some(health.clone());
                let _ = write_store(home, &fresh);
            }
        }
    }
    health
}

/// Serialise a report for the web page.
pub fn health_json(h: &Health) -> Json {
    serde_json::to_value(h).unwrap_or_else(|_| json!({"ok": false, "summary": "无法序列化测试报告", "checks": []}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    /// A real loopback HTTP server speaking either protocol, recording what the probe actually sent.
    async fn mock_endpoint(protocol: Protocol, expected: usize) -> (String, Arc<Mutex<Vec<(String, Json)>>>, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(vec![]));
        let log = seen.clone();
        let server = tokio::spawn(async move {
            for _ in 0..expected {
                let Ok((mut socket, _)) = listener.accept().await else { break };
                let mut buf = Vec::new();
                let mut tmp = [0u8; 8192];
                let header_end;
                loop {
                    let n = socket.read(&mut tmp).await.unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                    if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = p + 4;
                        break;
                    }
                }
                let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
                let length = head.lines().find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    k.eq_ignore_ascii_case("content-length").then(|| v.trim().parse::<usize>().ok()).flatten()
                }).unwrap_or(0);
                while buf.len() < header_end + length {
                    let n = socket.read(&mut tmp).await.unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&tmp[..n]);
                }
                let body: Json = serde_json::from_slice(&buf[header_end..header_end + length.min(buf.len() - header_end)]).unwrap_or(Json::Null);
                let second = body.to_string().contains("function_call_output") || body.to_string().contains("tool_call_id");
                let args = if second { "{\"color\":\"blue\",\"ops\":[]}" } else { "{\"color\":\"red\",\"ops\":[{\"do\":\"click\",\"x\":32,\"y\":32}]}" };
                let call_id = if second { "call_mock_2" } else { "call_mock_1" };
                let (reqline, headers) = (head.lines().next().unwrap_or("").to_string(), head.to_lowercase());
                log.lock().unwrap().push((format!("{reqline} | auth={}", headers.contains("authorization: bearer sk-mock-secret")), body));
                let sse = if protocol == Protocol::Chat {
                    let v0 = json!({"id":"chatcmpl-mock","object":"chat.completion.chunk","choices":[{"index":0,"delta":{"role":"assistant","tool_calls":[{"index":0,"id":call_id,"type":"function","function":{"name":"asterhand_probe","arguments":args}}]},"finish_reason":null}]});
                    let v1 = json!({"id":"chatcmpl-mock","object":"chat.completion.chunk","choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]});
                    let v2 = json!({"id":"chatcmpl-mock","object":"chat.completion.chunk","choices":[],"usage":{"prompt_tokens":120,"completion_tokens":20,"total_tokens":140}});
                    format!("data: {v0}\n\ndata: {v1}\n\ndata: {v2}\n\ndata: [DONE]\n\n")
                } else {
                    let events = [
                        json!({"type":"response.created","response":{"id":"resp_mock","status":"in_progress","output":[]}}),
                        json!({"type":"response.output_item.added","item":{"type":"function_call","id":"fc_mock","call_id":call_id,"name":"asterhand_probe","arguments":""}}),
                        json!({"type":"response.function_call_arguments.delta","item_id":"fc_mock","delta":args}),
                        json!({"type":"response.function_call_arguments.done","item_id":"fc_mock","arguments":args}),
                        json!({"type":"response.completed","response":{"id":"resp_mock","status":"completed","output":[{"type":"function_call","id":"fc_mock","call_id":call_id,"name":"asterhand_probe","arguments":args}],"usage":{"input_tokens":120,"output_tokens":20,"total_tokens":140}}}),
                    ];
                    events.iter().map(|e| format!("event: {}\ndata: {}\n\n", e["type"].as_str().unwrap_or(""), e)).collect::<String>()
                };
                let reply = format!("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n{sse}");
                let _ = socket.write_all(reply.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        });
        (format!("http://{addr}/v1"), seen, server)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn real_http_probe_accepts_chat_and_responses_gateways() {
        for protocol in [Protocol::Chat, Protocol::Responses] {
            let (base, seen, server) = mock_endpoint(protocol, 2).await;
            let p = Profile { id: "mock".into(), name: "Mock Relay".into(), protocol, base_url: base, model: "mock-vision".into(), key_env: "MOCK_KEY".into(), ..Profile::default() };
            let key = Key::from("MOCK_KEY", "sk-mock-secret").unwrap();
            let h = tokio::time::timeout(Duration::from_secs(15), run_probe(&p, &key)).await.expect("probe finished in time");
            assert!(h.ok, "{protocol:?}: {:#?}", h);
            assert_eq!(h.checks.len(), 5);
            assert!(h.checks.iter().all(|c| c.ok), "{:#?}", h);
            let got = seen.lock().unwrap().clone();
            assert_eq!(got.len(), 2, "two probe turns were sent");
            assert!(got.iter().all(|(line, _)| line.ends_with("auth=true")), "{:?}", got[0].0);
            match protocol {
                Protocol::Chat => {
                    assert!(got[0].0.starts_with("POST /v1/chat/completions "), "{}", got[0].0);
                    let m = got[0].1["messages"].as_array().unwrap();
                    assert!(m.iter().any(|x| x["content"].to_string().contains("data:image/png;base64,")), "screenshot reached Chat gateway");
                    assert_eq!(got[0].1["tool_choice"], "auto");
                    assert_eq!(got[0].1["tools"][0]["function"]["name"], "asterhand_probe");
                    assert_eq!(got[0].1["reasoning_effort"], "none", "Chat probe sends thinking-off switch over real HTTP");
                    let m2 = got[1].1["messages"].as_array().unwrap();
                    assert!(m2.iter().any(|x| x["role"] == "assistant" && x["tool_calls"][0]["id"] == "call_mock_1"));
                    assert!(m2.iter().any(|x| x["role"] == "tool" && x["tool_call_id"] == "call_mock_1" && x["content"].as_str().unwrap().contains("blue")), "tool result was sent back in the second turn");
                    assert!(got[1].1.to_string().contains("call_mock_1"));
                }
                Protocol::Responses => {
                    assert!(got[0].0.starts_with("POST /v1/responses "), "{}", got[0].0);
                    assert!(got[0].1["input"].to_string().contains("data:image/png;base64,"), "screenshot reached Responses gateway");
                    assert_eq!(got[0].1["tools"][0]["name"], "asterhand_probe");
                    assert_eq!(got[0].1["reasoning"]["effort"], "none", "Responses probe sends native reasoning.effort none over real HTTP");
                    let i2 = got[1].1["input"].to_string();
                    assert!(i2.contains("function_call_output") && i2.contains("call_mock_1") && i2.contains("blue"), "tool result item was sent back: {i2}");
                }
            }
            server.abort();
        }
    }

    #[test]
    fn protocols_and_cleaners_validate_without_hardcoding_vendors() {
        assert_eq!(Protocol::parse("chat").unwrap(), Protocol::Chat);
        assert_eq!(Protocol::parse("OpenAI Responses API").unwrap(), Protocol::Responses);
        assert!(Protocol::parse("grpc").is_err());
        assert_eq!(clean_name("  我的中转站 ").unwrap(), "我的中转站");
        assert!(clean_name("").is_err());
        assert_eq!(clean_url("https://example.com/v1/chat/completions/", Protocol::Chat).unwrap(), "https://example.com/v1");
        assert_eq!(clean_url("https://relay.example/openai/responses", Protocol::Responses).unwrap(), "https://relay.example/openai");
        assert!(clean_url("http://remote.example/v1", Protocol::Chat).is_err());
        assert_eq!(clean_url("http://127.0.0.1:8080/v1", Protocol::Chat).unwrap(), "http://127.0.0.1:8080/v1");
        assert!(clean_model("  ").is_err());
    }

    #[test]
    fn removing_one_provider_leaves_the_others_alone() {
        let text = "[model]\nprovider = \"api_a\"\n\n[provider.api_a]\napi = \"chat\"\nmodel = \"m-a\"\n\n# keep me\n[provider.api_b]\napi = \"responses\"\nmodel = \"m-b\"\n";
        let (out, removed) = remove_section(text, "provider.api_a");
        assert!(removed);
        assert!(!out.contains("provider.api_a") && !out.contains("m-a"));
        assert!(out.contains("[provider.api_b]") && out.contains("m-b") && out.contains("[model]"));
        assert!(toml::from_str::<toml::Value>(&out).is_ok());
    }

    #[test]
    fn red_probe_image_is_a_png_data_uri() {
        let s = red_png();
        assert!(s.starts_with("data:image/png;base64,"));
        let raw = base64::engine::general_purpose::STANDARD.decode(s.split(',').nth(1).unwrap()).unwrap();
        assert_eq!(&raw[..8], b"\x89PNG\r\n\x1a\n");
    }

    #[test]
    fn model_id_parser_accepts_common_openai_compatible_shapes() {
        assert_eq!(model_ids(&json!({"data":[{"id":"b-model"},{"id":"a-model"},{"id":"a-model"}]})), ["a-model", "b-model"]);
        assert_eq!(model_ids(&json!({"models":[{"name":"m-two"},{"id":"m-one"}]})), ["m-one", "m-two"]);
        assert_eq!(model_ids(&json!(["z", "a", {"model":"mm"}])), ["a", "mm", "z"]);
        assert!(model_ids(&json!({"error":"nope"})).is_empty());
    }

    async fn models_endpoint(expected: usize) -> (String, Arc<Mutex<Vec<String>>>, tokio::task::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = Arc::new(Mutex::new(vec![]));
        let log = seen.clone();
        let server = tokio::spawn(async move {
            for n in 0..expected {
                let Ok((mut socket, _)) = listener.accept().await else { break };
                let mut buf = Vec::new();
                let mut tmp = [0u8; 4096];
                let end;
                loop {
                    let got = socket.read(&mut tmp).await.unwrap_or(0);
                    if got == 0 { return; }
                    buf.extend_from_slice(&tmp[..got]);
                    if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") { end = p + 4; break; }
                }
                let head = String::from_utf8_lossy(&buf[..end]).to_lowercase();
                let first = head.lines().next().unwrap_or("").to_string();
                log.lock().unwrap().push(format!("{first} | auth={}", head.contains("authorization: bearer sk-models-secret")));
                let (status, body) = if n == 0 {
                    ("200 OK", r#"{"object":"list","data":[{"id":"zeta-vision"},{"id":"alpha-chat"},{"id":"alpha-chat"}]}"#)
                } else {
                    ("401 Unauthorized", r#"{"error":{"message":"invalid credential sk-models-secret"}}"#)
                };
                let reply = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                let _ = socket.write_all(reply.as_bytes()).await;
                let _ = socket.shutdown().await;
            }
        });
        (format!("http://{addr}"), seen, server)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn one_click_models_lists_ids_from_typed_url_and_key_and_redacts_errors() {
        let (base, seen, server) = models_endpoint(2).await;
        let home = std::env::temp_dir().join(format!("asterhand-model-list-test-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("settings.toml"), "[model]\nprovider = \"openai\"\n").unwrap();
        // Also accepts a pasted full /models endpoint and strips it to the base.
        let request = json!({"target":"visual","baseUrl":format!("{base}/v1/models"),"key":"sk-models-secret"});
        let ok = fetch_models(&home, &request).await;
        assert_eq!(ok["ok"], true, "{ok:#}");
        assert_eq!(ok["models"], json!(["alpha-chat", "zeta-vision"]));
        let calls = seen.lock().unwrap().clone();
        assert_eq!(calls[0], "get /v1/models http/1.1 | auth=true");
        let bad = fetch_models(&home, &request).await;
        assert_eq!(bad["ok"], false);
        let error = bad["error"].as_str().unwrap_or("");
        assert!(error.contains("HTTP 401") && error.contains("[key]") && !error.contains("sk-models-secret"), "{error}");
        server.abort();
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Run with an isolated USERPROFILE (and ASTERHAND_APIS_TEST_HOME pointing at it), never against the user's real keys.
    #[test]
    fn manager_crud_custom_speech_model_fetch_and_legacy_migration() {
        let Ok(home) = std::env::var("ASTERHAND_APIS_TEST_HOME").map(std::path::PathBuf::from) else { return };
        let profile_home = std::path::PathBuf::from(std::env::var("USERPROFILE").unwrap());
        assert!(profile_home.starts_with(&home) && home.join("_apis_isolation_test").exists(), "test needs its own temporary profile");
        let original = "[model]\nprovider = \"openai\"\n";
        let settings = home.join("settings.toml");
        std::fs::write(&settings, original).unwrap();
        let store_text = || std::fs::read_to_string(home.join("apis.toml")).unwrap();
        let settings_text = || std::fs::read_to_string(&settings).unwrap();
        let s1 = "sk-isolation-secret-one-0123456789";
        let s2 = "relay-two-secret-value-9876543210";
        let sv = "sk-speech-secret-value-abcdef012345";

        // Factory-fresh install: zero built-in providers. Only what the user adds exists.
        let fresh = state(&home);
        assert!(fresh["profiles"].as_array().unwrap().is_empty(), "no Bailian or other preset is created");
        assert_eq!(fresh["speech"]["configured"], false);
        assert!(!settings_text().contains("[provider.aliyun]"));

        save(&home, &json!({"name":"我的中转站","key":s1,"baseUrl":"https://relay-one.example/v1","model":"deepseek-chat","protocol":"chat"})).unwrap();
        let st = load(&home).unwrap();
        let first = st.profiles.values().find(|p| p.name == "我的中转站").unwrap().id.clone();
        let (env1, model1) = (st.profiles[&first].key_env.clone(), st.profiles[&first].model.clone());
        assert_eq!(model1, "deepseek-chat");
        assert!(st.profiles[&first].builtin.is_none());
        assert_ne!(env1, config::SPEECH_KEY_ENV);
        assert_eq!(Safe::usual().unwrap().get(&env1).as_deref(), Some(s1));
        assert!(!settings_text().contains(s1) && !store_text().contains(s1) && !state(&home).to_string().contains(s1), "plaintext key must not appear in settings, store or page state");
        assert!(settings_text().contains("api = \"chat\"") && settings_text().contains("url = \"https://relay-one.example/v1\"") && settings_text().contains("transcribe = \"custom\""));
        let page = state(&home);
        let card = page["profiles"].as_array().unwrap().iter().find(|p| p["id"] == first.as_str()).unwrap();
        assert_eq!((card["hasKey"].as_bool(), card["isActive"].as_bool(), card["isDefault"].as_bool()), (Some(true), Some(true), Some(true)));
        assert_eq!((card["effort"].as_str(), card["chatReasoning"].as_str()), (Some("none"), Some("reasoning_effort")), "screen-action profile defaults to thinking off");
        assert!(card.get("key").is_none() && card.get("key_env").is_none() && card.get("builtin").is_none());
        let created: toml::Value = toml::from_str(&settings_text()).unwrap();
        assert_eq!((created["provider"][&first]["effort"].as_str(), created["provider"][&first]["think"].as_str(), created["provider"][&first]["reasoning"].as_str()), (Some("none"), Some("none"), Some("reasoning_effort")), "profile materialises both normal and planning effort explicitly");
        // No speech API yet: the real Config still loads and reports speech as optional/unavailable, so visual + typed input work.
        let without_voice = crate::config::Config::load(&settings, None, None).unwrap();
        assert_eq!(without_voice.provider.api, Api::Chat);
        assert!(!without_voice.transcriber().unwrap().available);

        save(&home, &json!({"name":"第二家 Responses","key":s2,"baseUrl":"https://relay-two.example/openai","model":"vision-plus","protocol":"responses"})).unwrap();
        let st = load(&home).unwrap();
        let second = st.profiles.values().find(|p| p.name == "第二家 Responses").unwrap().id.clone();
        let env2 = st.profiles[&second].key_env.clone();
        assert_eq!(Safe::usual().unwrap().get(&env2).as_deref(), Some(s2));
        assert_eq!(Safe::usual().unwrap().get(&env1).as_deref(), Some(s1), "adding another API leaves the first key untouched");
        assert_eq!(active_id(&home), second, "a newly saved API is ready to use immediately");
        let parsed: toml::Value = toml::from_str(&settings_text()).unwrap();
        assert_eq!(parsed["provider"][&first]["api"].as_str(), Some("chat"));
        assert_eq!(parsed["provider"][&second]["api"].as_str(), Some("responses"));
        assert_eq!(parsed["provider"][&second]["url"].as_str(), Some("https://relay-two.example/openai"));
        let second_before = parsed["provider"][&second].clone();
        let running = crate::config::Config::load(&settings, None, None).unwrap();
        assert_eq!((running.provider.name.as_str(), running.provider.api), (second.as_str(), Api::Responses));
        assert_eq!((running.provider.model.as_str(), running.provider.url.as_str()), ("vision-plus", "https://relay-two.example/openai"));

        // Independent custom speech: own URL, model, protocol and DPAPI slot; saving it does not rewrite visual profiles.
        save_voice(&home, &json!({"baseUrl":"https://speech-one.example/v1/audio/transcriptions","model":"whisper-large-v3","protocol":"transcriptions","key":sv})).unwrap();
        let sv_env = config::SPEECH_KEY_ENV;
        assert_eq!(Safe::usual().unwrap().get(sv_env).as_deref(), Some(sv));
        assert_eq!(Safe::usual().unwrap().get(&env1).as_deref(), Some(s1), "speech key is separate from visual API keys");
        assert!(!store_text().contains(sv) && !settings_text().contains(sv));
        let parsed_after_speech: toml::Value = toml::from_str(&settings_text()).unwrap();
        assert_eq!(parsed_after_speech["provider"][&second], second_before, "saving speech never rewrites the visual provider");
        assert_eq!(parsed_after_speech["provider"][&second]["transcribe"].as_str(), Some("custom"));
        let voice = &parsed_after_speech["transcribe"]["custom"];
        assert_eq!((voice["protocol"].as_str(), voice["model"].as_str(), voice["url"].as_str(), voice["key_env"].as_str()), (Some("transcriptions"), Some("whisper-large-v3"), Some("https://speech-one.example/v1"), Some("ASTERHAND_SPEECH_API_KEY")));
        let cfg = crate::config::Config::load(&settings, None, None).unwrap();
        let tr = cfg.transcriber().unwrap();
        assert!(tr.available && tr.api == Api::OpenAi && tr.model == "whisper-large-v3" && tr.url == "https://speech-one.example/v1" && tr.key_env == sv_env, "Whisper-compatible custom backend resolves independently of main model {}", tr.model);
        let page = state(&home);
        assert_eq!((page["speech"]["configured"].as_bool(), page["speech"]["hasKey"].as_bool(), page["speech"]["model"].as_str()), (Some(true), Some(true), Some("whisper-large-v3")));
        assert_eq!(page["speech"]["protocol"].as_str(), Some("transcriptions"));

        // Switch speech protocol/model with blank key: key stays, main model stays.
        save_voice(&home, &json!({"baseUrl":"https://speech-two.example/v1","model":"qwen3-asr-flash","protocol":"chat_audio","key":""})).unwrap();
        assert_eq!(Safe::usual().unwrap().get(sv_env).as_deref(), Some(sv));
        let cfg = crate::config::Config::load(&settings, None, None).unwrap();
        let tr = cfg.transcriber().unwrap();
        assert!(tr.available && tr.api == Api::Chat && tr.model == "qwen3-asr-flash" && tr.url == "https://speech-two.example/v1", "Chat audio custom backend resolves independently");
        assert_eq!(cfg.provider.model, "vision-plus", "changing speech does not change the visual model");
        let parsed: toml::Value = toml::from_str(&settings_text()).unwrap();
        assert_eq!(parsed["transcribe"]["custom"]["protocol"].as_str(), Some("chat_audio"));

        // Default star and temporary active switch are independent.
        set_default(&home, &first).unwrap();
        let st = load(&home).unwrap();
        assert_eq!((st.default.as_str(), active_id(&home).as_str()), (first.as_str(), first.as_str()));
        activate(&home, &second).unwrap();
        let st = load(&home).unwrap();
        assert_eq!((st.default.as_str(), active_id(&home).as_str()), (first.as_str(), second.as_str()), "temporary switch differs from starred default");
        save(&home, &json!({"id":first,"name":"改名后的中转站","key":"","baseUrl":"https://relay-one.example/v1","model":"deepseek-reasoner","protocol":"chat","effort":"high","chatReasoning":"enable_thinking"})).unwrap();
        let parsed: toml::Value = toml::from_str(&settings_text()).unwrap();
        assert_eq!(parsed["provider"][&first]["model"].as_str(), Some("deepseek-reasoner"));
        assert_eq!((parsed["provider"][&first]["effort"].as_str(), parsed["provider"][&first]["think"].as_str(), parsed["provider"][&first]["reasoning"].as_str()), (Some("high"), Some("high"), Some("enable_thinking")));
        assert_eq!(parsed["provider"][&second], second_before, "editing one API never rewrites another");
        let tuned = crate::config::Config::load(&settings, None, None).unwrap();
        let first_cfg = tuned.named(&first).unwrap();
        assert_eq!((first_cfg.effort.as_str(), first_cfg.think.as_str(), first_cfg.reasoning.as_str()), ("high", "high", "enable_thinking"), "real config carries per-profile effort and Chat wire format");
        assert_eq!(Safe::usual().unwrap().get(&env1).as_deref(), Some(s1));
        assert_eq!(Safe::usual().unwrap().get(&env2).as_deref(), Some(s2));

        // Capability report survives restart.
        {
            let mut saved = load(&home).unwrap();
            saved.profiles.get_mut(&second).unwrap().last_test = Some(Health { ok: true, tested_at: 123, latency_ms: 456, summary: "全部通过".into(), checks: vec![Check { id: "image".into(), label: "图片输入与截图理解".into(), ok: true, detail: "red".into() }] });
            write_store(&home, &saved).unwrap();
        }
        let restarted = state(&home);
        let card = restarted["profiles"].as_array().unwrap().iter().find(|p| p["id"] == second && p["hasKey"] == true).unwrap();
        assert_eq!((card["lastTest"]["ok"].as_bool(), card["lastTest"]["latencyMs"].as_u64(), card["lastTest"]["checks"][0]["label"].as_str()), (Some(true), Some(456), Some("图片输入与截图理解")));

        // Delete starred/inactive profile: only its own key/settings vanish. Delete final visual profile: speech stays fully configured.
        delete(&home, &first).unwrap();
        let st = load(&home).unwrap();
        assert!(!st.profiles.contains_key(&first) && Safe::usual().unwrap().get(&env1).is_none());
        assert_eq!(Safe::usual().unwrap().get(&env2).as_deref(), Some(s2));
        assert_eq!(Safe::usual().unwrap().get(sv_env).as_deref(), Some(sv));
        assert_eq!(active_id(&home), second);
        let parsed: toml::Value = toml::from_str(&settings_text()).unwrap();
        assert!(parsed["provider"].get(&first).is_none() && parsed["provider"][&second]["model"].as_str() == Some("vision-plus"));
        delete(&home, &second).unwrap();
        let st = load(&home).unwrap();
        assert!(st.profiles.is_empty() && Safe::usual().unwrap().get(&env2).is_none());
        assert_eq!(Safe::usual().unwrap().get(sv_env).as_deref(), Some(sv), "removing all visual APIs never removes the independent speech key");
        assert_eq!(active_id(&home), "openai");
        let speech_only = state(&home);
        assert_eq!((speech_only["speech"]["configured"].as_bool(), speech_only["speech"]["hasKey"].as_bool()), (Some(true), Some(true)));

        // Upgrade from previous release: built-in Bailian record -> ordinary editable/deletable profile + independent generic speech, builtin marker gone.
        std::fs::write(&settings, "[model]\nprovider = \"aliyun\"\n\n[provider.aliyun]\napi = \"aliyun\"\nauth = \"api_key\"\nmodel = \"qwen3.8-flash\"\nurl = \"https://dashscope.aliyuncs.com/compatible-mode/v1\"\nkey_env = \"DASHSCOPE_API_KEY\"\ntranscribe = \"aliyun\"\n").unwrap();
        std::fs::write(home.join("apis.toml"), "default = \"aliyun\"\nvoice = \"aliyun\"\n\n[profiles.aliyun]\nid = \"aliyun\"\nname = \"阿里云百炼\"\nprotocol = \"responses\"\nbase_url = \"https://dashscope.aliyuncs.com/compatible-mode/v1\"\nmodel = \"qwen3.8-flash\"\nkey_env = \"DASHSCOPE_API_KEY\"\nbuiltin = \"aliyun\"\n").unwrap();
        let old_secret = "sk-old-dashscope-secret-0123456789";
        Safe::usual().unwrap().put("DASHSCOPE_API_KEY", old_secret).unwrap();
        let migrated = state(&home);
        let list = migrated["profiles"].as_array().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!((list[0]["id"].as_str(), list[0]["name"].as_str(), list[0]["isActive"].as_bool()), (Some("aliyun"), Some("已迁移的 API"), Some(true)));
        assert!(list[0].get("builtin").is_none());
        let st = load(&home).unwrap();
        assert!(st.profiles["aliyun"].builtin.is_none() && matches!(runtime_api(&st.profiles["aliyun"]), Api::Responses));
        assert!(!store_text().contains("builtin") && !store_text().contains("阿里云百炼"));
        let parsed: toml::Value = toml::from_str(&settings_text()).unwrap();
        assert_eq!((parsed["provider"]["aliyun"]["api"].as_str(), parsed["provider"]["aliyun"]["transcribe"].as_str()), (Some("responses"), Some("custom")));
        assert_eq!((parsed["transcribe"]["custom"]["protocol"].as_str(), parsed["transcribe"]["custom"]["model"].as_str()), (Some("chat_audio"), Some("qwen3-asr-flash")));
        assert_eq!(Safe::usual().unwrap().get(sv_env).as_deref(), Some(old_secret), "legacy voice key copied into the independent speech slot");
        let cfg = crate::config::Config::load(&settings, None, None).unwrap();
        assert_eq!((cfg.provider.api, cfg.provider.model.as_str()), (Api::Responses, "qwen3.8-flash"));
        let tr = cfg.transcriber().unwrap();
        assert!(tr.available && tr.api == Api::Chat && tr.model == "qwen3-asr-flash");
        delete(&home, "aliyun").unwrap();
        assert!(load(&home).unwrap().profiles.is_empty() && Safe::usual().unwrap().get(sv_env).as_deref() == Some(old_secret), "migrated profile is a normal deletable user API; speech survives");
    }

    /// Opt-in read-only live probe against the deployed generic Responses profile. Normal test runs skip this.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn real_configured_bailian_probe() {
        if std::env::var("ASTERHAND_REAL_PROBE").as_deref() != Ok("responses") {
            return;
        }
        let user_home = std::path::PathBuf::from(std::env::var("USERPROFILE").unwrap());
        let config_path = std::path::PathBuf::from(std::env::var("ASTERHAND_REAL_CONFIG").expect("path to deployed settings.toml"));
        let cfg = crate::config::Config::load(&config_path, None, None).expect("deployed configuration");
        let p = Profile { id: "live".into(), name: "live".into(), protocol: match cfg.provider.api { Api::Chat => Protocol::Chat, _ => Protocol::Responses }, base_url: cfg.provider.url.clone(), model: cfg.provider.model.clone(), key_env: cfg.provider.key_env.clone(), effort: cfg.provider.effort.clone(), chat_reasoning: ChatReasoning::parse(&cfg.provider.reasoning).unwrap_or_default(), ..Profile::default() };
        let key = Key::load(&p.key_env, &user_home.join(".asterhand").join(".env")).expect("configured API key");
        let h = run_probe(&p, &key).await;
        eprintln!("LIVE API PROBE: {}", serde_json::to_string_pretty(&health_json(&h)).unwrap());
        assert!(h.ok, "live capability probe must pass: {:#?}", h);
    }

    /// Opt-in live verification of the generic custom speech backend with a genuine 16 kHz PCM WAV generated offline.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn real_configured_custom_speech() {
        if std::env::var("ASTERHAND_REAL_SPEECH").as_deref() != Ok("chat_audio") {
            return;
        }
        let user_home = std::path::PathBuf::from(std::env::var("USERPROFILE").unwrap());
        let config_path = std::path::PathBuf::from(std::env::var("ASTERHAND_REAL_CONFIG").expect("path to deployed settings.toml"));
        let cfg = crate::config::Config::load(&config_path, None, None).expect("deployed configuration");
        let to = cfg.transcriber().expect("custom speech config");
        assert!(to.available && to.api == Api::Chat && to.url != "http://example.invalid/", "custom ChatAudio backend must be configured from its own section");
        let key = Key::load(&to.key_env, &user_home.join(".asterhand").join(".env")).expect("independent speech key");
        let wav = std::fs::read(std::env::var("ASTERHAND_REAL_SPEECH_WAV").unwrap()).unwrap();
        let at = wav.windows(4).position(|w| w == b"data").expect("WAV data chunk") + 8;
        let sound: Vec<i16> = wav[at..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
        let dir = std::env::temp_dir().join(format!("asterhand-live-speech-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = crate::log::Log::open(&dir, false).unwrap();
        let ledger = crate::ledger::Ledger::open(&dir.join("costs.jsonl"), crate::config::Budget::default(), crate::config::Price::default()).unwrap();
        let transcriber = crate::transcriber::Transcriber::new(to.clone(), key).unwrap();
        let result = transcriber.write_down(&sound, &ledger, &log).await;
        let _ = std::fs::remove_dir_all(&dir);
        let text = result.expect("live custom speech transcription should succeed");
        eprintln!("LIVE CUSTOM SPEECH: api={} model={} url={} text={:?}", to.api.name(), to.model, to.url, text);
        assert!(!text.trim().is_empty(), "speech service returned no text");
        let lower = text.to_lowercase();
        assert!(lower.contains("notepad") || lower.contains("hello") || lower.contains("open"), "recognised words should resemble the synthesized request: {text:?}");
    }
}
