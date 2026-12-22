//! Talking to the AI. Two protocols cover nearly every provider: Anthropic's
//! Messages API (Claude) and the OpenAI Chat Completions API, which DeepSeek,
//! Gemini, Qwen, Kimi, GLM, OpenRouter, Ollama and most others also offer.
//! The user brings their own key; it goes only to the provider they chose.

use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde::Serialize;
use serde_json::{json, Value};

use crate::config::Settings;
use crate::usage::{Meter, Tally};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Protocol {
    Anthropic,
    OpenAi,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Preset {
    pub id: &'static str,
    pub name: &'static str,
    pub protocol: Protocol,
    pub base_url: &'static str,
    pub model: &'static str,
    /// Where to get a key; "" if there is no such page.
    pub key_url: &'static str,
    pub needs_key: bool,
    pub note: &'static str,
}

pub const PRESETS: &[Preset] = &[
    Preset {
        id: "anthropic",
        name: "Claude（Anthropic）",
        protocol: Protocol::Anthropic,
        base_url: "https://api.anthropic.com",
        model: "claude-haiku-5-5",
        key_url: "https://platform.claude.com/settings/keys",
        needs_key: true,
        note: "默认。Haiku 5.5 又快又便宜，翻译聊天够用；想要更好可以改成 claude-sonnet-5-5。",
    },
    Preset {
        id: "openai",
        name: "OpenAI",
        protocol: Protocol::OpenAi,
        base_url: "https://api.openai.com/v1",
        model: "gpt-5-mini",
        key_url: "https://platform.openai.com/api-keys",
        needs_key: true,
        note: "",
    },
    Preset {
        id: "deepseek",
        name: "DeepSeek",
        protocol: Protocol::OpenAi,
        base_url: "https://api.deepseek.com/v1",
        model: "deepseek-chat",
        key_url: "https://platform.deepseek.com/api_keys",
        needs_key: true,
        note: "",
    },
    Preset {
        id: "gemini",
        name: "Google Gemini",
        protocol: Protocol::OpenAi,
        base_url: "https://generativelanguage.googleapis.com/v1beta/openai",
        model: "gemini-2.5-flash",
        key_url: "https://aistudio.google.com/apikey",
        needs_key: true,
        note: "",
    },
    Preset {
        id: "qwen",
        name: "通义千问（阿里云百炼）",
        protocol: Protocol::OpenAi,
        base_url: "https://dashscope.aliyuncs.com/compatible-mode/v1",
        model: "qwen-plus",
        key_url: "https://bailian.console.aliyun.com/",
        needs_key: true,
        note: "国际站账号把地址改成 https://dashscope-intl.aliyuncs.com/compatible-mode/v1。",
    },
    Preset {
        id: "moonshot",
        name: "Kimi（月之暗面）",
        protocol: Protocol::OpenAi,
        base_url: "https://api.moonshot.cn/v1",
        model: "moonshot-v1-8k",
        key_url: "https://platform.moonshot.cn/console/api-keys",
        needs_key: true,
        note: "",
    },
    Preset {
        id: "zhipu",
        name: "智谱 GLM",
        protocol: Protocol::OpenAi,
        base_url: "https://open.bigmodel.cn/api/paas/v4",
        model: "glm-4-flash",
        key_url: "https://open.bigmodel.cn/usercenter/apikeys",
        needs_key: true,
        note: "",
    },
    Preset {
        id: "openrouter",
        name: "OpenRouter",
        protocol: Protocol::OpenAi,
        base_url: "https://openrouter.ai/api/v1",
        model: "",
        key_url: "https://openrouter.ai/settings/keys",
        needs_key: true,
        note: "模型名在 openrouter.ai/models 查，格式像 厂商/模型。",
    },
    Preset {
        id: "ollama",
        name: "Ollama（本机模型）",
        protocol: Protocol::OpenAi,
        base_url: "http://localhost:11434/v1",
        model: "qwen2.5:7b",
        key_url: "",
        needs_key: false,
        note: "不用 key，也不联网。先在终端运行 ollama pull 模型名。小模型翻译质量差一些。",
    },
    Preset {
        id: "custom",
        name: "其他（OpenAI 兼容接口）",
        protocol: Protocol::OpenAi,
        base_url: "",
        model: "",
        key_url: "",
        needs_key: false,
        note: "填服务商文档里的 OpenAI 兼容地址（一般以 /v1 结尾）和模型名。LM Studio 是 http://localhost:1234/v1。",
    },
];

pub fn preset(id: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.id == id)
}

