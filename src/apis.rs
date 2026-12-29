//! Custom API management.
//!
//! Provider settings are just data: display name, OpenAI-compatible base URL, model ID and protocol
//! (Responses or Chat Completions). The settings sections used by the runtime are generated from this store,
//! so adding, editing or removing one API never rewrites another one. API keys never live in the store:
//! each profile gets its own DPAPI-protected slot under `%USERPROFILE%\.sayhand`.
use crate::config::{self, Api, with_line};
use crate::key::{Key, Safe};
use crate::prompts::read_text;
use anyhow::{Context, Result, anyhow, bail};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};
use std::collections::BTreeMap;
use std::io::Cursor;
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const STORE: &str = "apis.toml";
const VOICES: [&str; 3] = ["aliyun", "openai", "deepseek"];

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

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub protocol: Protocol,
    pub base_url: String,
    pub model: String,
    pub key_env: String,
    /// `"aliyun"` for the preserved built-in Bailian profile. Its runtime uses the dedicated DashScope protocol.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub builtin: Option<String>,
    /// Result of the last successful probe request saved for this profile.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_test: Option<Health>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Store {
    /// Starred/default profile.
    default: String,
    /// Voice recognition service, independent of the selected visual model: aliyun | openai | deepseek.
    voice: String,
    profiles: BTreeMap<String, Profile>,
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
    let text = format!("# SayHand API Manager — provider addresses and model IDs only. API keys are stored encrypted under %USERPROFILE%\\.sayhand.\n{}", toml::to_string_pretty(store)?);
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
    if p.builtin.as_deref() == Some("aliyun") {
        Api::Aliyun
    } else {
        match p.protocol {
            Protocol::Responses => Api::Responses,
            Protocol::Chat => Api::Chat,
        }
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
    format!("SAYHAND_{}_KEY", id.to_uppercase().replace(['-', '.'], "_"))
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
            let name = if builtin.is_some() { "阿里云百炼".to_string() } else { id.clone() };
            store.profiles.insert(id.clone(), Profile { id: id.clone(), name, protocol, base_url: url.trim_end_matches('/').into(), model, key_env, builtin, last_test: None });
        }
    }
    // The previous version always had Bailian available through defaults, even if settings.toml never spelled it out.
    if !store.profiles.contains_key("aliyun") {
        store.profiles.insert("aliyun".into(), Profile {
            id: "aliyun".into(),
            name: "阿里云百炼".into(),
            protocol: Protocol::Responses,
            base_url: config::ALIYUN_URL.into(),
            model: "qwen3.8-flash".into(),
            key_env: "DASHSCOPE_API_KEY".into(),
            builtin: Some("aliyun".into()),
            last_test: None,
        });
    }
    if let Some(sec) = doc.get("provider").and_then(|p| p.get(&active)) {
        let v = raw_str(sec, "transcribe").unwrap_or_else(|| if active == "deepseek" { "deepseek".into() } else { "openai".into() });
        store.voice = if VOICES.contains(&v.to_lowercase().as_str()) { v.to_lowercase() } else { "aliyun".into() };
    } else {
        store.voice = "aliyun".into();
    }
    if store.profiles.contains_key(&active) {
        store.default = active;
    }
    store
}

