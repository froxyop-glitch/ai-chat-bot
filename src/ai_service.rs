use crate::{
    image_service,
    models::{ClientAiConfig, Message, PdfRequest, SsePayload},
    pdf_service,
};
use anyhow::{anyhow, Context, Result};
use futures::StreamExt;
use reqwest::Client;
use serde_json::{json, Value};
use sqlx::SqlitePool;
use std::path::Path;
use tokio::sync::mpsc::UnboundedSender;
use uuid::Uuid;

#[derive(Debug, Clone)]
struct ResolvedAiConfig {
    provider: String,
    model: String,
    api_key: String,
    api_url: Option<String>,
    image_provider: Option<String>,
    image_api_key: Option<String>,
}

pub fn allow_client_keys() -> bool {
    match std::env::var("ALLOW_CLIENT_API_KEYS") {
        Ok(v) => matches!(v.trim().to_lowercase().as_str(), "1" | "true" | "yes"),
        Err(_) => true,
    }
}

pub fn server_has_llm_key() -> bool {
    std::env::var("LLM_API_KEY")
        .ok()
        .map(|k| !k.trim().is_empty() && k != "your-llm-api-key-here")
        .unwrap_or(false)
}

pub fn server_has_image_key() -> bool {
    std::env::var("IMAGE_API_KEY")
        .ok()
        .map(|k| !k.trim().is_empty() && k != "your-image-api-key-here")
        .unwrap_or(false)
        || server_has_llm_key()
}

fn resolve_config(override_cfg: Option<&ClientAiConfig>) -> Result<ResolvedAiConfig> {
    let allow = allow_client_keys();
    let client_cfg = if allow { override_cfg } else { None };

    let provider = client_cfg
        .and_then(|c| c.provider.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
        .unwrap_or_else(|| {
            std::env::var("LLM_PROVIDER")
                .unwrap_or_else(|_| "openai".to_string())
                .to_lowercase()
        });

    let default_model = match provider.as_str() {
        "anthropic" => "claude-3-5-sonnet-latest",
        "gemini" => "gemini-2.5-flash",
        _ => "gpt-4o-mini",
    };

    let model = client_cfg
        .and_then(|c| c.model.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            std::env::var("LLM_MODEL")
                .ok()
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_else(|| default_model.to_string());

    let api_key = client_cfg
        .and_then(|c| c.api_key.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            std::env::var("LLM_API_KEY")
                .ok()
                .filter(|s| !s.trim().is_empty() && s != "your-llm-api-key-here")
        })
        .context("No LLM API key configured. Set LLM_API_KEY on the server or click Settings (⚙) to enter your own key.")?;

    let api_url = client_cfg
        .and_then(|c| c.api_url.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| {
            std::env::var("LLM_API_URL")
                .ok()
                .filter(|s| !s.trim().is_empty())
        });

    let image_provider = client_cfg
        .and_then(|c| c.image_provider.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    let image_api_key = client_cfg
        .and_then(|c| c.image_api_key.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .or_else(|| client_cfg.and_then(|c| c.api_key.as_deref()).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string));

    Ok(ResolvedAiConfig {
        provider,
        model,
        api_key,
        api_url,
        image_provider,
        image_api_key,
    })
}

const SYSTEM_PROMPT: &str = r#"You are a thoughtful, accurate, and highly capable AI assistant inspired by Claude.
Follow these guidelines:
1. Give clear, direct, well-structured answers using clean Markdown.
2. When writing code or building interactive UI demos (HTML/CSS/JS, SVG, React, Rust, Python, etc.), always wrap code in properly labeled fenced code blocks (e.g. ```html, ```rust, ```python). For web demos or visual widgets, prefer a single self-contained ```html block with embedded <style> and <script> so the user can preview it live in the Artifacts panel.
3. If the user asks you to generate an image, draw something, or create an illustration, call the `generate_image` tool with a vivid, detailed prompt.
4. If the user asks you to create, export, or compile a PDF document or report, call the `create_pdf` tool with a clear title and rich, well-formatted Markdown content."#;

pub async fn process_chat_turn(
    db: SqlitePool,
    client: Client,
    chat_id: String,
    user_input: String,
    client_config: Option<ClientAiConfig>,
    tx: UnboundedSender<SsePayload>,
) {
    if let Err(err) =
        process_chat_turn_inner(&db, &client, &chat_id, &user_input, client_config.as_ref(), &tx)
            .await
    {
        let _ = tx.send(SsePayload::Error {
            message: err.to_string(),
        });
    }
}

async fn process_chat_turn_inner(
    db: &SqlitePool,
    client: &Client,
    chat_id: &str,
    user_input: &str,
    client_config: Option<&ClientAiConfig>,
    tx: &UnboundedSender<SsePayload>,
) -> Result<()> {
    let trimmed = user_input.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("Message cannot be empty"));
    }

    // Ensure chat exists and update title if it's still the default title
    ensure_chat_and_maybe_rename(db, chat_id, trimmed, tx).await?;

    // Persist user message
    let user_msg_id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO messages (id, chat_id, role, content) VALUES (?, ?, 'user', ?)",
    )
    .bind(&user_msg_id)
    .bind(chat_id)
    .bind(trimmed)
    .execute(db)
    .await?;

    let cfg = resolve_config(client_config)?;

    // Check explicit slash commands first
    if let Some(prompt) = trimmed.strip_prefix("/generate-image") {
        let prompt = prompt.trim();
        if prompt.is_empty() {
            return Err(anyhow!(
                "Please provide a prompt after /generate-image, e.g. `/generate-image a minimalist brass compass on linen`"
            ));
        }
        return handle_direct_image_generation(db, client, chat_id, prompt, &cfg, tx).await;
    }

    if let Some(rest) = trimmed.strip_prefix("/make-pdf") {
        let rest = rest.trim();
        return handle_direct_pdf_command(db, client, chat_id, rest, &cfg, tx).await;
    }

    // Load conversation history
    let history = load_history(db, chat_id).await?;

    let (assistant_text, image_url, pdf_url, pdf_title) = match cfg.provider.as_str() {
        "anthropic" => stream_anthropic(client, &history, &cfg, tx).await?,
        "gemini" => stream_gemini(client, &history, &cfg, tx).await?,
        _ => stream_openai_with_tools(db, client, chat_id, &history, &cfg, tx).await?,
    };

    let saved = save_assistant_message(
        db,
        chat_id,
        &assistant_text,
        image_url.as_deref(),
        pdf_url.as_deref(),
        pdf_title.as_deref(),
    )
    .await?;

    let _ = tx.send(SsePayload::Done { message: saved });
    Ok(())
}