#[derive(Debug, Clone, PartialEq)]
pub enum AiError {
    /// Something to fix in the settings, with what to do.
    Setup(String),
    NoKey,
    Auth,
    Billing,
    Permission,
    NotFound(String),
    RateLimited,
    Overloaded,
    Server(u16),
    Network(String),
    Timeout,
    Refused,
    Truncated,
    BadRequest(String),
    BadResponse(String),
    /// The model takes no pictures (see `takes_pictures`).
    NoPictures,
}

impl AiError {
    fn retryable(&self) -> bool {
        matches!(
            self,
            AiError::RateLimited | AiError::Overloaded | AiError::Server(_) | AiError::Network(_) | AiError::Timeout
        )
    }
}

impl fmt::Display for AiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AiError::Setup(what) => write!(f, "{what}"),
            AiError::NoKey => write!(f, "还没填 API key：打开设置 → AI 服务商，填入 key。"),
            AiError::Auth => write!(f, "API key 不对或已失效（401）。请在设置里重新填。"),
            AiError::Billing => write!(f, "账户余额不足或没开通付费（402）。"),
            AiError::Permission => write!(f, "这个 key 没有权限用这个模型（403）。"),
            AiError::NotFound(model) => {
                write!(f, "找不到模型「{model}」，或者接口地址不对（404）。请检查设置里的模型名和地址。")
            }
            AiError::RateLimited => write!(f, "请求太频繁，被服务商限流了（429），稍后再试。"),
            AiError::Overloaded => write!(f, "服务商暂时过载（529），稍后再试。"),
            AiError::Server(code) => write!(f, "服务商出错（{code}），稍后再试。"),
            AiError::Network(why) => write!(f, "连不上服务商：{why}。请检查网络或代理。"),
            AiError::Timeout => write!(f, "服务商太久没回应，超时了。"),
            AiError::Refused => write!(f, "AI 拒绝处理这段话（安全审查），换个说法试试。"),
            AiError::Truncated => write!(f, "AI 的回答太长被截断了。"),
            AiError::BadRequest(why) => write!(f, "请求被服务商拒绝（400）：{why}"),
            AiError::BadResponse(why) => write!(f, "服务商返回的内容看不懂：{why}"),
            AiError::NoPictures => write!(f, "这个模型看不了图片。"),
        }
    }
}

/// Where requests go, with the key.
#[derive(Clone)]
pub struct Endpoint {
    pub protocol: Protocol,
    pub base_url: String,
    pub model: String,
    pub api_key: Option<String>,
    /// Counts the tokens used.
    pub meter: Option<Arc<Meter>>,
}

impl fmt::Debug for Endpoint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Never print the key.
        f.debug_struct("Endpoint")
            .field("protocol", &self.protocol)
            .field("base_url", &self.base_url)
            .field("model", &self.model)
            .field("api_key", &self.api_key.as_ref().map(|_| "***"))
            .finish()
    }
}

impl Endpoint {
    /// The chosen provider, with its key (from secrets::get).
    pub fn from_settings(settings: &Settings, api_key: Option<String>) -> Result<Endpoint, AiError> {
        let id = settings.provider.as_str();
        let preset = preset(id).ok_or_else(|| AiError::Setup("请在设置里选一个 AI 服务商。".into()))?;
        let chosen = settings.provider_settings(id);
        if chosen.base_url.is_empty() {
            return Err(AiError::Setup("请在设置里填接口地址。".into()));
        }
        if !(chosen.base_url.starts_with("https://") || chosen.base_url.starts_with("http://")) {
            return Err(AiError::Setup("接口地址要以 https:// 开头。".into()));
        }
        if chosen.model.is_empty() {
            return Err(AiError::Setup("请在设置里填模型名。".into()));
        }
        if preset.needs_key && api_key.is_none() {
            return Err(AiError::NoKey);
        }
        Ok(Endpoint {
            protocol: preset.protocol,
            base_url: chosen.base_url,
            model: chosen.model,
            api_key,
            meter: None,
        })
    }

    fn url(&self) -> String {
        let base = self.base_url.trim_end_matches('/');
        match self.protocol {
            Protocol::Anthropic if base.ends_with("/v1/messages") => base.to_string(),
            Protocol::Anthropic if base.ends_with("/v1") => format!("{base}/messages"),
            Protocol::Anthropic => format!("{base}/v1/messages"),
            Protocol::OpenAi if base.ends_with("/chat/completions") => base.to_string(),
            Protocol::OpenAi => format!("{base}/chat/completions"),
        }
    }

