use crate::models::{
    ChatHistoryItem, ChatSession, ClientAiConfig, CodeArtifact, HighlightResponse, Message,
    PdfRequest, SsePayload,
};

#[derive(Debug, Clone, PartialEq)]
pub enum MessageSegment {
    Prose(String),
    Code {
        language: String,
        code: String,
    },
}

/// Splits Markdown text into alternating prose and fenced code block segments
/// so code blocks can be highlighted with Rust `syntect` and opened in Artifacts.
pub fn split_markdown_segments(markdown: &str) -> Vec<MessageSegment> {
    let mut segments = Vec::new();
    let mut prose_buf = String::new();
    let mut code_buf = String::new();
    let mut in_code = false;
    let mut code_lang = String::new();

    for line in markdown.lines() {
        let trimmed = line.trim_start();
        if !in_code && trimmed.starts_with("```") {
            if !prose_buf.trim().is_empty() {
                segments.push(MessageSegment::Prose(prose_buf.trim().to_string()));
            }
            prose_buf.clear();
            in_code = true;
            code_lang = trimmed.trim_start_matches('`').trim().to_string();
            if code_lang.is_empty() {
                code_lang = "text".to_string();
            }
            code_buf.clear();
        } else if in_code && trimmed.starts_with("```") {
            in_code = false;
            segments.push(MessageSegment::Code {
                language: std::mem::take(&mut code_lang),
                code: code_buf.trim_end_matches('\n').to_string(),
            });
            code_buf.clear();
        } else if in_code {
            code_buf.push_str(line);
            code_buf.push('\n');
        } else {
            prose_buf.push_str(line);
            prose_buf.push('\n');
        }
    }

    if in_code && !code_buf.is_empty() {
        segments.push(MessageSegment::Code {
            language: code_lang,
            code: code_buf.trim_end_matches('\n').to_string(),
        });
    } else if !prose_buf.trim().is_empty() {
        segments.push(MessageSegment::Prose(prose_buf.trim().to_string()));
    }

    segments
}

/// Extracts the most relevant code artifact from an assistant message (if any).
pub fn extract_primary_artifact(msg_id: &str, content: &str) -> Option<CodeArtifact> {
    let segments = split_markdown_segments(content);
    let mut best: Option<(String, String)> = None;
    for seg in segments {
        if let MessageSegment::Code { language, code } = seg {
            if CodeArtifact::supports_live_preview(&language) {
                best = Some((language, code));
                break;
            }
            if best.is_none() {
                best = Some((language, code));
            }
        }
    }

    best.map(|(language, code)| {
        let is_previewable = CodeArtifact::supports_live_preview(&language);
        let title = if is_previewable {
            format!("Live {} Preview", language.to_uppercase())
        } else {
            format!("{} Snippet", language.to_uppercase())
        };
        CodeArtifact {
            id: msg_id.to_string(),
            title,
            language,
            code,
            is_previewable,
        }
    })
}

/// Converts simple Markdown prose (headings, bold, inline code, lists, links) into clean HTML.
pub fn render_prose_html(text: &str) -> String {
    let mut html = String::new();
    let mut in_ul = false;

    for raw_line in text.lines() {
        let line = raw_line.trim_end();
        if line.is_empty() {
            if in_ul {
                html.push_str("</ul>");
                in_ul = false;
            }
            continue;
        }

        if let Some(rest) = line.strip_prefix("### ") {
            if in_ul {
                html.push_str("</ul>");
                in_ul = false;
            }
            html.push_str(&format!("<h3>{}</h3>", format_inline(rest)));
        } else if let Some(rest) = line.strip_prefix("## ") {
            if in_ul {
                html.push_str("</ul>");
                in_ul = false;
            }
            html.push_str(&format!("<h2>{}</h2>", format_inline(rest)));
        } else if let Some(rest) = line.strip_prefix("# ") {
            if in_ul {
                html.push_str("</ul>");
                in_ul = false;
            }
            html.push_str(&format!("<h1>{}</h1>", format_inline(rest)));
        } else if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            if !in_ul {
                html.push_str("<ul>");
                in_ul = true;
            }
            html.push_str(&format!("<li>{}</li>", format_inline(rest)));
        } else if let Some(rest) = line.strip_prefix("> ") {
            if in_ul {
                html.push_str("</ul>");
                in_ul = false;
            }
            html.push_str(&format!("<blockquote>{}</blockquote>", format_inline(rest)));
        } else if line == "---" || line == "***" {
            if in_ul {
                html.push_str("</ul>");
                in_ul = false;
            }
            html.push_str("<hr/>");
        } else {
            if in_ul {
                html.push_str("</ul>");
                in_ul = false;
            }
            html.push_str(&format!("<p>{}</p>", format_inline(line)));
        }
    }

    if in_ul {
        html.push_str("</ul>");
    }
    html
}