async fn ensure_chat_and_maybe_rename(
    db: &SqlitePool,
    chat_id: &str,
    first_prompt: &str,
    tx: &UnboundedSender<SsePayload>,
) -> Result<()> {
    let existing: Option<(String,)> =
        sqlx::query_as("SELECT title FROM chats WHERE id = ?")
            .bind(chat_id)
            .fetch_optional(db)
            .await?;

    let derived_title = derive_title(first_prompt);

    match existing {
        None => {
            sqlx::query("INSERT INTO chats (id, user_id, title) VALUES (?, 'default-user', ?)")
                .bind(chat_id)
                .bind(&derived_title)
                .execute(db)
                .await?;
            let _ = tx.send(SsePayload::ChatUpdated {
                chat_id: chat_id.to_string(),
                title: derived_title,
            });
        }
        Some((current_title,)) if current_title == "New Chat" => {
            sqlx::query(
                "UPDATE chats SET title = ?, updated_at = datetime('now') WHERE id = ?",
            )
            .bind(&derived_title)
            .bind(chat_id)
            .execute(db)
            .await?;
            let _ = tx.send(SsePayload::ChatUpdated {
                chat_id: chat_id.to_string(),
                title: derived_title,
            });
        }
        Some(_) => {
            sqlx::query("UPDATE chats SET updated_at = datetime('now') WHERE id = ?")
                .bind(chat_id)
                .execute(db)
                .await?;
        }
    }

    Ok(())
}