    /// What is learned about a model is kept by its address and name.
    fn learned_key(&self) -> String {
        format!("{}\n{}", self.url(), self.model)
    }

    /// The error text with the key taken out, in case a server repeats it.
    fn scrub(&self, text: &str) -> String {
        let mut text: String = text.chars().take(300).collect();
        if let Some(key) = &self.api_key {
            if key.len() >= 8 {
                text = text.replace(key.as_str(), "***");
            }
        }
        text
    }
}

/// One question to the AI, answered with JSON.
#[derive(Clone, Copy)]
pub struct Ask<'a> {
    pub system: &'a str,
    pub user: &'a str,
    /// The answer's JSON schema. Anthropic enforces it; for other providers
    /// the system prompt must describe the same shape.
    pub schema: &'a Value,
    pub max_tokens: u32,
    /// A JPEG in base64, shown before the user's text.
    pub picture: Option<&'a str>,
}

pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(60))
        .user_agent(concat!("WildLinguist/", env!("CARGO_PKG_VERSION")))
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

/// Whether the model may be sent pictures: as far as is known, that is, until
/// it has refused one.
pub fn takes_pictures(endpoint: &Endpoint) -> bool {
    learned().lock().unwrap().get(&endpoint.learned_key()).is_none_or(|o| o.pictures)
}

/// Asks, retrying twice when the provider is busy or the network hiccups.
/// A picture the model does not take is not left out silently: the error is
/// NoPictures, and what to ask instead is the caller's to say.
pub async fn ask_json(client: &reqwest::Client, endpoint: &Endpoint, ask: &Ask<'_>) -> Result<Value, AiError> {
    let key = endpoint.learned_key();
    let mut options = learned().lock().unwrap().get(&key).copied().unwrap_or(Options::FIRST);
    if ask.picture.is_some() && !options.pictures {
        return Err(AiError::NoPictures);
    }
    let mut attempt = 0;
    loop {
        let result = send(client, endpoint, ask, options).await;
        match result {
            Ok(text) => {
                // Another request may have found out about pictures meanwhile.
                let mut learned = learned().lock().unwrap();
                let pictures = learned.get(&key).is_none_or(|o| o.pictures);
                learned.insert(key, Options { pictures, ..options });
                return extract_json(&text).map_err(AiError::BadResponse);
            }
            Err(Failure { error: AiError::NoPictures, .. }) => {
                learned().lock().unwrap().insert(key, Options { pictures: false, ..options });
                return Err(AiError::NoPictures);
            }
            Err(Failure { error: AiError::BadRequest(why), .. }) => match options.without_rejected(endpoint.protocol, &why) {
                Some(fewer) => options = fewer,
                None => return Err(AiError::BadRequest(why)),
            },
            Err(Failure { error, retry_after }) => {
                if !error.retryable() || attempt >= 2 {
                    return Err(error);
                }
                attempt += 1;
                let wait = retry_after
                    .filter(|s| *s <= 10.0)
                    .unwrap_or(if attempt == 1 { 1.0 } else { 3.0 });
                tokio::time::sleep(Duration::from_secs_f64(wait)).await;
            }
        }
    }
}

/// How much a model that reasons is asked to think, least first. Reasoning
/// models think at length unless told (gpt-5-mini at "medium", Gemini 2.5
/// Flash on its own), which keeps a chat line waiting for seconds; translating
/// it needs next to none. Not every model takes every value, and models that
/// do not reason may refuse the field.
const REASONING: [&str; 3] = ["none", "minimal", "low"];

/// The optional parts of a request. A model that refuses one (with a 400) is
/// asked again without it, and what it took is remembered, so that later
/// requests do not pay for the refusals again.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Options {
    /// Anthropic: output_config.effort "low".
    effort: bool,
    /// Anthropic: structured output (older models take neither).
    format: bool,
    /// OpenAI protocol: which of REASONING to send; past its end, none.
    reasoning: usize,
    /// It has not refused a picture.
    pictures: bool,
}

impl Options {
    const FIRST: Options = Options { effort: true, format: true, reasoning: 0, pictures: true };

