//! Adapters for generic OpenAI Chat Completions compatible providers.
//!
//! AsterHand's agent speaks the OpenAI Responses API internally: a request has `instructions`, a list of input
//! items and function tools, and a stream of `response.*` events drives the action reader. Some OpenAI compatible
//! services only offer `/chat/completions`. This module converts the internal request into a Chat Completions
//! request and turns streamed `chat.completion.chunk` deltas back into the same `response.*` events the rest of
//! AsterHand already understands. Nothing provider-specific is stored here: any compatible base URL and model work.
use anyhow::Result;
use bytes::Bytes;
use futures_util::{Stream, StreamExt};
use serde_json::{Map, Value, json};
use std::collections::VecDeque;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};

pub type ByteStream = Pin<Box<dyn Stream<Item = reqwest::Result<Bytes>> + Send>>;
static LOCAL_RESPONSES: AtomicU64 = AtomicU64::new(1);

fn text_of(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| match p {
                Value::String(s) => Some(s.clone()),
                _ => p["text"].as_str().map(String::from),
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// User content in Chat Completions form: a plain string when there is only text, otherwise content parts with
/// `text` and `image_url`. AsterHand's screenshots are Data URIs and go into `image_url.url` unchanged.
fn chat_content(content: &Value) -> Value {
    let Value::Array(parts) = content else { return json!(text_of(content)) };
    let mut out = vec![];
    for part in parts {
        match part["type"].as_str().unwrap_or("") {
            "input_text" | "output_text" | "text" => {
                if let Some(t) = part["text"].as_str() {
                    out.push(json!({"type": "text", "text": t}));
                }
            }
            "input_image" | "image_url" => {
                let url = part["image_url"].as_str().map(String::from).or_else(|| part["image_url"]["url"].as_str().map(String::from)).unwrap_or_default();
                if !url.is_empty() {
                    out.push(json!({"type": "image_url", "image_url": {"url": url}}));
                }
            }
            "refusal" => {
                if let Some(t) = part["refusal"].as_str() {
                    out.push(json!({"type": "text", "text": t}));
                }
            }
            _ => {
                if let Some(t) = part["text"].as_str() {
                    out.push(json!({"type": "text", "text": t}));
                }
            }
        }
    }
    if out.iter().all(|p| p["type"] == "text") {
        json!(out.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"))
    } else {
        Value::Array(out)
    }
}

fn tool_output(output: &Value) -> Value {
    match output {
        Value::String(s) => json!(s),
        Value::Array(_) => chat_content(output),
        Value::Null => json!(""),
        other => json!(other.to_string()),
    }
}

fn flush_tools(messages: &mut Vec<Value>, pending: &mut Vec<Value>) {
    if pending.is_empty() {
        return;
    }
    messages.push(json!({"role": "assistant", "content": Value::Null, "tool_calls": std::mem::take(pending)}));
}

/// Translate the internal Responses-shaped request (built by `Vision::body`) into a Chat Completions request.
pub fn request_body(internal: &Value) -> Value {
    let model = internal["model"].as_str().unwrap_or("").to_string();
    let stream = internal["stream"].as_bool().unwrap_or(false);
    let mut messages: Vec<Value> = vec![];
    if let Some(system) = internal["instructions"].as_str().filter(|s| !s.is_empty()) {
        messages.push(json!({"role": "system", "content": system}));
    }
    match &internal["input"] {
        Value::String(s) => messages.push(json!({"role": "user", "content": s})),
        Value::Array(items) => {
            let mut pending = vec![];
            for item in items {
                let ty = item["type"].as_str().unwrap_or("");
                if ty == "function_call" {
                    let call_id = item["call_id"].as_str().filter(|s| !s.is_empty()).or_else(|| item["id"].as_str()).unwrap_or("call_unknown");
                    let name = item["name"].as_str().unwrap_or("");
                    let arguments = match &item["arguments"] {
                        Value::String(s) => s.clone(),
                        Value::Null => "{}".into(),
                        other => other.to_string(),
                    };
                    if !name.is_empty() {
                        pending.push(json!({"id": call_id, "type": "function", "function": {"name": name, "arguments": arguments}}));
                    }
                    continue;
                }
                flush_tools(&mut messages, &mut pending);
                match ty {
                    "function_call_output" => {
                        let call_id = item["call_id"].as_str().unwrap_or("");
                        messages.push(json!({"role": "tool", "tool_call_id": call_id, "content": tool_output(&item["output"])}));
                    }
                    "message" => {
                        let role = item["role"].as_str().unwrap_or("user");
                        let content = chat_content(&item["content"]);
                        messages.push(json!({"role": role, "content": content}));
                    }
                    "reasoning" => {}
                    _ if item.get("role").is_some() => {
                        let role = item["role"].as_str().unwrap_or("user");
                        let content = chat_content(&item["content"]);
                        messages.push(json!({"role": role, "content": content}));
                    }
                    _ => {}
                }
            }
            flush_tools(&mut messages, &mut pending);
        }
        _ => {}
    }
    let mut out = Map::new();
    out.insert("model".into(), json!(model));
    out.insert("messages".into(), Value::Array(messages));
    out.insert("stream".into(), json!(stream));
    // Reasoning control is protocol- and vendor-specific on Chat Completions. The profile chooses the wire format;
    // `none` is the default and is sent explicitly so a thinking model does not silently keep reasoning on.
    let effort = internal["reasoning"]["effort"].as_str().unwrap_or("none").trim().to_lowercase();
    let wire = internal["asterhand_chat_reasoning"].as_str().unwrap_or("reasoning_effort");
    match wire {
        "reasoning_effort" => {
            out.insert("reasoning_effort".into(), json!(effort));
        }
        "enable_thinking" => {
            // This wire format only has an on/off switch; any non-none strength enables thinking, low/medium/high are not transmitted.
            out.insert("enable_thinking".into(), json!(effort != "none"));
        }
        "thinking_type" | "thinking" => {
            out.insert("thinking".into(), json!({"type": if effort == "none" { "disabled" } else { "enabled" }}));
        }
        // "omit" and unknown formats deliberately send no reasoning field.
        _ => {}
    }
    if let Some(tools) = internal["tools"].as_array() {
        let mapped: Vec<Value> = tools
            .iter()
            .filter_map(|t| {
                if let Some(function) = t["function"].as_object() {
                    // Already Chat-shaped: copy only the standard fields.
                    let mut f = Map::new();
                    for k in ["name", "description", "parameters"] {
                        if let Some(v) = function.get(k) {
                            f.insert(k.into(), v.clone());
                        }
                    }
                    return Some(json!({"type": "function", "function": Value::Object(f)}));
                }
                if t["type"].as_str() != Some("function") {
                    return None;
                }
                let mut f = Map::new();
                f.insert("name".into(), t["name"].clone());
                if let Some(d) = t.get("description") {
                    f.insert("description".into(), d.clone());
                }
                f.insert("parameters".into(), t["parameters"].clone());
                Some(json!({"type": "function", "function": Value::Object(f)}))
            })
            .collect();
        if !mapped.is_empty() {
            out.insert("tools".into(), Value::Array(mapped));
            if let Some(choice) = internal["tool_choice"].as_str() {
                // "required" is not accepted by every Chat Completions compatible service. AsterHand's prompts
                // demand tool calls; "auto" is accepted by essentially all of them.
                out.insert("tool_choice".into(), json!(if choice == "required" { "auto" } else { choice }));
            }
        }
    }
    if let Some(n) = internal["max_output_tokens"].as_u64() {
        out.insert("max_tokens".into(), json!(n));
    }
    Value::Object(out)
}

/// Bring Chat Completions usage counters into the Responses shape used by `token_cost`.
pub fn normalize_usage(u: &Value) -> Value {
    let inp = u["prompt_tokens"].as_u64().or_else(|| u["input_tokens"].as_u64()).unwrap_or(0);
    let out = u["completion_tokens"].as_u64().or_else(|| u["output_tokens"].as_u64()).unwrap_or(0);
    let cached = u["prompt_tokens_details"]["cached_tokens"].as_u64().or_else(|| u["input_tokens_details"]["cached_tokens"].as_u64()).unwrap_or(0);
    let thought = u["completion_tokens_details"]["reasoning_tokens"].as_u64().or_else(|| u["output_tokens_details"]["reasoning_tokens"].as_u64()).unwrap_or(0);
    json!({
        "input_tokens": inp,
        "input_tokens_details": {"cached_tokens": cached},
        "output_tokens": out,
        "output_tokens_details": {"reasoning_tokens": thought},
        "total_tokens": u["total_tokens"].as_u64().unwrap_or(inp + out),
    })
}

fn message_output(text: &str) -> Value {
    json!({"type": "message", "role": "assistant", "status": "completed", "content": [{"type": "output_text", "text": text}]})
}

fn function_output(id: &str, call_id: &str, name: &str, arguments: &str) -> Value {
    json!({"type": "function_call", "id": id, "call_id": call_id, "name": name, "arguments": arguments})
}

/// Translate a non-streaming `chat.completion` JSON response into a Responses-shaped response object.
pub fn response_from_chat(chat: &Value) -> Value {
    let message = &chat["choices"][0]["message"];
    let mut output = vec![];
    let content = match &message["content"] {
        Value::String(s) => s.clone(),
        Value::Array(_) => text_of(&message["content"]),
        _ => String::new(),
    };
    if !content.is_empty() && message["tool_calls"].as_array().is_none_or(|a| a.is_empty()) {
        output.push(message_output(&content));
    }
    for (i, tc) in message["tool_calls"].as_array().into_iter().flatten().enumerate() {
        let call_id = tc["id"].as_str().filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(|| format!("call_chat_{i}"));
        let name = tc["function"]["name"].as_str().unwrap_or("");
        let args = tc["function"]["arguments"].as_str().unwrap_or("{}");
        if !name.is_empty() {
            output.push(function_output(&format!("fc_{call_id}"), &call_id, name, args));
        }
    }
    json!({
        "id": chat["id"].as_str().filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(|| format!("resp_chat_local_{}", LOCAL_RESPONSES.fetch_add(1, Ordering::Relaxed))),
        "object": "response",
        "status": "completed",
        "output": output,
        "usage": normalize_usage(&chat["usage"]),
    })
}

struct Pending {
    index: u64,
    item_id: String,
    call_id: String,
    name: String,
    args: String,
    added: bool,
    done: bool,
}

/// Reads a Chat Completions SSE stream and yields Responses-shaped events:
/// `response.output_item.added`, `response.function_call_arguments.delta/done`, then `response.completed`.
pub struct ChatStream {
    stream: ByteStream,
    buf: Vec<u8>,
    queue: VecDeque<Value>,
    pending: Vec<Pending>,
    id: String,
    usage: Value,
    content: String,
    completed: bool,
    eof: bool,
    saw_sse: bool,
    data_events: u64,
    argument_deltas: u64,
}

impl ChatStream {
    pub fn new(response: reqwest::Response) -> Self {
        Self::from_stream(Box::pin(response.bytes_stream()))
    }

    pub fn from_stream(stream: ByteStream) -> Self {
        Self { stream, buf: vec![], queue: VecDeque::new(), pending: vec![], id: String::new(), usage: Value::Null, content: String::new(), completed: false, eof: false, saw_sse: false, data_events: 0, argument_deltas: 0 }
    }

    /// Number of JSON SSE `data:` events consumed. A working streaming endpoint sends more than one.
    pub fn data_events(&self) -> u64 {
        self.data_events
    }

    /// Number of incremental function-argument fragments received.
    pub fn argument_deltas(&self) -> u64 {
        self.argument_deltas
    }

    /// Ordinary assistant text received so far (empty when the model answered only with tool calls).
    pub fn content(&self) -> &str {
        &self.content
    }

    fn ensure_added(&mut self, pos: usize) {
        if self.pending[pos].added || self.pending[pos].name.is_empty() {
            return;
        }
        if self.pending[pos].call_id.is_empty() {
            self.pending[pos].call_id = format!("call_chat_{}", self.pending[pos].index);
        }
        let call_id = self.pending[pos].call_id.clone();
        let item_id = format!("fc_{call_id}");
        let name = self.pending[pos].name.clone();
        self.pending[pos].item_id = item_id.clone();
        self.pending[pos].added = true;
        self.queue.push_back(json!({"type": "response.output_item.added", "item": {"type": "function_call", "id": item_id, "call_id": call_id, "name": name}}));
        if !self.pending[pos].args.is_empty() {
            let delta = self.pending[pos].args.clone();
            self.argument_deltas += 1;
            self.queue.push_back(json!({"type": "response.function_call_arguments.delta", "item_id": item_id, "delta": delta}));
        }
    }

    fn on_tool_chunk(&mut self, tc: &Value) {
        let index = tc["index"].as_u64().unwrap_or(0);
        let pos = match self.pending.iter().position(|p| p.index == index) {
            Some(pos) => pos,
            None => {
                self.pending.push(Pending { index, item_id: String::new(), call_id: String::new(), name: String::new(), args: String::new(), added: false, done: false });
                self.pending.len() - 1
            }
        };
        if self.pending[pos].done {
            return;
        }
        if let Some(id) = tc["id"].as_str().filter(|s| !s.is_empty()) {
            // Keep the id already announced in output_item.added stable; some gateways only send it once.
            if !self.pending[pos].added && self.pending[pos].call_id.is_empty() {
                self.pending[pos].call_id = id.into();
            }
        }
        let function = &tc["function"];
        if let Some(name) = function["name"].as_str().filter(|s| !s.is_empty()) {
            if self.pending[pos].name.is_empty() {
                self.pending[pos].name = name.into();
            } else if !self.pending[pos].added && self.pending[pos].name != name {
                self.pending[pos].name.push_str(name);
            }
        }
        if let Some(fragment) = function["arguments"].as_str().filter(|s| !s.is_empty()) {
            self.pending[pos].args.push_str(fragment);
            if self.pending[pos].added {
                let item_id = self.pending[pos].item_id.clone();
                self.argument_deltas += 1;
                self.queue.push_back(json!({"type": "response.function_call_arguments.delta", "item_id": item_id, "delta": fragment}));
            }
        }
        self.ensure_added(pos);
    }

    fn finalize_tools(&mut self) {
        for pos in 0..self.pending.len() {
            if self.pending[pos].done || self.pending[pos].name.is_empty() {
                continue;
            }
            self.ensure_added(pos);
            let item_id = self.pending[pos].item_id.clone();
            let args = self.pending[pos].args.clone();
            self.pending[pos].done = true;
            self.queue.push_back(json!({"type": "response.function_call_arguments.done", "item_id": item_id, "arguments": args}));
        }
    }

    fn finish_stream(&mut self) {
        if self.completed {
            return;
        }
        self.finalize_tools();
        let mut output = vec![];
        if !self.content.is_empty() && self.pending.is_empty() {
            output.push(message_output(&self.content));
        }
        let mut calls: Vec<&Pending> = self.pending.iter().collect();
        calls.sort_by_key(|p| p.index);
        for p in calls {
            if p.name.is_empty() {
                continue;
            }
            let args = if p.args.trim().is_empty() { "{}" } else { &p.args };
            output.push(function_output(&p.item_id, &p.call_id, &p.name, args));
        }
        let id = if self.id.is_empty() { format!("resp_chat_local_{}", LOCAL_RESPONSES.fetch_add(1, Ordering::Relaxed)) } else { self.id.clone() };
        self.queue.push_back(json!({"type": "response.completed", "response": {"id": id, "object": "response", "status": "completed", "output": output, "usage": normalize_usage(&self.usage)}}));
        self.completed = true;
    }

    fn handle_chunk(&mut self, v: &Value) {
        if v.get("error").is_some() && v.get("choices").is_none() {
            let message = v["error"]["message"].as_str().map(String::from).unwrap_or_else(|| v["error"].to_string());
            self.queue.push_back(json!({"type": "error", "message": message}));
            return;
        }
        if let Some(id) = v["id"].as_str().filter(|s| !s.is_empty()) {
            self.id = id.into();
        }
        if v["usage"].is_object() {
            self.usage = v["usage"].clone();
        }
        let Some(choice) = v["choices"].as_array().and_then(|a| a.first()) else { return };
        if let Some(content) = choice["delta"]["content"].as_str() {
            self.content.push_str(content);
        }
        if let Some(delta_content) = choice["message"]["content"].as_str() {
            self.content.push_str(delta_content);
        }
        if let Some(tcs) = choice["delta"]["tool_calls"].as_array() {
            for (i, tc) in tcs.iter().enumerate() {
                let mut tc = tc.clone();
                if tc.get("index").is_none() {
                    tc["index"] = json!(i);
                }
                self.on_tool_chunk(&tc);
            }
        }
        if let Some(tcs) = choice["message"]["tool_calls"].as_array() {
            for (i, tc) in tcs.iter().enumerate() {
                let mut tc = tc.clone();
                if tc.get("index").is_none() {
                    tc["index"] = json!(i);
                }
                self.on_tool_chunk(&tc);
            }
        }
        if choice["finish_reason"].as_str().is_some_and(|s| !s.is_empty()) {
            // Tool arguments are complete now; actions can be executed without waiting for the usage chunk.
            self.finalize_tools();
        }
    }

    fn handle_line(&mut self, line: &[u8]) {
        let line = line.trim_ascii();
        let Some(data) = line.strip_prefix(b"data:") else { return };
        let data = data.trim_ascii_start();
        if data.is_empty() {
            return;
        }
        self.saw_sse = true;
        if data == b"[DONE]" {
            self.finish_stream();
            return;
        }
        if let Ok(v) = serde_json::from_slice::<Value>(data) {
            self.data_events += 1;
            self.handle_chunk(&v);
        }
    }

    fn drain_lines(&mut self) {
        while let Some(p) = self.buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=p).collect();
            self.handle_line(&line);
        }
    }

    /// Next synthetic Responses event, or None at the end of the stream.
    pub async fn next(&mut self) -> Result<Option<Value>> {
        loop {
            if let Some(v) = self.queue.pop_front() {
                return Ok(Some(v));
            }
            if self.eof {
                if !self.completed {
                    // Some gateways ignore stream=true and answer with one ordinary JSON object.
                    let rest = self.buf.trim_ascii();
                    if !self.saw_sse && rest.starts_with(b"{") {
                        if let Ok(v) = serde_json::from_slice::<Value>(rest) {
                            self.handle_chunk(&v);
                        }
                    }
                    self.finish_stream();
                    continue;
                }
                return Ok(None);
            }
            match self.stream.next().await {
                Some(Ok(chunk)) => {
                    self.buf.extend_from_slice(&chunk);
                    self.drain_lines();
                }
                Some(Err(e)) => return Err(anyhow::Error::from(e)),
                None => {
                    self.eof = true;
                    self.drain_lines();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vision::{ModelEv, Reader};

    fn chunks(lines: &[&str]) -> ByteStream {
        let all: Vec<reqwest::Result<Bytes>> = lines.iter().map(|s| Ok(Bytes::from(s.to_string()))).collect();
        Box::pin(futures_util::stream::iter(all))
    }

    #[test]
    fn screenshots_tools_and_tool_results_become_chat_messages() {
        let internal = json!({
            "model": "my-model",
            "stream": true,
            "instructions": "You control the desktop.",
            "reasoning": {"effort": "none"},
            "tool_choice": "required",
            "tools": [{"type": "function", "name": "computer", "description": "do it", "strict": true, "parameters": {"type": "object", "properties": {"steps": {"type": "array"}}}}],
            "input": [
                {"role": "user", "content": [{"type": "input_text", "text": "Screen now:"}, {"type": "input_image", "image_url": "data:image/jpeg;base64,AAAA"}]},
                {"type": "function_call", "id": "fc_1", "call_id": "call_1", "name": "computer", "arguments": "{\"steps\":[{\"do\":\"click\",\"x\":1,\"y\":2}]}"},
                {"type": "function_call_output", "call_id": "call_1", "output": "clicked"},
                {"role": "user", "content": [{"type": "input_text", "text": "next"}]}
            ]
        });
        let b = request_body(&internal);
        assert_eq!((&b["model"], &b["stream"], &b["tool_choice"]), (&json!("my-model"), &json!(true), &json!("auto")));
        let msgs = b["messages"].as_array().unwrap();
        assert_eq!(msgs.len(), 5);
        assert_eq!(msgs[0], json!({"role": "system", "content": "You control the desktop."}));
        assert_eq!(msgs[1]["role"], "user");
        assert_eq!(msgs[1]["content"][1]["type"], "image_url");
        assert_eq!(msgs[1]["content"][1]["image_url"]["url"], "data:image/jpeg;base64,AAAA");
        assert_eq!(msgs[2]["role"], "assistant");
        assert_eq!(msgs[2]["tool_calls"][0]["id"], "call_1");
        assert_eq!(msgs[2]["tool_calls"][0]["function"]["name"], "computer");
        assert_eq!(msgs[3], json!({"role": "tool", "tool_call_id": "call_1", "content": "clicked"}));
        assert_eq!(msgs[4], json!({"role": "user", "content": "next"}));
        assert_eq!(b["tools"][0]["function"]["parameters"]["type"], "object");
        assert!(b["tools"][0]["function"].get("strict").is_none());
        assert!(b.get("reasoning").is_none() && b.get("store").is_none());
        assert_eq!(b["reasoning_effort"], "none", "default profile explicitly asks the Chat model not to think");
    }

    #[test]
    fn reasoning_strength_maps_to_each_supported_chat_wire_format() {
        let internal = |effort: &str, wire: &str| json!({"model": "m", "stream": true, "reasoning": {"effort": effort}, "asterhand_chat_reasoning": wire, "input": "hi"});
        let b = request_body(&internal("none", "reasoning_effort"));
        assert_eq!((b["reasoning_effort"].as_str(), b.get("enable_thinking"), b.get("thinking")), (Some("none"), None, None));
        let b = request_body(&internal("high", "reasoning_effort"));
        assert_eq!(b["reasoning_effort"], "high");
        let b = request_body(&internal("none", "enable_thinking"));
        assert_eq!((b["enable_thinking"].as_bool(), b.get("reasoning_effort"), b.get("thinking")), (Some(false), None, None));
        let b = request_body(&internal("low", "enable_thinking"));
        assert_eq!(b["enable_thinking"], true, "binary toggle: any non-none strength enables it");
        assert!(b.get("reasoning_effort").is_none());
        let b = request_body(&internal("none", "thinking_type"));
        assert_eq!(b["thinking"], json!({"type": "disabled"}));
        assert!(b.get("enable_thinking").is_none() && b.get("reasoning_effort").is_none());
        let b = request_body(&internal("medium", "thinking_type"));
        assert_eq!(b["thinking"], json!({"type": "enabled"}));
        let b = request_body(&internal("none", "omit"));
        assert!(b.get("reasoning_effort").is_none() && b.get("enable_thinking").is_none() && b.get("thinking").is_none());
    }

    #[test]
    fn nonstream_chat_reply_becomes_responses_output() {
        let r = response_from_chat(&json!({"id": "c1", "choices": [{"message": {"role": "assistant", "content": null, "tool_calls": [{"id": "call_x", "type": "function", "function": {"name": "computer", "arguments": "{\"steps\":[]}"}}]}}], "usage": {"prompt_tokens": 12, "completion_tokens": 3, "total_tokens": 15}}));
        assert_eq!(r["output"][0]["type"], "function_call");
        assert_eq!((r["output"][0]["call_id"].as_str(), r["output"][0]["name"].as_str()), (Some("call_x"), Some("computer")));
        assert_eq!((r["usage"]["input_tokens"].as_u64(), r["usage"]["output_tokens"].as_u64()), (Some(12), Some(3)));
    }

    #[tokio::test]
    async fn streamed_chat_tool_calls_drive_the_asterhand_reader() {
        let s = [
            "data: {\"id\":\"chatcmpl-1\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":null,\"tool_calls\":[{\"index\":0,\"id\":\"call_a\",\"type\":\"function\",\"function\":{\"name\":\"act\",\"arguments\":\"\"}}]},\"finish_reason\":null}]}\n\n",
            "data: {\"id\":\"chatcmpl-1\",\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"{\\\"steps\\\":[{\\\"do\\\":\\\"click\\\",\"}}]},\"finish_reason\":null}]}\n\n",
            "data: {\"id\":\"chatcmpl-1\",\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"\\\"x\\\":10,\\\"y\\\":20}]}\"}}]},\"finish_reason\":null}]}\n\n",
            "data: {\"id\":\"chatcmpl-1\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n",
            "data: {\"id\":\"chatcmpl-1\",\"choices\":[],\"usage\":{\"prompt_tokens\":100,\"completion_tokens\":20,\"total_tokens\":120}}\n\n",
            "data: [DONE]\n\n",
        ];
        let mut stream = ChatStream::from_stream(chunks(&s));
        let mut reader = Reader::default();
        let mut events = vec![];
        let mut acted = vec![];
        while let Some(v) = stream.next().await.unwrap() {
            events.push(v.clone());
            reader.feed(&v, &mut |e| acted.push(e)).unwrap();
            if v["type"] == "response.completed" {
                reader.finish(v["response"]["output"].as_array().unwrap(), &mut |e| acted.push(e)).unwrap();
            }
        }
        assert!(stream.argument_deltas() >= 2 && stream.data_events() >= 5);
        assert!(events.iter().any(|e| e["type"] == "response.output_item.added" && e["item"]["name"] == "act"));
        let completed = events.last().unwrap();
        assert_eq!(completed["type"], "response.completed");
        assert_eq!(completed["response"]["output"][0]["arguments"], "{\"steps\":[{\"do\":\"click\",\"x\":10,\"y\":20}]}");
        assert!(acted.iter().any(|e| matches!(e, ModelEv::Call { action, call, .. } if call == "call_a" && action.describe() == "click(10, 20)")), "events: {}", acted.len());
    }

    #[tokio::test]
    async fn a_gateway_that_ignores_stream_true_is_still_read() {
        let json = "{\"id\":\"c2\",\"choices\":[{\"message\":{\"role\":\"assistant\",\"content\":null,\"tool_calls\":[{\"id\":\"call_b\",\"type\":\"function\",\"function\":{\"name\":\"done\",\"arguments\":\"{}\"}}]},\"finish_reason\":\"tool_calls\"}]}";
        let mut stream = ChatStream::from_stream(chunks(&[json]));
        let mut kinds = vec![];
        while let Some(v) = stream.next().await.unwrap() {
            kinds.push(v["type"].as_str().unwrap_or("").to_string());
        }
        assert!(kinds.contains(&"response.completed".to_string()));
        assert!(kinds.contains(&"response.function_call_arguments.done".to_string()));
    }
}