fn derive_title(prompt: &str) -> String {
    let cleaned = prompt
        .trim_start_matches("/generate-image")
        .trim_start_matches("/make-pdf")
        .trim();
    let base = if cleaned.is_empty() { prompt.trim() } else { cleaned };
    let mut chars = base.chars();
    let truncated: String = chars.by_ref().take(48).collect();
    if chars.next().is_some() {
        format!("{}...", truncated.trim_end())
    } else {
        truncated
    }
}

async fn load_history(db: &SqlitePool, chat_id: &str) -> Result<Vec<Message>> {
    let rows = sqlx::query_as::<_, Message>(
        "SELECT id, chat_id, role, content, image_url, pdf_url, pdf_title, created_at
         FROM messages WHERE chat_id = ? ORDER BY created_at ASC, rowid ASC",
    )
    .bind(chat_id)
    .fetch_all(db)
    .await?;
    Ok(rows)
}

async fn save_assistant_message(
    db: &SqlitePool,
    chat_id: &str,
    content: &str,
    image_url: Option<&str>,
    pdf_url: Option<&str>,
    pdf_title: Option<&str>,
) -> Result<Message> {
    let msg_id = Uuid::new_v4().to_string();
    sqlx::query(
        "INSERT INTO messages (id, chat_id, role, content, image_url, pdf_url, pdf_title)
         VALUES (?, ?, 'assistant', ?, ?, ?, ?)",
    )
    .bind(&msg_id)
    .bind(chat_id)
    .bind(content)
    .bind(image_url)
    .bind(pdf_url)
    .bind(pdf_title)
    .execute(db)
    .await?;

    sqlx::query("UPDATE chats SET updated_at = datetime('now') WHERE id = ?")
        .bind(chat_id)
        .execute(db)
        .await?;

    let saved = sqlx::query_as::<_, Message>(
        "SELECT id, chat_id, role, content, image_url, pdf_url, pdf_title, created_at
         FROM messages WHERE id = ?",
    )
    .bind(&msg_id)
    .fetch_one(db)
    .await?;

    Ok(saved)
}

async fn handle_direct_image_generation(
    db: &SqlitePool,
    client: &Client,
    chat_id: &str,
    prompt: &str,
    cfg: &ResolvedAiConfig,
    tx: &UnboundedSender<SsePayload>,
) -> Result<()> {
    let _ = tx.send(SsePayload::Status {
        text: format!("Generating image for \"{}\"...", prompt),
    });

    let url = image_service::generate_and_save_image(
        client,
        prompt,
        "1024x1024",
        cfg.image_provider.as_deref(),
        cfg.image_api_key.as_deref(),
    )
    .await?;
    let _ = tx.send(SsePayload::ImageGenerated {
        url: url.clone(),
        prompt: prompt.to_string(),
    });

    let text = format!("Generated image for: **{}**", prompt);
    let _ = tx.send(SsePayload::Token { text: text.clone() });

    let saved = save_assistant_message(db, chat_id, &text, Some(&url), None, None).await?;
    let _ = tx.send(SsePayload::Done { message: saved });
    Ok(())
}