    /// What to ask with instead, after a 400 that may be about an optional
    /// part; None when it is about something else.
    fn without_rejected(self, protocol: Protocol, why: &str) -> Option<Options> {
        let lower = why.to_lowercase();
        match protocol {
            Protocol::Anthropic if self.effort && lower.contains("effort") => Some(Options { effort: false, ..self }),
            Protocol::Anthropic
                if self.format && (lower.contains("format") || lower.contains("output_config") || lower.contains("schema")) =>
            {
                Some(Options { format: false, ..self })
            }
            Protocol::Anthropic => None,
            Protocol::OpenAi if self.reasoning < REASONING.len() => {
                // A refused value: try the next. The field itself refused, or
                // a 400 that does not say: ask without it (if that fails too,
                // the 400 was about something else, and is the answer).
                let field = ["parameter", "unrecognized", "unknown", "extra", "not permitted"].iter().any(|w| lower.contains(w));
                let value = ["reasoning", "effort", "thinking"].iter().any(|w| lower.contains(w));
                let next = if value && !field { self.reasoning + 1 } else { REASONING.len() };
                Some(Options { reasoning: next, ..self })
            }
            Protocol::OpenAi => None,
        }
    }
}

/// What each model (by address and name) took, for as long as the app runs.
fn learned() -> &'static Mutex<HashMap<String, Options>> {
    static LEARNED: OnceLock<Mutex<HashMap<String, Options>>> = OnceLock::new();
    LEARNED.get_or_init(Default::default)
}

struct Failure {
    error: AiError,
    retry_after: Option<f64>,
}

impl From<AiError> for Failure {
    fn from(error: AiError) -> Self {
        Failure { error, retry_after: None }
    }
}

fn anthropic_body(endpoint: &Endpoint, ask: &Ask<'_>, options: Options) -> Value {
    let mut body = json!({
        "model": endpoint.model,
        "max_tokens": ask.max_tokens,
        // The system prompt is the same every time: cache it.
        "system": [{ "type": "text", "text": ask.system, "cache_control": { "type": "ephemeral" } }],
        "messages": [{ "role": "user", "content": match ask.picture {
            Some(picture) => json!([
                { "type": "image", "source": { "type": "base64", "media_type": "image/jpeg", "data": picture } },
                { "type": "text", "text": ask.user },
            ]),
            None => json!(ask.user),
        } }],
    });
    let mut output = serde_json::Map::new();
    if options.effort {
        output.insert("effort".into(), json!("low"));
    }
    if options.format {
        output.insert("format".into(), json!({ "type": "json_schema", "schema": ask.schema }));
    }
    if !output.is_empty() {
        body["output_config"] = Value::Object(output);
    }
    body
}

fn openai_body(endpoint: &Endpoint, ask: &Ask<'_>, options: Options) -> Value {
    // No max_tokens, temperature or response_format: reasoning models and
    // some providers reject them, and the prompt asks for JSON anyway.
    let mut body = json!({
        "model": endpoint.model,
        "messages": [
            { "role": "system", "content": ask.system },
            { "role": "user", "content": match ask.picture {
                Some(picture) => json!([
                    { "type": "image_url", "image_url": { "url": format!("data:image/jpeg;base64,{picture}") } },
                    { "type": "text", "text": ask.user },
                ]),
                None => json!(ask.user),
            } },
        ],
    });
    if let Some(level) = REASONING.get(options.reasoning) {
        body["reasoning_effort"] = json!(level);
    }
    body
}

async fn send(
    client: &reqwest::Client,
    endpoint: &Endpoint,
    ask: &Ask<'_>,
    options: Options,
) -> Result<String, Failure> {
    let mut request = client.post(endpoint.url()).header("content-type", "application/json");
    let body = match endpoint.protocol {
        Protocol::Anthropic => {
            request = request.header("anthropic-version", "2026-10-21");
            if let Some(key) = &endpoint.api_key {
                request = request.header("x-api-key", key);
            }
            anthropic_body(endpoint, ask, options)
        }
        Protocol::OpenAi => {
            if let Some(key) = &endpoint.api_key {
                request = request.bearer_auth(key);
            }
            openai_body(endpoint, ask, options)
        }
    };
    let response = request.json(&body).send().await.map_err(|e| Failure::from(network_error(&e)))?;
    let status = response.status().as_u16();
    let retry_after = response
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.trim().parse::<f64>().ok());
    let text = response.text().await.map_err(|e| Failure::from(network_error(&e)))?;
    if !(200..300).contains(&status) {
        let message = error_message(&text);
        if ask.picture.is_some() && refuses_pictures(status, &message) {
            return Err(AiError::NoPictures.into());
        }
        let error = status_error(status, &endpoint.scrub(&message), &endpoint.model);
        return Err(Failure { error, retry_after });
    }
    let value: Value = serde_json::from_str(&text).map_err(|_| Failure::from(AiError::BadResponse(endpoint.scrub(&text))))?;
    if let (Some(meter), Some(tally)) = (&endpoint.meter, Tally::of(endpoint.protocol, &endpoint.model, &value)) {
        meter.add(&tally);
    }
    match endpoint.protocol {
        Protocol::Anthropic => anthropic_text(&value),
        Protocol::OpenAi => openai_text(&value),
    }
    .map_err(Failure::from)
}

