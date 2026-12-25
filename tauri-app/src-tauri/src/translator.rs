use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Serialize)]
struct ChatMessage<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: Vec<ChatMessage<'a>>,
    temperature: f32,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatMessageResp,
}

#[derive(Deserialize)]
struct ChatMessageResp {
    content: String,
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<ChatChoice>,
}

#[derive(Clone)]
pub struct OpenAiTranslator {
    client: Client,
    endpoint: String,
    api_key: String,
    model: String,
    is_nllb: bool,
    retries: u32,
}

impl OpenAiTranslator {
    pub fn new(endpoint: &str, api_key: &str) -> Self {
        Self::with_options(endpoint, api_key, 20_000, 2)
    }

    pub fn with_options(endpoint: &str, api_key: &str, timeout_ms: u64, retries: u32) -> Self {
        Self::with_model(endpoint, api_key, "nllb-600m-en-zh", timeout_ms, retries)
    }

    pub fn with_model(
        endpoint: &str,
        api_key: &str,
        model: &str,
        timeout_ms: u64,
        retries: u32,
    ) -> Self {
        let model_clean = if model.trim().is_empty() {
            "nllb-600m-en-zh"
        } else {
            model.trim()
        };
        let is_nllb = model_clean.to_ascii_lowercase().contains("nllb");
        let client = Client::builder()
            .timeout(Duration::from_millis(timeout_ms.max(1_000)))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            client,
            endpoint: endpoint.trim_end_matches('/').to_string(),
            api_key: api_key.to_string(),
            model: model_clean.to_string(),
            is_nllb,
            retries: retries.min(5),
        }
    }

    /// Translates one text, retrying transient backend failures (timeouts, 5xx,
    /// connection resets) with a short linear backoff.
    pub async fn translate_text(
        &self,
        text: &str,
        source_lang: &str,
        target_lang: &str,
    ) -> Result<String, String> {
        let mut last_err = String::new();
        let mut last_was_429 = false;
        crate::logging::debug(format!(
            "translate: {} chars -> {} model={} (retries={})",
            text.chars().count(),
            self.endpoint,
            self.model,
            self.retries
        ));
        for attempt in 0..=self.retries {
            if attempt > 0 {
                let step_ms = if last_was_429 { 300 } else { 150 };
                tokio::time::sleep(Duration::from_millis(step_ms * attempt as u64)).await;
            }
            match self.translate_once(text, source_lang, target_lang).await {
                Ok(t) => return Ok(t),
                Err(err) => {
                    let is_429 = err.starts_with("translation HTTP 429");
                    let retryable = !err.starts_with("translation HTTP 4") || is_429;
                    last_was_429 = is_429;
                    crate::logging::warn(format!(
                        "translate: attempt {}/{} failed: {err}",
                        attempt + 1,
                        self.retries + 1
                    ));
                    last_err = err;
                    if !retryable {
                        break;
                    }
                }
            }
        }
        Err(last_err)
    }

    async fn translate_once(
        &self,
        text: &str,
        source_lang: &str,
        target_lang: &str,
    ) -> Result<String, String> {
        let url = format!("{}/chat/completions", self.endpoint);
        let prompt = if self.is_nllb {
            String::new()
        } else {
            format!(
                "Translate the following text from {source_lang} to {target_lang}. Output ONLY the translated text without explanation.\n\n{text}"
            )
        };
        let messages = if self.is_nllb {
            vec![ChatMessage {
                role: "user",
                content: text,
            }]
        } else {
            vec![
                ChatMessage {
                    role: "system",
                    content: "You are a precise game/screen translator. Return only the translation.",
                },
                ChatMessage {
                    role: "user",
                    content: &prompt,
                },
            ]
        };
        let body = ChatRequest {
            model: &self.model,
            messages,
            temperature: if self.is_nllb { 0.0 } else { 0.1 },
        };

        let mut req = self.client.post(&url).json(&body);
        if !self.api_key.is_empty() {
            req = req.bearer_auth(&self.api_key);
        }

        let started = std::time::Instant::now();
        let resp = req.send().await.map_err(|e| {
            crate::logging::warn(format!("translate: request to {url} failed: {e}"));
            format!("translation request failed: {e}")
        })?;
        crate::logging::debug(format!(
            "translate: {} responded {} in {:.0}ms",
            url,
            resp.status(),
            started.elapsed().as_secs_f64() * 1000.0
        ));

        if !resp.status().is_success() {
            let status = resp.status();
            let err_body = resp.text().await.unwrap_or_default();
            return Err(format!("translation HTTP {status}: {err_body}"));
        }

        let parsed: ChatResponse = resp
            .json()
            .await
            .map_err(|e| format!("invalid JSON from translator: {e}"))?;

        parsed
            .choices
            .first()
            .map(|c| c.message.content.trim().to_string())
            .ok_or_else(|| "translator returned empty choices".to_string())
    }
}