async fn handle_direct_pdf_command(
    db: &SqlitePool,
    client: &Client,
    chat_id: &str,
    arg: &str,
    cfg: &ResolvedAiConfig,
    tx: &UnboundedSender<SsePayload>,
) -> Result<()> {
    let history = load_history(db, chat_id).await?;

    let (title, markdown) = if arg.is_empty() {
        // Export the latest assistant message as a PDF
        let last_assistant = history
            .iter()
            .rev()
            .find(|m| m.role == "assistant")
            .map(|m| m.content.clone())
            .ok_or_else(|| {
                anyhow!("Nothing to export yet. Pass content or a topic after `/make-pdf`.")
            })?;
        ("Assistant Export".to_string(), last_assistant)
    } else if arg.contains('\n') || arg.len() > 160 {
        let mut lines = arg.lines();
        let first = lines.next().unwrap_or("Document").trim().to_string();
        let body: String = lines.collect::<Vec<_>>().join("\n");
        if body.trim().is_empty() {
            ("Document".to_string(), arg.to_string())
        } else {
            (first, body)
        }
    } else {
        // Ask the LLM to author a structured Markdown report for the requested topic, then compile to PDF
        let _ = tx.send(SsePayload::Status {
            text: format!("Drafting structured report for \"{}\"...", arg),
        });
        let drafted = draft_markdown_with_llm(client, arg, cfg).await?;
        (arg.to_string(), drafted)
    };

    let _ = tx.send(SsePayload::Status {
        text: "Compiling pure-Rust PDF...".to_string(),
    });

    let pdf_url = compile_and_save_pdf(&title, &markdown).await?;
    let _ = tx.send(SsePayload::PdfGenerated {
        url: pdf_url.clone(),
        title: title.clone(),
    });

    let summary = format!(
        "Created PDF report **{}**.\n\n---\n\n{}",
        title, markdown
    );
    let _ = tx.send(SsePayload::Token {
        text: summary.clone(),
    });

    let saved = save_assistant_message(
        db,
        chat_id,
        &summary,
        None,
        Some(&pdf_url),
        Some(&title),
    )
    .await?;
    let _ = tx.send(SsePayload::Done { message: saved });
    Ok(())
}

async fn compile_and_save_pdf(title: &str, markdown: &str) -> Result<String> {
    let req = PdfRequest {
        markdown: markdown.to_string(),
        title: Some(title.to_string()),
        filename: None,
    };
    let bytes = tokio::task::spawn_blocking(move || pdf_service::generate_pdf(&req)).await??;
    let pdf_dir = Path::new("data/pdfs");
    tokio::fs::create_dir_all(pdf_dir).await?;
    let file_id = format!("{}.pdf", Uuid::new_v4());
    tokio::fs::write(pdf_dir.join(&file_id), bytes).await?;
    Ok(format!("/api/pdfs/{}", file_id))
}

async fn draft_markdown_with_llm(
    client: &Client,
    topic: &str,
    cfg: &ResolvedAiConfig,
) -> Result<String> {
    let api_url = cfg
        .api_url
        .clone()
        .unwrap_or_else(|| "https://api.openai.com/v1/chat/completions".to_string());

    let body = json!({
        "model": cfg.model,
        "messages": [
            {
                "role": "system",
                "content": "Write a comprehensive, cleanly structured Markdown report with headings (#, ##), bullet points, and examples where helpful. Output only the Markdown content."
            },
            {
                "role": "user",
                "content": format!("Write a clear, informative report about: {}", topic)
            }
        ],
        "stream": false
    });

    let resp = client
        .post(&api_url)
        .bearer_auth(&cfg.api_key)
        .json(&body)
        .send()
        .await?;
    let status = resp.status();
    let val: Value = resp.json().await?;
    if !status.is_success() {
        return Err(anyhow!("LLM error ({}): {}", status, val));
    }

    Ok(val["choices"][0]["message"]["content"]
        .as_str()
        .unwrap_or(topic)
        .to_string())
}