/// Whether an error is about the picture in the request. Services word it
/// each their own way, and not all with a 400: "unknown variant `image_url`,
/// expected `text`" (DeepSeek), 404 "No endpoints found that support image
/// input" (OpenRouter), 500 "image input is not supported" (llama.cpp).
fn refuses_pictures(status: u16, message: &str) -> bool {
    let lower = message.to_lowercase();
    matches!(status, 400 | 404 | 415 | 422 | 500 | 501)
        && ["image", "vision", "multimodal", "multi-modal", "图片", "图像"].iter().any(|w| lower.contains(w))
}

fn network_error(error: &reqwest::Error) -> AiError {
    if error.is_timeout() {
        return AiError::Timeout;
    }
    let mut why = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(inner) = source {
        why = inner.to_string();
        source = inner.source();
    }
    AiError::Network(why.chars().take(200).collect())
}

/// The message in an error body: {"error":{"message":…}} (both protocols),
/// {"message":…}, or the text itself.
fn error_message(text: &str) -> String {
    if let Ok(value) = serde_json::from_str::<Value>(text) {
        let found = value
            .pointer("/error/message")
            .or_else(|| value.get("message"))
            .or_else(|| value.get("error"))
            .and_then(Value::as_str);
        if let Some(message) = found {
            return message.to_string();
        }
        if let Some(code) = value.pointer("/error/code").and_then(Value::as_str) {
            return code.to_string();
        }
    }
    text.trim().to_string()
}

fn status_error(status: u16, message: &str, model: &str) -> AiError {
    let lower = message.to_lowercase();
    match status {
        400 if lower.contains("credit balance") || lower.contains("billing") => AiError::Billing,
        400 => AiError::BadRequest(message.to_string()),
        401 => AiError::Auth,
        402 => AiError::Billing,
        403 => AiError::Permission,
        404 => AiError::NotFound(model.to_string()),
        408 | 504 => AiError::Timeout,
        // OpenAI says "insufficient_quota" with a 429.
        429 if lower.contains("quota") || lower.contains("billing") => AiError::Billing,
        429 => AiError::RateLimited,
        529 => AiError::Overloaded,
        500..=599 => AiError::Server(status),
        _ => AiError::BadRequest(format!("{status} {message}")),
    }
}

fn anthropic_text(value: &Value) -> Result<String, AiError> {
    let stop = value.get("stop_reason").and_then(Value::as_str).unwrap_or("");
    if stop == "refusal" {
        return Err(AiError::Refused);
    }
    // Read blocks by type: the answer can come after thinking blocks.
    let text: String = value
        .get("content")
        .and_then(Value::as_array)
        .map(|blocks| {
            blocks
                .iter()
                .filter(|b| b.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|b| b.get("text").and_then(Value::as_str))
                .collect()
        })
        .unwrap_or_default();
    if stop == "max_tokens" {
        return Err(AiError::Truncated);
    }
    if text.trim().is_empty() {
        return Err(AiError::BadResponse("回答是空的".into()));
    }
    Ok(text)
}

fn openai_text(value: &Value) -> Result<String, AiError> {
    let choice = value
        .pointer("/choices/0")
        .ok_or_else(|| AiError::BadResponse("没有 choices".into()))?;
    let finish = choice.get("finish_reason").and_then(Value::as_str).unwrap_or("");
    if finish == "content_filter" || choice.pointer("/message/refusal").is_some_and(|r| r.is_string()) {
        return Err(AiError::Refused);
    }
    let content = choice.pointer("/message/content");
    let text = match content {
        Some(Value::String(s)) => s.clone(),
        // Some providers send a list of parts.
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|p| p.get("text").and_then(Value::as_str))
            .collect(),
        _ => String::new(),
    };
    if finish == "length" && extract_json(&text).is_err() {
        return Err(AiError::Truncated);
    }
    if text.trim().is_empty() {
        return Err(AiError::BadResponse("回答是空的".into()));
    }
    Ok(text)
}