fn format_inline(input: &str) -> String {
    let escaped = input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");

    // Handle inline `code`
    let mut out = String::new();
    let parts: Vec<&str> = escaped.split('`').collect();
    for (idx, part) in parts.iter().enumerate() {
        if idx % 2 == 1 {
            out.push_str("<code>");
            out.push_str(part);
            out.push_str("</code>");
        } else {
            out.push_str(&format_bold(part));
        }
    }
    out
}

fn format_bold(input: &str) -> String {
    let mut out = String::new();
    let parts: Vec<&str> = input.split("**").collect();
    for (idx, part) in parts.iter().enumerate() {
        if idx % 2 == 1 && idx + 1 < parts.len() {
            out.push_str("<strong>");
            out.push_str(part);
            out.push_str("</strong>");
        } else if idx % 2 == 1 {
            out.push_str("**");
            out.push_str(part);
        } else {
            out.push_str(part);
        }
    }
    out
}

#[cfg(any(feature = "hydrate", feature = "csr"))]
pub mod wasm {
    use super::*;
    #[allow(unused_imports)]
    use gloo_net::http::Request;
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{
        Blob, BlobPropertyBag, Headers, HtmlAnchorElement, ReadableStreamDefaultReader,
        Request as WebRequest, RequestInit, RequestMode, Response, TextDecoder, Url,
    };

    pub fn copy_to_clipboard(text: &str) {
        if let Some(window) = web_sys::window() {
            let clipboard = window.navigator().clipboard();
            let _ = clipboard.write_text(text);
        }
    }

    pub fn load_dark_mode() -> bool {
        web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .and_then(|s| s.get_item("theme").ok().flatten())
            .map(|t| t == "dark")
            .unwrap_or(false)
    }