/// Streams OpenAI-compatible chat completions with native function/tool calling
/// for `generate_image` and `create_pdf`.
async fn stream_openai_with_tools(
    _db: &SqlitePool,
    client: &Client,
    _chat_id: &str,
    history: &[Message],
    cfg: &ResolvedAiConfig,
    tx: &UnboundedSender<SsePayload>,
) -> Result<(String, Option<String>, Option<String>, Option<String>)> {
    let api_url = cfg
        .api_url
        .clone()
        .unwrap_or_else(|| "https://api.openai.com/v1/chat/completions".to_string());

    let mut api_messages = vec![json!({
        "role": "system",
        "content": SYSTEM_PROMPT
    })];
    for m in history {
        api_messages.push(json!({
            "role": m.role,
            "content": m.content
        }));
    }

    let tools = json!([
        {
            "type": "function",
            "function": {
                "name": "generate_image",
                "description": "Generate an image from a descriptive prompt when the user asks to create, draw, or generate an image or illustration.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "prompt": {
                            "type": "string",
                            "description": "Detailed visual prompt describing the desired image."
                        }
                    },
                    "required": ["prompt"]
                }
            }
        },
        {
            "type": "function",
            "function": {
                "name": "create_pdf",
                "description": "Compile a formatted Markdown document or report into a downloadable PDF file when the user asks to create, export, or generate a PDF.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "title": {
                            "type": "string",
                            "description": "Title of the PDF document."
                        },
                        "markdown": {
                            "type": "string",
                            "description": "Full Markdown content to render inside the PDF."
                        }
                    },
                    "required": ["title", "markdown"]
                }
            }
        }
    ]);

    let body = json!({
        "model": cfg.model,
        "messages": api_messages,
        "tools": tools,
        "tool_choice": "auto",
        "stream": true
    });

    let resp = client
        .post(&api_url)
        .bearer_auth(&cfg.api_key)
        .json(&body)
        .send()
        .await
        .context("Failed to connect to LLM API")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let err_body = resp.text().await.unwrap_or_default();
        return Err(anyhow!("LLM API error ({}): {}", status, err_body));
    }

    let mut full_text = String::new();
    let mut tool_name = String::new();
    let mut tool_args = String::new();
    let mut line_buffer = String::new();

    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        line_buffer.push_str(&String::from_utf8_lossy(&chunk));

        while let Some(pos) = line_buffer.find('\n') {
            let line = line_buffer[..pos].trim().to_string();
            line_buffer.drain(..=pos);

            if !line.starts_with("data:") {
                continue;
            }
            let payload = line[5..].trim();
            if payload == "[DONE]" {
                continue;
            }

            if let Ok(val) = serde_json::from_str::<Value>(payload) {
                let delta = &val["choices"][0]["delta"];

                if let Some(content) = delta["content"].as_str() {
                    if !content.is_empty() {
                        full_text.push_str(content);
                        let _ = tx.send(SsePayload::Token {
                            text: content.to_string(),
                        });
                    }
                }

                if let Some(tc_arr) = delta["tool_calls"].as_array() {
                    if let Some(tc) = tc_arr.first() {
                        if let Some(name) = tc["function"]["name"].as_str() {
                            tool_name.push_str(name);
                        }
                        if let Some(args) = tc["function"]["arguments"].as_str() {
                            tool_args.push_str(args);
                        }
                    }
                }
            }
        }
    }

    let mut image_url = None;
    let mut pdf_url = None;
    let mut pdf_title = None;

    if !tool_name.is_empty() {
        let args_val: Value = serde_json::from_str(&tool_args).unwrap_or_else(|_| json!({}));
        match tool_name.as_str() {
            "generate_image" => {
                let prompt = args_val["prompt"]
                    .as_str()
                    .unwrap_or("Abstract modern illustration")
                    .to_string();
                let _ = tx.send(SsePayload::Status {
                    text: format!("Generating image for \"{}\"...", prompt),
                });
                let url = image_service::generate_and_save_image(
                    client,
                    &prompt,
                    "1024x1024",
                    cfg.image_provider.as_deref(),
                    cfg.image_api_key.as_deref(),
                )
                .await?;
                let _ = tx.send(SsePayload::ImageGenerated {
                    url: url.clone(),
                    prompt: prompt.clone(),
                });
                image_url = Some(url);
                if full_text.is_empty() {
                    let msg = format!("Here is your generated image for: **{}**", prompt);
                    full_text.push_str(&msg);
                    let _ = tx.send(SsePayload::Token { text: msg });
                }
            }
            "create_pdf" => {
                let title = args_val["title"]
                    .as_str()
                    .unwrap_or("AI Report")
                    .to_string();
                let markdown = args_val["markdown"]
                    .as_str()
                    .unwrap_or(&full_text)
                    .to_string();
                let _ = tx.send(SsePayload::Status {
                    text: format!("Compiling \"{}\" to PDF...", title),
                });
                let url = compile_and_save_pdf(&title, &markdown).await?;
                let _ = tx.send(SsePayload::PdfGenerated {
                    url: url.clone(),
                    title: title.clone(),
                });
                pdf_url = Some(url);
                pdf_title = Some(title.clone());
                if full_text.is_empty() {
                    let msg = format!("Your PDF **{}** is ready to download.\n\n{}", title, markdown);
                    full_text.push_str(&msg);
                    let _ = tx.send(SsePayload::Token { text: msg });
                }
            }
            _ => {}
        }
    }

    Ok((full_text, image_url, pdf_url, pdf_title))
}