/// The JSON object in an answer, which may be wrapped in a code block or
/// follow a model's <think>…</think>.
pub fn extract_json(text: &str) -> Result<Value, String> {
    let mut text = text.trim();
    if let Some(end) = text.find("</think>") {
        text = text[end + "</think>".len()..].trim();
    }
    if let Ok(value) = serde_json::from_str::<Value>(text) {
        if value.is_object() {
            return Ok(value);
        }
    }
    let (Some(start), Some(end)) = (text.find('{'), text.rfind('}')) else {
        return Err(short(text));
    };
    if end <= start {
        return Err(short(text));
    }
    serde_json::from_str::<Value>(&text[start..=end])
        .ok()
        .filter(Value::is_object)
        .ok_or_else(|| short(text))
}

fn short(text: &str) -> String {
    let cut: String = text.chars().take(120).collect();
    if cut.len() < text.len() {
        format!("{cut}…")
    } else {
        cut
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn endpoint(protocol: Protocol, base: &str) -> Endpoint {
        Endpoint { protocol, base_url: base.into(), model: "m".into(), api_key: Some("sk-secret-12345678".into()), meter: None }
    }

    #[test]
    fn urls() {
        assert_eq!(endpoint(Protocol::Anthropic, "https://api.anthropic.com").url(), "https://api.anthropic.com/v1/messages");
        assert_eq!(endpoint(Protocol::Anthropic, "https://proxy.example/v1/").url(), "https://proxy.example/v1/messages");
        assert_eq!(endpoint(Protocol::OpenAi, "https://api.deepseek.com/v1").url(), "https://api.deepseek.com/v1/chat/completions");
        assert_eq!(
            endpoint(Protocol::OpenAi, "https://x.example/v1/chat/completions").url(),
            "https://x.example/v1/chat/completions"
        );
    }

    #[test]
    fn debug_hides_key() {
        let printed = format!("{:?}", endpoint(Protocol::OpenAi, "https://x"));
        assert!(!printed.contains("sk-secret"));
    }

    #[test]
    fn scrub_removes_key() {
        let e = endpoint(Protocol::OpenAi, "https://x");
        assert_eq!(e.scrub("bad key sk-secret-12345678 given"), "bad key *** given");
    }

    #[test]
    fn anthropic_request_shape() {
        let schema = json!({"type": "object"});
        let ask = Ask { system: "sys", user: "hi", schema: &schema, max_tokens: 100, picture: None };
        let body = anthropic_body(&endpoint(Protocol::Anthropic, "https://x"), &ask, Options::FIRST);
        assert_eq!(body["system"][0]["cache_control"]["type"], "ephemeral");
        assert_eq!(body["output_config"]["effort"], "low");
        assert_eq!(body["output_config"]["format"]["type"], "json_schema");
        assert!(body.get("temperature").is_none());
        let plain = anthropic_body(&endpoint(Protocol::Anthropic, "https://x"), &ask, Options { effort: false, format: false, ..Options::FIRST });
        assert!(plain.get("output_config").is_none());
    }

    #[test]
    fn reasoning_models_are_asked_to_think_little() {
        let schema = json!({"type": "object"});
        let ask = Ask { system: "sys", user: "hi", schema: &schema, max_tokens: 100, picture: None };
        let openai = endpoint(Protocol::OpenAi, "https://x");
        assert_eq!(openai_body(&openai, &ask, Options::FIRST)["reasoning_effort"], "none");
        let after = |options: Options, why: &str| options.without_rejected(Protocol::OpenAi, why);

        // gpt-5-mini takes "minimal" but not "none".
        let why = "Unsupported value: 'reasoning_effort' does not support 'none' with this model. Supported values are: 'minimal', 'low', 'medium', and 'high'.";
        let second = after(Options::FIRST, why).unwrap();
        assert_eq!(openai_body(&openai, &ask, second)["reasoning_effort"], "minimal");
        // A model that does not reason.
        let why = "Unsupported parameter: 'reasoning_effort' is not supported with this model.";
        let without = after(second, why).unwrap();
        assert!(openai_body(&openai, &ask, without).get("reasoning_effort").is_none());
        // A 400 that does not say why: once without the field, then it is the answer.
        let without = after(Options::FIRST, "invalid request").unwrap();
        assert_eq!(without.reasoning, REASONING.len());
        assert_eq!(after(without, "invalid request"), None);

        let anthropic = |options: Options, why: &str| options.without_rejected(Protocol::Anthropic, why);
        assert_eq!(anthropic(Options::FIRST, "effort: unknown field").map(|o| o.effort), Some(false));
        let plain = Options { effort: false, ..Options::FIRST };
        assert_eq!(anthropic(plain, "output_config.format is not supported").map(|o| o.format), Some(false));
        assert_eq!(anthropic(plain, "messages: too long"), None);
    }

    #[test]
    fn pictures_go_before_the_text() {
        let schema = json!({"type": "object"});
        let ask = Ask { system: "sys", user: "hi", schema: &schema, max_tokens: 100, picture: Some("aGk=") };
        let body = anthropic_body(&endpoint(Protocol::Anthropic, "https://x"), &ask, Options::FIRST);
        let content = &body["messages"][0]["content"];
        assert_eq!(content[0]["source"], json!({"type": "base64", "media_type": "image/jpeg", "data": "aGk="}));
        assert_eq!(content[1]["text"], "hi");
        let body = openai_body(&endpoint(Protocol::OpenAi, "https://x"), &ask, Options::FIRST);
        let content = &body["messages"][1]["content"];
        assert_eq!(content[0]["image_url"]["url"], "data:image/jpeg;base64,aGk=");
        assert_eq!(content[1], json!({"type": "text", "text": "hi"}));

        assert!(refuses_pictures(404, "No endpoints found that support image input"));
        assert!(refuses_pictures(500, "image input is not supported"));
        assert!(!refuses_pictures(429, "too many image requests") && !refuses_pictures(400, "bad model"));
    }

    #[test]
    fn anthropic_answers() {
        let ok = json!({"stop_reason": "end_turn", "content": [
            {"type": "thinking", "thinking": "", "signature": "x"},
            {"type": "text", "text": "{\"a\":1}"}
        ]});
        assert_eq!(anthropic_text(&ok).unwrap(), "{\"a\":1}");
        assert_eq!(anthropic_text(&json!({"stop_reason": "refusal", "content": []})), Err(AiError::Refused));
        assert_eq!(
            anthropic_text(&json!({"stop_reason": "max_tokens", "content": [{"type": "thinking"}]})),
            Err(AiError::Truncated)
        );
    }

    #[test]
    fn openai_answers() {
        let ok = json!({"choices": [{"finish_reason": "stop", "message": {"content": "```json\n{\"a\":1}\n```"}}]});
        assert_eq!(extract_json(&openai_text(&ok).unwrap()).unwrap(), json!({"a": 1}));
        let refused = json!({"choices": [{"finish_reason": "stop", "message": {"content": null, "refusal": "no"}}]});
        assert_eq!(openai_text(&refused), Err(AiError::Refused));
    }

    #[test]
    fn errors() {
        assert_eq!(status_error(401, "", "m"), AiError::Auth);
        assert_eq!(status_error(429, "You exceeded your current quota", "m"), AiError::Billing);
        assert_eq!(status_error(429, "slow down", "m"), AiError::RateLimited);
        assert_eq!(status_error(529, "", "m"), AiError::Overloaded);
        assert_eq!(status_error(404, "", "gpt-x"), AiError::NotFound("gpt-x".into()));
        assert_eq!(error_message(r#"{"type":"error","error":{"type":"x","message":"bad model"}}"#), "bad model");
    }

    #[test]
    fn json_in_answers() {
        assert_eq!(extract_json("<think>hm {</think>\n{\"a\": 2}").unwrap(), json!({"a": 2}));
        assert_eq!(extract_json("Sure! {\"a\": 3} done").unwrap(), json!({"a": 3}));
        assert!(extract_json("no json").is_err());
    }

    #[test]
    fn presets_are_complete() {
        for p in PRESETS {
            if p.id != "custom" {
                assert!(p.base_url.starts_with("http"), "{}", p.id);
            }
        }
        assert_eq!(preset("anthropic").unwrap().model, "claude-haiku-5-5");
    }
}

#[cfg(test)]
mod fallback_check {
    use super::*;
    use std::io::{Read, Write};

    /// A provider that takes only "minimal", answering each connection once.
    fn serve(listener: std::net::TcpListener, seen: Arc<Mutex<Vec<Option<String>>>>) {
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut data = Vec::new();
            let mut buf = [0u8; 8192];
            loop {
                let n = stream.read(&mut buf).unwrap();
                data.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&data);
                if let Some(end) = text.find("\r\n\r\n") {
                    let length: usize = text
                        .lines()
                        .find_map(|l| l.to_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse().unwrap()))
                        .unwrap_or(0);
                    if data.len() >= end + 4 + length {
                        break;
                    }
                }
            }
            let text = String::from_utf8_lossy(&data);
            let body: Value = serde_json::from_str(&text[text.find("\r\n\r\n").unwrap() + 4..]).unwrap();
            let effort = body.get("reasoning_effort").and_then(Value::as_str).map(str::to_string);
            seen.lock().unwrap().push(effort.clone());
            let (status, reply) = match effort.as_deref() {
                Some("minimal") => ("200 OK", r#"{"choices":[{"finish_reason":"stop","message":{"content":"{\"ok\":1}"}}]}"#.to_string()),
                Some(other) => (
                    "400 Bad Request",
                    format!(r#"{{"error":{{"message":"Unsupported value: 'reasoning_effort' does not support '{other}' with this model."}}}}"#),
                ),
                None => ("400 Bad Request", r#"{"error":{"message":"bad"}}"#.to_string()),
            };
            let response = format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}", reply.len());
            stream.write_all(response.as_bytes()).unwrap();
        }
    }

    #[tokio::test]
    async fn a_refused_level_is_learned() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        std::thread::spawn(move || serve(listener, log));
        let endpoint = Endpoint {
            protocol: Protocol::OpenAi,
            base_url: format!("http://127.0.0.1:{port}/v1"),
            model: "fake".into(),
            api_key: Some("k".into()),
            meter: None,
        };
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let schema = json!({"type": "object"});
        let ask = Ask { system: "s", user: "u", schema: &schema, max_tokens: 10, picture: None };
        assert_eq!(ask_json(&client, &endpoint, &ask).await.unwrap(), json!({"ok": 1}));
        assert_eq!(*seen.lock().unwrap(), [Some("none".to_string()), Some("minimal".to_string())]);
        // The next question goes straight to what worked.
        ask_json(&client, &endpoint, &ask).await.unwrap();
        assert_eq!(seen.lock().unwrap().len(), 3);
        assert_eq!(seen.lock().unwrap()[2].as_deref(), Some("minimal"));
    }

    #[tokio::test]
    async fn a_model_that_takes_no_pictures_is_remembered() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let asked = Arc::new(Mutex::new(0));
        let count = asked.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                *count.lock().unwrap() += 1;
                let mut buf = [0u8; 65536];
                let n = stream.read(&mut buf).unwrap();
                let picture = String::from_utf8_lossy(&buf[..n]).contains("image_url");
                let (status, reply) = if picture {
                    ("400 Bad Request", r#"{"error":{"message":"messages[1]: unknown variant `image_url`, expected `text`"}}"#)
                } else {
                    ("200 OK", r#"{"choices":[{"finish_reason":"stop","message":{"content":"{\"ok\":1}"}}]}"#)
                };
                let response = format!("HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{reply}", reply.len());
                stream.write_all(response.as_bytes()).unwrap();
            }
        });
        let endpoint = Endpoint {
            protocol: Protocol::OpenAi,
            base_url: format!("http://127.0.0.1:{port}/v1"),
            model: "blind".into(),
            api_key: None,
            meter: None,
        };
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let schema = json!({"type": "object"});
        let with = Ask { system: "s", user: "u", schema: &schema, max_tokens: 10, picture: Some("aGk=") };
        let without = Ask { picture: None, ..with };
        assert!(takes_pictures(&endpoint));
        assert_eq!(ask_json(&client, &endpoint, &with).await, Err(AiError::NoPictures));
        assert!(!takes_pictures(&endpoint));
        assert_eq!(ask_json(&client, &endpoint, &without).await.unwrap(), json!({"ok": 1}));
        // Still known after a request without one, and not tried again.
        assert_eq!(ask_json(&client, &endpoint, &with).await, Err(AiError::NoPictures));
        assert_eq!(*asked.lock().unwrap(), 2);
    }
}