    pub fn save_dark_mode(dark: bool) {
        if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = storage.set_item("theme", if dark { "dark" } else { "light" });
        }
    }

    pub fn load_client_config() -> ClientAiConfig {
        web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .and_then(|s| s.get_item("rustchat_client_config").ok().flatten())
            .and_then(|raw| serde_json::from_str::<ClientAiConfig>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save_client_config(cfg: &ClientAiConfig) {
        if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            if let Ok(json) = serde_json::to_string(cfg) {
                let _ = storage.set_item("rustchat_client_config", &json);
            }
        }
    }

    pub fn load_local_chats() -> Vec<ChatSession> {
        web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .and_then(|s| s.get_item("rustchat_chats").ok().flatten())
            .and_then(|raw| serde_json::from_str::<Vec<ChatSession>>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save_local_chats(chats: &[ChatSession]) {
        if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            if let Ok(json) = serde_json::to_string(chats) {
                let _ = storage.set_item("rustchat_chats", &json);
            }
        }
    }

    pub fn load_local_messages(chat_id: &str) -> Vec<Message> {
        let key = format!("rustchat_msgs_{}", chat_id);
        web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .and_then(|s| s.get_item(&key).ok().flatten())
            .and_then(|raw| serde_json::from_str::<Vec<Message>>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save_local_messages(chat_id: &str, msgs: &[Message]) {
        let key = format!("rustchat_msgs_{}", chat_id);
        if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            if let Ok(json) = serde_json::to_string(msgs) {
                let _ = storage.set_item(&key, &json);
            }
        }
    }

    pub fn delete_local_messages(chat_id: &str) {
        let key = format!("rustchat_msgs_{}", chat_id);
        if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = storage.remove_item(&key);
        }
    }

    #[cfg(feature = "csr")]
    pub fn create_pdf_blob_url(title: &str, markdown: &str) -> Option<String> {
        let bytes = crate::pdf_wasm::generate_pdf_bytes(title, markdown);
        let array = js_sys::Uint8Array::from(bytes.as_slice());
        let parts = js_sys::Array::new();
        parts.push(&array.buffer());
        let opts = BlobPropertyBag::new();
        opts.set_type("application/pdf");
        let blob = Blob::new_with_u8_array_sequence_and_options(&parts, &opts).ok()?;
        Url::create_object_url_with_blob(&blob).ok()
    }

    #[cfg(not(feature = "csr"))]
    pub fn create_pdf_blob_url(_title: &str, _markdown: &str) -> Option<String> {
        None
    }

    pub async fn fetch_highlighted_code(
        code: String,
        language: String,
        dark_mode: bool,
    ) -> Option<String> {
        #[cfg(feature = "csr")]
        {
            return Some(crate::highlight_wasm::highlight_code_wasm(
                &code, &language, dark_mode,
            ));
        }

        #[cfg(not(feature = "csr"))]
        {
            let body = crate::models::HighlightRequest {
                code,
                language,
                dark_mode,
            };
            let resp = Request::post("/api/highlight")
                .json(&body)
                .ok()?
                .send()
                .await
                .ok()?;
            let parsed: HighlightResponse = resp.json().await.ok()?;
            Some(parsed.html)
        }
    }

    pub async fn download_pdf(title: String, markdown: String) -> Result<(), String> {
        #[cfg(feature = "csr")]
        {
            let bytes = crate::pdf_wasm::generate_pdf_bytes(&title, &markdown);
            trigger_blob_download(&bytes, "application/pdf", "ai-document.pdf");
            return Ok(());
        }

        #[cfg(not(feature = "csr"))]
        {
            let req_body = PdfRequest {
                markdown,
                title: Some(title.clone()),
                filename: Some(format!(
                    "{}.pdf",
                    title
                        .chars()
                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                        .collect::<String>()
                        .trim_matches('-')
                        .to_lowercase()
                )),
            };

            let resp = Request::post("/api/pdf")
                .json(&req_body)
                .map_err(|e| e.to_string())?
                .send()
                .await
                .map_err(|e| e.to_string())?;

            if !resp.ok() {
                return Err(format!("PDF export failed with status {}", resp.status()));
            }

            let bytes = resp.binary().await.map_err(|e| e.to_string())?;
            trigger_blob_download(&bytes, "application/pdf", "ai-document.pdf");
            Ok(())
        }
    }

    pub fn trigger_blob_download(bytes: &[u8], mime: &str, filename: &str) {
        let Some(window) = web_sys::window() else { return };
        let Some(document) = window.document() else { return };

        let array = js_sys::Uint8Array::from(bytes);
        let parts = js_sys::Array::new();
        parts.push(&array.buffer());

        let opts = BlobPropertyBag::new();
        opts.set_type(mime);

        if let Ok(blob) = Blob::new_with_u8_array_sequence_and_options(&parts, &opts) {
            if let Ok(url) = Url::create_object_url_with_blob(&blob) {
                if let Ok(el) = document.create_element("a") {
                    if let Ok(anchor) = el.dyn_into::<HtmlAnchorElement>() {
                        anchor.set_href(&url);
                        anchor.set_download(filename);
                        anchor.click();
                        let _ = Url::revoke_object_url(&url);
                    }
                }
            }
        }
    }

    pub fn trigger_text_download(content: &str, filename: &str) {
        trigger_blob_download(content.as_bytes(), "text/plain;charset=utf-8", filename);
    }

    /// Streams real-time SSE chunks from `/api/chat/stream` using the browser Fetch ReadableStream API.
    pub async fn stream_chat_sse<F>(
        chat_id: String,
        message: String,
        history: Vec<ChatHistoryItem>,
        config: Option<ClientAiConfig>,
        mut on_event: F,
    ) -> Result<(), String>
    where
        F: FnMut(SsePayload),
    {
        let window = web_sys::window().ok_or("No window available")?;
        let payload = serde_json::to_string(&crate::models::ChatStreamRequest {
            chat_id,
            message,
            history,
            config,
        })
        .map_err(|e| e.to_string())?;

        let opts = RequestInit::new();
        opts.set_method("POST");
        opts.set_mode(RequestMode::SameOrigin);
        opts.set_body(&wasm_bindgen::JsValue::from_str(&payload));

        let headers = Headers::new().map_err(|e| format!("{:?}", e))?;
        headers
            .set("Content-Type", "application/json")
            .map_err(|e| format!("{:?}", e))?;
        opts.set_headers(&headers);

        let request = WebRequest::new_with_str_and_init("/api/chat/stream", &opts)
            .map_err(|e| format!("{:?}", e))?;

        let resp_value = JsFuture::from(window.fetch_with_request(&request))
            .await
            .map_err(|e| format!("Fetch error: {:?}", e))?;
        let resp: Response = resp_value.dyn_into().map_err(|_| "Invalid response")?;

        if !resp.ok() {
            return Err(format!("Server returned HTTP {}", resp.status()));
        }

        let body = resp.body().ok_or("Missing response body stream")?;
        let reader: ReadableStreamDefaultReader = body
            .get_reader()
            .dyn_into()
            .map_err(|_| "Failed to acquire stream reader")?;
        let decoder = TextDecoder::new().map_err(|e| format!("{:?}", e))?;

        let mut buffer = String::new();

        loop {
            let chunk = JsFuture::from(reader.read())
                .await
                .map_err(|e| format!("Stream read error: {:?}", e))?;

            let done = js_sys::Reflect::get(&chunk, &"done".into())
                .ok()
                .and_then(|v| v.as_bool())
                .unwrap_or(true);

            if let Ok(value) = js_sys::Reflect::get(&chunk, &"value".into()) {
                if !value.is_undefined() && !value.is_null() {
                    let uint8 = js_sys::Uint8Array::new(&value);
                    let bytes = uint8.to_vec();
                    if let Ok(text) = decoder.decode_with_u8_array(&bytes) {
                        buffer.push_str(&text);
                        drain_sse_buffer(&mut buffer, &mut on_event);
                    }
                }
            }

            if done {
                drain_sse_buffer(&mut buffer, &mut on_event);
                break;
            }
        }

        Ok(())
    }

    fn drain_sse_buffer<F>(buffer: &mut String, on_event: &mut F)
    where
        F: FnMut(SsePayload),
    {
        while let Some(pos) = buffer.find("\n\n") {
            let block = buffer[..pos].to_string();
            buffer.drain(..pos + 2);
            for line in block.lines() {
                if let Some(data) = line.strip_prefix("data:") {
                    let trimmed = data.trim();
                    if let Ok(parsed) = serde_json::from_str::<SsePayload>(trimmed) {
                        on_event(parsed);
                    }
                }
            }
        }
    }
}

#[cfg(not(any(feature = "hydrate", feature = "csr")))]
pub mod wasm {
    use crate::models::{ChatHistoryItem, ChatSession, ClientAiConfig, Message, SsePayload};

    pub fn copy_to_clipboard(_text: &str) {}
    pub fn load_dark_mode() -> bool {
        false
    }
    pub fn save_dark_mode(_dark: bool) {}
    pub fn load_client_config() -> ClientAiConfig {
        ClientAiConfig::default()
    }
    pub fn save_client_config(_cfg: &ClientAiConfig) {}
    pub fn load_local_chats() -> Vec<ChatSession> {
        vec![]
    }
    pub fn save_local_chats(_chats: &[ChatSession]) {}
    pub fn load_local_messages(_chat_id: &str) -> Vec<Message> {
        vec![]
    }
    pub fn save_local_messages(_chat_id: &str, _msgs: &[Message]) {}
    pub fn delete_local_messages(_chat_id: &str) {}
    pub fn create_pdf_blob_url(_title: &str, _markdown: &str) -> Option<String> {
        None
    }
    pub async fn fetch_highlighted_code(
        _code: String,
        _language: String,
        _dark_mode: bool,
    ) -> Option<String> {
        None
    }
    pub async fn download_pdf(_title: String, _markdown: String) -> Result<(), String> {
        Ok(())
    }
    pub fn trigger_text_download(_content: &str, _filename: &str) {}
    pub async fn stream_chat_sse<F>(
        _chat_id: String,
        _message: String,
        _history: Vec<ChatHistoryItem>,
        _config: Option<ClientAiConfig>,
        _on_event: F,
    ) -> Result<(), String>
    where
        F: FnMut(SsePayload),
    {
        Ok(())
    }
}
