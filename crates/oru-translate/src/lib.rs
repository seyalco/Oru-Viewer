//! Host-side Bring-Your-Own-Key (BYOK) AI translator for Oru Viewer.
//!
//! API keys stay strictly inside the Rust host credential store and are never exposed to guest
//! book JavaScript or written into application logs.

use oru_format::sha256_hex;
use oru_state::StateStore;
use reqwest::{Client, Proxy};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum TranslateError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("state error: {0}")]
    State(#[from] oru_state::StateError),

    #[error("missing API key for provider '{0}' — configure it in Settings")]
    MissingApiKey(String),

    #[error("provider returned error status {status}: {body}")]
    ProviderError { status: u16, body: String },

    #[error("unexpected response payload from provider: {0}")]
    InvalidPayload(String),
}

pub type Result<T> = std::result::Result<T, TranslateError>;

/// Abstract host secret storage (OS keyring on desktop/mobile, in-memory or file-protected fallback).
pub trait SecretStore: Send + Sync {
    fn get_secret(&self, key: &str) -> Option<String>;
    fn set_secret(&self, key: &str, value: &str);
    fn delete_secret(&self, key: &str);
}

#[derive(Default)]
pub struct MemorySecretStore {
    inner: RwLock<HashMap<String, String>>,
}

impl SecretStore for MemorySecretStore {
    fn get_secret(&self, key: &str) -> Option<String> {
        self.inner.read().ok()?.get(key).cloned()
    }
    fn set_secret(&self, key: &str, value: &str) {
        if let Ok(mut guard) = self.inner.write() {
            guard.insert(key.to_string(), value.to_string());
        }
    }
    fn delete_secret(&self, key: &str) {
        if let Ok(mut guard) = self.inner.write() {
            guard.remove(key);
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslateRequest {
    pub book_id: String,
    pub text: String,
    pub target_lang: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TranslateResponse {
    pub translated_text: String,
    pub target_lang: String,
    pub dir: String,
    pub model: String,
    pub from_cache: bool,
}

pub fn direction_for_language(lang: &str) -> &'static str {
    let lower = lang.trim().to_ascii_lowercase();
    if matches!(
        lower.as_str(),
        "fa" | "persian" | "farsi" | "ar" | "arabic" | "he" | "hebrew" | "ur" | "urdu"
    ) || lower.contains("فارسی")
        || lower.contains("عربی")
    {
        "rtl"
    } else {
        "ltr"
    }
}

/// Translates `req.text` using the user's configured BYOK model/provider, checking sidecar cache
/// first when `settings.ai_cache_translations` is enabled.
pub async fn translate_passage(
    req: &TranslateRequest,
    store: &mut StateStore,
    secrets: &Arc<dyn SecretStore>,
) -> Result<TranslateResponse> {
    let settings = store.settings().clone();
    let target_lang = req
        .target_lang
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| settings.ai_target_lang.clone());
    let dir = direction_for_language(&target_lang).to_string();

    let cache_key = sha256_hex(
        format!(
            "{}|{}|{}|{}",
            settings.ai_provider, settings.ai_model, target_lang, req.text
        )
        .as_bytes(),
    );

    if settings.ai_cache_translations {
        if let Some(cached) = store.get_cached_translation(&req.book_id, &cache_key) {
            return Ok(TranslateResponse {
                translated_text: cached.to_string(),
                target_lang,
                dir,
                model: settings.ai_model,
                from_cache: true,
            });
        }
    }

    let is_local_ollama = settings.ai_base_url.contains("127.0.0.1")
        || settings.ai_base_url.contains("localhost");
    let api_key = secrets
        .get_secret(&format!("ai_key:{}", settings.ai_provider))
        .or_else(|| secrets.get_secret("ai_key:default"))
        .or_else(|| std::env::var("ORU_AI_API_KEY").ok());

    if api_key.is_none() && !is_local_ollama {
        return Err(TranslateError::MissingApiKey(settings.ai_provider));
    }

    let mut builder = Client::builder().user_agent(concat!("Oru-Viewer/", env!("CARGO_PKG_VERSION")));
    if let Some(proxy) = settings.proxy_url.as_deref().filter(|p| !p.trim().is_empty()) {
        builder = builder.proxy(Proxy::all(proxy.trim())?);
    }
    let client = builder.build()?;

    let system_prompt = format!(
        "You are an accurate educational book translator. Translate the user's passage naturally into {target_lang}. Preserve inline code identifiers, LaTeX math expressions, and technical terms accurately. Output ONLY the translated text."
    );

    let translated = match settings.ai_provider.as_str() {
        "gemini" => {
            let key = api_key.unwrap_or_default();
            let base = settings.ai_base_url.trim_end_matches('/');
            let url = format!(
                "{base}/v1beta/models/{}:generateContent?key={key}",
                settings.ai_model
            );
            let resp = client
                .post(url)
                .json(&json!({
                    "systemInstruction": { "parts": [{ "text": system_prompt }] },
                    "contents": [{ "parts": [{ "text": req.text }] }]
                }))
                .send()
                .await?;
            let status = resp.status().as_u16();
            let body: serde_json::Value = resp.json().await?;
            if status >= 400 {
                return Err(TranslateError::ProviderError {
                    status,
                    body: body.to_string(),
                });
            }
            body["candidates"][0]["content"]["parts"][0]["text"]
                .as_str()
                .ok_or_else(|| TranslateError::InvalidPayload("missing candidates[0].content.parts[0].text".into()))?
                .trim()
                .to_string()
        }
        "anthropic" => {
            let key = api_key.unwrap_or_default();
            let base = settings.ai_base_url.trim_end_matches('/');
            let url = format!("{base}/v1/messages");
            let resp = client
                .post(url)
                .header("x-api-key", key)
                .header("anthropic-version", "2023-06-01")
                .json(&json!({
                    "model": settings.ai_model,
                    "max_tokens": 2048,
                    "system": system_prompt,
                    "messages": [{ "role": "user", "content": req.text }]
                }))
                .send()
                .await?;
            let status = resp.status().as_u16();
            let body: serde_json::Value = resp.json().await?;
            if status >= 400 {
                return Err(TranslateError::ProviderError {
                    status,
                    body: body.to_string(),
                });
            }
            body["content"][0]["text"]
                .as_str()
                .ok_or_else(|| TranslateError::InvalidPayload("missing content[0].text".into()))?
                .trim()
                .to_string()
        }
        _ => {
            // OpenAI-compatible (OpenAI, OpenRouter, Ollama /v1, vLLM, LM Studio)
            let base = settings.ai_base_url.trim_end_matches('/');
            let url = format!("{base}/chat/completions");
            let mut post = client.post(url).json(&json!({
                "model": settings.ai_model,
                "messages": [
                    { "role": "system", "content": system_prompt },
                    { "role": "user", "content": req.text }
                ]
            }));
            if let Some(key) = api_key {
                post = post.bearer_auth(key);
            }
            let resp = post.send().await?;
            let status = resp.status().as_u16();
            let body: serde_json::Value = resp.json().await?;
            if status >= 400 {
                return Err(TranslateError::ProviderError {
                    status,
                    body: body.to_string(),
                });
            }
            body["choices"][0]["message"]["content"]
                .as_str()
                .ok_or_else(|| TranslateError::InvalidPayload("missing choices[0].message.content".into()))?
                .trim()
                .to_string()
        }
    };

    if settings.ai_cache_translations {
        store.put_cached_translation(&req.book_id, cache_key, translated.clone())?;
    }

    Ok(TranslateResponse {
        translated_text: translated,
        target_lang,
        dir,
        model: settings.ai_model,
        from_cache: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_rtl_and_ltr_target_languages() {
        assert_eq!(direction_for_language("Persian"), "rtl");
        assert_eq!(direction_for_language("fa"), "rtl");
        assert_eq!(direction_for_language("فارسی"), "rtl");
        assert_eq!(direction_for_language("English"), "ltr");
    }
}