async fn stream_anthropic(
    client: &Client,
    history: &[Message],
    cfg: &ResolvedAiConfig,
    tx: &UnboundedSender<SsePayload>,
) -> Result<(String, Option<String>, Option<String>, Option<String>)> {
    let api_url = cfg
        .api_url
        .clone()
        .unwrap_or_else(|| "https://api.anthropic.com/v1/messages".to_string());

    let msgs: Vec<Value> = history
        .iter()
        .filter(|m| m.role == "user" || m.role == "assistant")
        .map(|m| json!({ "role": m.role, "content": m.content }))
        .collect();

    let body = json!({
        "model": cfg.model,
        "max_tokens": 4096,
        "system": SYSTEM_PROMPT,
        "messages": msgs,
        "stream": true
    });

    let resp = client
        .post(&api_url)
        .header("x-api-key", &cfg.api_key)
        .header("anthropic-version", "2023-06-01")
        .json(&body)
        .send()
        .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let err = resp.text().await.unwrap_or_default();
        return Err(anyhow!("Anthropic API error ({}): {}", status, err));
    }

    let mut full_text = String::new();
    let mut line_buffer = String::new();
    let mut stream = resp.bytes_stream();

    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        line_buffer.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(pos) = line_buffer.find('\n') {
            let line = line_buffer[..pos].trim().to_string();
            line_buffer.drain(..=pos);
            if let Some(payload) = line.strip_prefix("data:") {
                if let Ok(val) = serde_json::from_str::<Value>(payload.trim()) {
                    if val["type"] == "content_block_delta" {
                        if let Some(txt) = val["delta"]["text"].as_str() {
                            full_text.push_str(txt);
                            let _ = tx.send(SsePayload::Token {
                                text: txt.to_string(),
                            });
                        }
                    }
                }
            }
        }
    }

    Ok((full_text, None, None, None))
}

async fn stream_gemini(
    client: &Client,
    history: &[Message],
    cfg: &ResolvedAiConfig,
    tx: &UnboundedSender<SsePayload>,
) -> Result<(String, Option<String>, Option<String>, Option<String>)> {
    let api_url = cfg.api_url.clone().unwrap_or_else(|| {
        format!(
            "https://generativelanguage.googleapis.com/v1beta/models/{}:streamGenerateContent?alt=sse&key={}",
            cfg.model, cfg.api_key
        )
    });

    let contents: Vec<Value> = history
        .iter()
        .filter(|m| m.role == "user" || m.role == "assistant")
        .map(|m| {
            let role = if m.role == "assistant" { "model" } else { "user" };
            json!({
                "role": role,
                "parts": [{ "text": m.content }]
            })
        })
        .collect();

    let body = json!({
        "systemInstruction": {
            "parts": [{ "text": SYSTEM_PROMPT }]
        },
        "contents": contents
    });

    let resp = client.post(&api_url).json(&body).send().await?;
    if !resp.status().is_success() {
        let status = resp.status();
        let err = resp.text().await.unwrap_or_default();
        return Err(anyhow!("Gemini API error ({}): {}", status, err));
    }

    let mut full_text = String::new();
    let mut line_buffer = String::new();
    let mut stream = resp.bytes_stream();

    while let Some(chunk) = stream.next().await {
        let chunk = chunk?;
        line_buffer.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(pos) = line_buffer.find('\n') {
            let line = line_buffer[..pos].trim().to_string();
            line_buffer.drain(..=pos);
            if let Some(payload) = line.strip_prefix("data:") {
                if let Ok(val) = serde_json::from_str::<Value>(payload.trim()) {
                    if let Some(txt) =
                        val["candidates"][0]["content"]["parts"][0]["text"].as_str()
                    {
                        full_text.push_str(txt);
                        let _ = tx.send(SsePayload::Token {
                            text: txt.to_string(),
                        });
                    }
                }
            }
        }
    }

    Ok((full_text, None, None, None))
}