fn load(home: &Path) -> Result<Store> {
    if let Some(mut store) = read_store(home)? {
        if store.voice.is_empty() || !VOICES.contains(&store.voice.as_str()) {
            store.voice = "aliyun".into();
        }
        Ok(store)
    } else {
        let store = bootstrap(home);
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
        "hasKey": has_key(home, p),
        "builtin": p.builtin.is_some(),
        "builtinKind": p.builtin,
        "isDefault": store.default == p.id,
        "isActive": active == p.id && matches!(runtime_api(p), Api::Responses | Api::Chat | Api::Aliyun),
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
            let voices: Vec<Json> = VOICES.iter().map(|v| {
                let (name, key_env) = match *v {
                    "aliyun" => ("阿里云百炼 · qwen3-asr-flash", "DASHSCOPE_API_KEY"),
                    "openai" => ("OpenAI · gpt-transcribe", "OPENAI_API_KEY"),
                    _ => ("DeepSeek · asr", "DEEPSEEK_API_KEY"),
                };
                json!({"id": v, "name": name, "available": Key::load(key_env, &env_file(home)).is_ok()})
            }).collect();
            json!({"profiles": profiles, "default": store.default, "active": active, "voice": store.voice, "voices": voices})
        }
        Err(e) => json!({"profiles": [], "default": "", "active": active_id(home), "voice": "aliyun", "voices": [], "error": format!("{e:#}")}),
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
    for suffix in ["/chat/completions", "/responses"] {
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

fn write_provider(home: &Path, store: &Store, p: &Profile) -> Result<()> {
    let path = home.join("settings.toml");
    let mut text = read_text(&path)?;
    let q = |s: &str| serde_json::to_string(s).expect("string");
    let voice = if VOICES.contains(&store.voice.as_str()) { store.voice.as_str() } else { "aliyun" };
    let lines: [(&str, String); 7] = [
        ("api", q(runtime_api(p).name())),
        ("auth", q("api_key")),
        ("model", q(&p.model)),
        ("url", q(&p.base_url)),
        ("key_env", q(&p.key_env)),
        ("live", q("")),
        ("transcribe", q(voice)),
    ];
    let section = format!("provider.{}", p.id);
    for (k, v) in lines {
        text = with_line(&text, &section, k, &v).map_err(anyhow::Error::msg)?;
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
    if store.profiles.contains_key("aliyun") && excluding != "aliyun" {
        return "aliyun".into();
    }
    store.profiles.keys().find(|k| k.as_str() != excluding).cloned().unwrap_or_default()
}

/// Create or update one profile. A non-empty `key` replaces only this profile's protected key slot.
pub fn save(home: &Path, m: &Json) -> Result<()> {
    let mut store = load(home)?;
    let (name, base_url, model, id, protocol) = parts_of(m)?;
    let name = clean_name(&name)?;
    let model = clean_model(&model)?;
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
    let final_protocol = if p.builtin.as_deref() == Some("aliyun") {
        if protocol != Protocol::Responses {
            bail!("内置阿里云百炼使用百炼兼容协议，不能改成 Chat Completions；可新增一个自定义 API 使用其它协议");
        }
        Protocol::Responses
    } else {
        protocol
    };
    let base_url = clean_url(&base_url, final_protocol)?;
    let key = m["key"].as_str().unwrap_or("").trim();
    let is_new = existing.is_none();
    if is_new && key.is_empty() {
        bail!("请填写 API Key");
    }
    if !key.is_empty() {
        let sane = Key::from(&p.key_env, key)?;
        let _ = &sane;
        Safe::usual().context("找不到 USERPROFILE，无法安全保存 API Key")?.put(&p.key_env, key).map_err(|e| anyhow!("无法保存 API Key：{e:#}"))?;
    } else if !has_key(home, &p) {
        bail!("请填写 API Key");
    }
    p.name = name;
    p.protocol = final_protocol;
    p.base_url = base_url;
    p.model = model;
    // Any change invalidates an old compatibility certificate.
    if existing.as_ref().is_some_and(|old| old.base_url != p.base_url || old.model != p.model || old.protocol != p.protocol) {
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
    if p.builtin.is_some() {
        bail!("内置阿里云百炼配置受保护，不能删除；可以编辑它或添加其它 API");
    }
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

/// Make this profile the model SayHand uses now.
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

/// Voice recognition stays independent. Update the selected profile and every managed profile without touching other providers.
pub fn set_voice(home: &Path, voice: &str) -> Result<()> {
    let voice = voice.trim().to_lowercase();
    if !VOICES.contains(&voice.as_str()) {
        bail!("不支持的语音识别服务");
    }
    let mut store = load(home)?;
    store.voice = voice.clone();
    let profiles: Vec<Profile> = store.profiles.values().cloned().collect();
    for p in &profiles {
        write_provider(home, &store, p)?;
    }
    write_store(home, &store)?;
    Ok(())
}

fn probe_tool() -> Json {
    json!({
        "type": "function",
        "name": "sayhand_probe",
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
const PROBE_ONE: &str = "The attached 64x64 image is a solid color. Call the function sayhand_probe exactly once. Set color to the image's dominant color. Set ops to one operation: {\"do\":\"click\",\"x\":32,\"y\":32}, the center of the image. Output only the function call.";
const PROBE_TWO: &str = "The function result is now available in this conversation. Call sayhand_probe exactly once again. Set color to the color string returned by the function result, and set ops to an empty array []. Output only the function call.";

fn probe_request(p: &Profile, second: Option<(&str, &str)>) -> Json {
    let image = red_png();
    let first_content = json!([{"type": "input_text", "text": PROBE_ONE}, {"type": "input_image", "image_url": image}]);
    let input = match second {
        None => json!([{"role": "user", "content": first_content}]),
        Some((call_id, args)) => json!([
            {"role": "user", "content": first_content},
            {"type": "function_call", "id": format!("fc_{call_id}"), "call_id": call_id, "name": "sayhand_probe", "arguments": args},
            {"type": "function_call_output", "call_id": call_id, "output": "{\"color\":\"blue\",\"status\":\"ok\"}"},
            {"role": "user", "content": [{"type": "input_text", "text": PROBE_TWO}]}
        ]),
    };
    let mut body = json!({"model": p.model, "stream": true, "reasoning": {"effort": "none"}, "tool_choice": "required", "instructions": PROBE_SYSTEM, "tools": [probe_tool()], "input": input});
    if runtime_api(p) != Api::Chat {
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
        ("structured", "SayHand 结构化操作指令", "等待测试"),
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
    let call = first.calls.iter().find(|c| c["name"] == "sayhand_probe");
    let parsed = call.and_then(|c| serde_json::from_str::<Json>(c["arguments"].as_str().unwrap_or("")).ok()).filter(|v| v.is_object());
    let tools_ok = call.is_some() && parsed.is_some();
    let tools_detail = if tools_ok {
        format!("模型返回了 sayhand_probe 工具调用，参数：{}", call.map(|c| c["arguments"].as_str().unwrap_or("")).unwrap_or("").chars().take(180).collect::<String>())
    } else if let Some(c) = first.calls.first() {
        format!("收到工具调用 {}，但不是要求的 sayhand_probe 或参数不是合法 JSON：{}", c["name"].as_str().unwrap_or("?"), c["arguments"].as_str().unwrap_or("").chars().take(180).collect::<String>())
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
                    if let Some(c2) = o.calls.iter().find(|c| c["name"] == "sayhand_probe") {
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
        format!("不兼容或未通过：{}。该模型不能作为 SayHand 主视觉操作模型。", failed.join("、"))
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
        match old {
            Some(mut p) => {
                p.name = if name.is_empty() { p.name } else { name };
                p.base_url = base_url;
                p.model = model;
                p.protocol = protocol;
                p
            }
            None => {
                let id = generated_id(&store);
                let key_env = generated_key_env(&id);
                Profile { id, name, protocol, base_url, model, key_env, builtin: None, last_test: None }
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
                    let v0 = json!({"id":"chatcmpl-mock","object":"chat.completion.chunk","choices":[{"index":0,"delta":{"role":"assistant","tool_calls":[{"index":0,"id":call_id,"type":"function","function":{"name":"sayhand_probe","arguments":args}}]},"finish_reason":null}]});
                    let v1 = json!({"id":"chatcmpl-mock","object":"chat.completion.chunk","choices":[{"index":0,"delta":{},"finish_reason":"tool_calls"}]});
                    let v2 = json!({"id":"chatcmpl-mock","object":"chat.completion.chunk","choices":[],"usage":{"prompt_tokens":120,"completion_tokens":20,"total_tokens":140}});
                    format!("data: {v0}\n\ndata: {v1}\n\ndata: {v2}\n\ndata: [DONE]\n\n")
                } else {
                    let events = [
                        json!({"type":"response.created","response":{"id":"resp_mock","status":"in_progress","output":[]}}),
                        json!({"type":"response.output_item.added","item":{"type":"function_call","id":"fc_mock","call_id":call_id,"name":"sayhand_probe","arguments":""}}),
                        json!({"type":"response.function_call_arguments.delta","item_id":"fc_mock","delta":args}),
                        json!({"type":"response.function_call_arguments.done","item_id":"fc_mock","arguments":args}),
                        json!({"type":"response.completed","response":{"id":"resp_mock","status":"completed","output":[{"type":"function_call","id":"fc_mock","call_id":call_id,"name":"sayhand_probe","arguments":args}],"usage":{"input_tokens":120,"output_tokens":20,"total_tokens":140}}}),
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
            let p = Profile { id: "mock".into(), name: "Mock Relay".into(), protocol, base_url: base, model: "mock-vision".into(), key_env: "MOCK_KEY".into(), builtin: None, last_test: None };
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
                    assert_eq!(got[0].1["tools"][0]["function"]["name"], "sayhand_probe");
                    let m2 = got[1].1["messages"].as_array().unwrap();
                    assert!(m2.iter().any(|x| x["role"] == "assistant" && x["tool_calls"][0]["id"] == "call_mock_1"));
                    assert!(m2.iter().any(|x| x["role"] == "tool" && x["tool_call_id"] == "call_mock_1" && x["content"].as_str().unwrap().contains("blue")), "tool result was sent back in the second turn");
                    assert!(got[1].1.to_string().contains("call_mock_1"));
                }
                Protocol::Responses => {
                    assert!(got[0].0.starts_with("POST /v1/responses "), "{}", got[0].0);
                    assert!(got[0].1["input"].to_string().contains("data:image/png;base64,"), "screenshot reached Responses gateway");
                    assert_eq!(got[0].1["tools"][0]["name"], "sayhand_probe");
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

    /// Run with an isolated USERPROFILE (and SAYHAND_APIS_TEST_HOME pointing at it), never against the user's real keys.
    #[test]
    fn manager_crud_keeps_keys_protected_and_profiles_isolated() {
        let Ok(home) = std::env::var("SAYHAND_APIS_TEST_HOME").map(std::path::PathBuf::from) else { return };
        let profile_home = std::path::PathBuf::from(std::env::var("USERPROFILE").unwrap());
        assert!(profile_home.starts_with(&home) && home.join("_apis_isolation_test").exists(), "test needs its own temporary profile");
        let original = "[model]\nprovider = \"aliyun\"\n\n[provider.aliyun]\napi = \"aliyun\"\nauth = \"api_key\"\nmodel = \"qwen3.8-flash\"\neffort = \"none\"\nthink = \"none\"\nurl = \"https://dashscope.aliyuncs.com/compatible-mode/v1\"\nkey_env = \"DASHSCOPE_API_KEY\"\nlive = \"\"\ntranscribe = \"aliyun\"\n";
        let settings = home.join("settings.toml");
        std::fs::write(&settings, original).unwrap();
        let store_text = || std::fs::read_to_string(home.join("apis.toml")).unwrap();
        let settings_text = || std::fs::read_to_string(&settings).unwrap();
        let s1 = "sk-isolation-secret-one-0123456789";
        let s2 = "relay-two-secret-value-9876543210";
        let initial = state(&home);
        assert!(initial["profiles"].as_array().unwrap().iter().any(|p| p["id"] == "aliyun" && p["builtin"] == true && p["protocol"] == "responses"));
        save(&home, &json!({"name":"我的中转站","key":s1,"baseUrl":"https://relay-one.example/v1","model":"deepseek-chat","protocol":"chat"})).unwrap();
        let st = load(&home).unwrap();
        let first = st.profiles.values().find(|p| p.name == "我的中转站").unwrap().id.clone();
        let (env1, model1) = (st.profiles[&first].key_env.clone(), st.profiles[&first].model.clone());
        assert_eq!(model1, "deepseek-chat");
        assert_ne!(env1, "DASHSCOPE_API_KEY");
        assert_eq!(Safe::usual().unwrap().get(&env1).as_deref(), Some(s1));
        assert!(!settings_text().contains(s1) && !store_text().contains(s1) && !state(&home).to_string().contains(s1), "plaintext key must not appear in settings, store or page state");
        assert!(settings_text().contains("api = \"chat\"") && settings_text().contains("url = \"https://relay-one.example/v1\""));
        let page = state(&home);
        let card = page["profiles"].as_array().unwrap().iter().find(|p| p["id"] == first.as_str()).unwrap();
        assert_eq!((card["hasKey"].as_bool(), card["isActive"].as_bool(), card["isDefault"].as_bool()), (Some(true), Some(true), Some(true)));
        assert!(card.get("key").is_none() && card.get("key_env").is_none());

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
        assert_eq!(parsed["provider"][&first]["model"].as_str(), Some("deepseek-chat"));
        assert_eq!(parsed["provider"][&second]["url"].as_str(), Some("https://relay-two.example/openai"));
        let second_before = parsed["provider"][&second].clone();
        let running = crate::config::Config::load(&settings, None, None).unwrap();
        assert_eq!((running.provider.name.as_str(), running.provider.api), (second.as_str(), Api::Responses));
        assert_eq!((running.provider.model.as_str(), running.provider.url.as_str(), running.provider.transcribe.as_str()), ("vision-plus", "https://relay-two.example/openai", "aliyun"), "generated section loads in the real Config and keeps voice independent");

        set_default(&home, &first).unwrap();
        let st = load(&home).unwrap();
        assert_eq!((st.default.as_str(), active_id(&home).as_str()), (first.as_str(), first.as_str()));
        activate(&home, &second).unwrap();
        let st = load(&home).unwrap();
        assert_eq!((st.default.as_str(), active_id(&home).as_str()), (first.as_str(), second.as_str()), "temporary switch differs from starred default");

        // Rename/model edit of the first profile with an empty key field: old key stays, second profile byte-for-byte in settings.
        save(&home, &json!({"id":first,"name":"改名后的中转站","key":"","baseUrl":"https://relay-one.example/v1","model":"deepseek-reasoner","protocol":"chat"})).unwrap();
        let parsed: toml::Value = toml::from_str(&settings_text()).unwrap();
        assert_eq!(parsed["provider"][&first]["model"].as_str(), Some("deepseek-reasoner"));
        assert_eq!(parsed["provider"][&second], second_before, "editing one API never rewrites another");
        assert_eq!(Safe::usual().unwrap().get(&env1).as_deref(), Some(s1));
        assert_eq!(Safe::usual().unwrap().get(&env2).as_deref(), Some(s2));
        assert_eq!(active_id(&home), second);

        set_voice(&home, "deepseek").unwrap();
        let parsed: toml::Value = toml::from_str(&settings_text()).unwrap();
        assert_eq!(parsed["provider"][&first]["transcribe"].as_str(), Some("deepseek"));
        assert_eq!(parsed["provider"][&second]["transcribe"].as_str(), Some("deepseek"));
        assert_eq!(parsed["provider"]["aliyun"]["transcribe"].as_str(), Some("deepseek"));
        assert_eq!(parsed["provider"][&first]["model"].as_str(), Some("deepseek-reasoner"), "voice is independent of the visual model");
        assert_eq!(state(&home)["voice"], "deepseek");
        let second_before_delete = parsed["provider"][&second].clone();

        // Deleting the starred but inactive profile removes only its own key and settings section.
        delete(&home, &first).unwrap();
        let st = load(&home).unwrap();
        assert!(!st.profiles.contains_key(&first));
        assert!(Safe::usual().unwrap().get(&env1).is_none());
        assert_eq!(Safe::usual().unwrap().get(&env2).as_deref(), Some(s2), "deleting one API never touches another key");
        let parsed: toml::Value = toml::from_str(&settings_text()).unwrap();
        assert!(parsed["provider"].get(&first).is_none() && parsed["provider"][&second] == second_before_delete);
        assert_eq!(active_id(&home), second);
        assert!(st.profiles.contains_key("aliyun"), "the preserved Bailian profile stays");
        assert!(delete(&home, "aliyun").is_err(), "built-in Bailian cannot be deleted by accident");

        // Restart is just a fresh load from disk: profiles, keys, default and voice are still there.
        {
            let mut saved = load(&home).unwrap();
            saved.profiles.get_mut(&second).unwrap().last_test = Some(Health { ok: true, tested_at: 123, latency_ms: 456, summary: "全部通过".into(), checks: vec![Check { id: "image".into(), label: "图片输入与截图理解".into(), ok: true, detail: "red".into() }] });
            write_store(&home, &saved).unwrap();
        }
        let restarted = state(&home);
        let card = restarted["profiles"].as_array().unwrap().iter().find(|p| p["id"] == second && p["hasKey"] == true).unwrap();
        assert_eq!((card["lastTest"]["ok"].as_bool(), card["lastTest"]["latencyMs"].as_u64(), card["lastTest"]["checks"][0]["label"].as_str()), (Some(true), Some(456), Some("图片输入与截图理解")), "capability report survives a restart");
        let again = load(&home).unwrap();
        assert_eq!(again.default, "aliyun");
        assert_eq!(again.voice, "deepseek");
        assert!(matches!(again.profiles[&second].protocol, Protocol::Responses));
        assert!(matches!(again.profiles["aliyun"].protocol, Protocol::Responses));
        let final_running = crate::config::Config::load(&settings, None, None).unwrap();
        assert_eq!((final_running.provider.name.as_str(), final_running.provider.api), (second.as_str(), Api::Responses));
        assert_eq!((final_running.provider.model.as_str(), final_running.provider.transcribe.as_str()), ("vision-plus", "deepseek"));
        assert!(final_running.named("aliyun").is_ok());
    }

    /// Opt-in live probe against the already configured Bailian profile. Normal test runs skip this.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn real_configured_bailian_probe() {
        if std::env::var("SAYHAND_REAL_PROBE").as_deref() != Ok("aliyun") {
            return;
        }
        // Read-only against the real encrypted key. `SAYHAND_REAL_CONFIG` points to the deployed settings using that key.
        let user_home = std::path::PathBuf::from(std::env::var("USERPROFILE").unwrap());
        let config_path = std::path::PathBuf::from(std::env::var("SAYHAND_REAL_CONFIG").expect("path to deployed settings.toml"));
        let cfg = crate::config::Config::load(&config_path, None, None).expect("deployed Bailian configuration");
        assert_eq!(cfg.provider.api, Api::Aliyun);
        let p = Profile { id: "aliyun".into(), name: "阿里云百炼".into(), protocol: Protocol::Responses, base_url: cfg.provider.url.clone(), model: cfg.provider.model.clone(), key_env: cfg.provider.key_env.clone(), builtin: Some("aliyun".into()), last_test: None };
        let key = Key::load(&p.key_env, &user_home.join(".sayhand").join(".env")).expect("configured Bailian key");
        let h = run_probe(&p, &key).await;
        eprintln!("LIVE BAILIAN PROBE: {}", serde_json::to_string_pretty(&health_json(&h)).unwrap());
        assert!(h.ok, "live Bailian capability probe must pass: {:#?}", h);
    }
}
