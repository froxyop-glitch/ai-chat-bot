#[cfg(feature = "ssr")]
mod server {
    use axum::{
        extract::{FromRef, Path, Query, State},
        http::{header, HeaderValue, StatusCode},
        response::{
            sse::{Event, KeepAlive, Sse},
            IntoResponse, Response,
        },
        routing::{delete, get, patch, post},
        Json, Router,
    };
    use dotenvy::dotenv;
    use futures::Stream;
    use leptos::get_configuration;
    use leptos_axum::{generate_route_list, LeptosRoutes};
    use reqwest::Client;
    use rust_ai_chatbot::{
        ai_service,
        app::App,
        highlight_service, image_service,
        models::{
            ChatSession, ChatStreamRequest, CreateChatRequest, HighlightRequest,
            HighlightResponse, ImageRequest, Message, PdfRequest, PublicServerConfig,
            RenameChatRequest, SsePayload,
        },
        pdf_service,
    };
    use serde::Deserialize;
    use sqlx::SqlitePool;
    use std::{convert::Infallible, net::SocketAddr, path::PathBuf};
    use tokio::sync::mpsc;
    use tokio_stream::{wrappers::UnboundedReceiverStream, StreamExt};
    use tower_http::cors::CorsLayer;
    use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};
    use uuid::Uuid;

    #[derive(Clone)]
    pub struct AppState {
        pub leptos_options: leptos::LeptosOptions,
        pub db: SqlitePool,
        pub http_client: Client,
    }

    impl FromRef<AppState> for leptos::LeptosOptions {
        fn from_ref(state: &AppState) -> Self {
            state.leptos_options.clone()
        }
    }

    #[derive(Deserialize)]
    struct DownloadQuery {
        download: Option<u8>,
    }

    pub async fn run() -> anyhow::Result<()> {
        dotenv().ok();

        tracing_subscriber::registry()
            .with(
                tracing_subscriber::EnvFilter::try_from_default_env()
                    .unwrap_or_else(|_| "rust_ai_chatbot=info,tower_http=info".into()),
            )
            .with(tracing_subscriber::fmt::layer())
            .init();

        tokio::fs::create_dir_all("data/media").await?;
        tokio::fs::create_dir_all("data/pdfs").await?;

        let db_url = std::env::var("DATABASE_URL")
            .unwrap_or_else(|_| "sqlite://data/chatbot.db?mode=rwc".to_string());
        let db = SqlitePool::connect(&db_url).await?;
        sqlx::migrate!("./migrations").run(&db).await?;

        let conf = get_configuration(None).await?;
        let leptos_options = conf.leptos_options;
        let addr: SocketAddr = resolve_bind_addr(leptos_options.site_addr);
        let routes = generate_route_list(App);

        let app_state = AppState {
            leptos_options,
            db,
            http_client: Client::new(),
        };

        let api_router = Router::new()
            .route("/api/health", get(health_check))
            .route("/api/config", get(public_config))
            .route("/api/chats", get(list_chats).post(create_chat))
            .route("/api/chats/:id", patch(rename_chat).delete(delete_chat))
            .route("/api/chats/:id/messages", get(list_messages))
            .route("/api/chat/stream", post(stream_chat))
            .route("/api/pdf", post(export_pdf))
            .route("/api/image", post(generate_image_endpoint))
            .route("/api/highlight", post(highlight_endpoint))
            .route("/api/media/:filename", get(serve_media))
            .route("/api/pdfs/:filename", get(serve_pdf));

        let app = api_router
            .leptos_routes(&app_state, routes, App)
            .fallback(leptos_axum::file_and_error_handler(App))
            .layer(CorsLayer::permissive())
            .with_state(app_state);

        tracing::info!("Rust AI Chatbot listening on http://{}", addr);
        let listener = tokio::net::TcpListener::bind(&addr).await?;
        axum::serve(listener, app.into_make_service()).await?;
        Ok(())
    }

    async fn list_chats(State(state): State<AppState>) -> Result<Json<Vec<ChatSession>>, StatusCode> {
        let chats = sqlx::query_as::<_, ChatSession>(
            "SELECT id, user_id, title, created_at, updated_at
             FROM chats ORDER BY updated_at DESC, rowid DESC",
        )
        .fetch_all(&state.db)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        Ok(Json(chats))
    }

    async fn create_chat(
        State(state): State<AppState>,
        Json(req): Json<CreateChatRequest>,
    ) -> Result<Json<ChatSession>, StatusCode> {
        let id = Uuid::new_v4().to_string();
        let title = req
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("New Chat")
            .to_string();

        sqlx::query("INSERT INTO chats (id, user_id, title) VALUES (?, 'default-user', ?)")
            .bind(&id)
            .bind(&title)
            .execute(&state.db)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        let chat = sqlx::query_as::<_, ChatSession>(
            "SELECT id, user_id, title, created_at, updated_at FROM chats WHERE id = ?",
        )
        .bind(&id)
        .fetch_one(&state.db)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        Ok(Json(chat))
    }

    async fn rename_chat(
        State(state): State<AppState>,
        Path(id): Path<String>,
        Json(req): Json<RenameChatRequest>,
    ) -> Result<StatusCode, StatusCode> {
        let title = req.title.trim();
        if title.is_empty() {
            return Err(StatusCode::BAD_REQUEST);
        }
        sqlx::query("UPDATE chats SET title = ?, updated_at = datetime('now') WHERE id = ?")
            .bind(title)
            .bind(&id)
            .execute(&state.db)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        Ok(StatusCode::NO_CONTENT)
    }

    async fn delete_chat(
        State(state): State<AppState>,
        Path(id): Path<String>,
    ) -> Result<StatusCode, StatusCode> {
        sqlx::query("DELETE FROM chats WHERE id = ?")
            .bind(&id)
            .execute(&state.db)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        Ok(StatusCode::NO_CONTENT)
    }

    async fn list_messages(
        State(state): State<AppState>,
        Path(chat_id): Path<String>,
    ) -> Result<Json<Vec<Message>>, StatusCode> {
        let messages = sqlx::query_as::<_, Message>(
            "SELECT id, chat_id, role, content, image_url, pdf_url, pdf_title, created_at
             FROM messages WHERE chat_id = ? ORDER BY created_at ASC, rowid ASC",
        )
        .bind(&chat_id)
        .fetch_all(&state.db)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

        Ok(Json(messages))
    }

    async fn stream_chat(
        State(state): State<AppState>,
        Json(req): Json<ChatStreamRequest>,
    ) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
        let (tx, rx) = mpsc::unbounded_channel::<SsePayload>();
        let db = state.db.clone();
        let client = state.http_client.clone();

        tokio::spawn(async move {
            ai_service::process_chat_turn(
                db,
                client,
                req.chat_id,
                req.message,
                req.config,
                tx,
            )
            .await;
        });

        let stream = UnboundedReceiverStream::new(rx).map(|payload| {
            let json = serde_json::to_string(&payload).unwrap_or_else(|_| {
                r#"{"type":"error","message":"Serialization error"}"#.to_string()
            });
            Ok(Event::default().data(json))
        });

        Sse::new(stream).keep_alive(KeepAlive::default())
    }

    async fn export_pdf(Json(req): Json<PdfRequest>) -> Response {
        let filename = req
            .filename
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("ai-response.pdf")
            .to_string();

        match tokio::task::spawn_blocking(move || pdf_service::generate_pdf(&req)).await {
            Ok(Ok(bytes)) => {
                let mut resp = (StatusCode::OK, bytes).into_response();
                let headers = resp.headers_mut();
                headers.insert(
                    header::CONTENT_TYPE,
                    HeaderValue::from_static("application/pdf"),
                );
                if let Ok(cd) = HeaderValue::from_str(&format!(
                    "attachment; filename=\"{}\"",
                    sanitize_filename(&filename)
                )) {
                    headers.insert(header::CONTENT_DISPOSITION, cd);
                }
                resp
            }
            Ok(Err(e)) => {
                (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response()
            }
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        }
    }

    async fn health_check() -> Json<serde_json::Value> {
        Json(serde_json::json!({
            "status": "ok",
            "service": "rust-ai-chatbot",
            "version": env!("CARGO_PKG_VERSION")
        }))
    }

    async fn public_config() -> Json<PublicServerConfig> {
        let default_provider = std::env::var("LLM_PROVIDER")
            .unwrap_or_else(|_| "openai".to_string())
            .to_lowercase();
        let default_model = std::env::var("LLM_MODEL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| match default_provider.as_str() {
                "anthropic" => "claude-3-5-sonnet-latest".to_string(),
                "gemini" => "gemini-2.5-flash".to_string(),
                _ => "gpt-4o-mini".to_string(),
            });

        Json(PublicServerConfig {
            server_llm_configured: ai_service::server_has_llm_key(),
            server_image_configured: ai_service::server_has_image_key(),
            allow_client_keys: ai_service::allow_client_keys(),
            default_provider,
            default_model,
        })
    }

    fn resolve_bind_addr(fallback: SocketAddr) -> SocketAddr {
        let port = std::env::var("PORT")
            .ok()
            .and_then(|p| p.parse::<u16>().ok());
        let host = std::env::var("HOST").ok();

        match (host, port) {
            (Some(h), Some(p)) => format!("{}:{}", h, p).parse().unwrap_or(fallback),
            (None, Some(p)) => format!("0.0.0.0:{}", p).parse().unwrap_or(fallback),
            (Some(h), None) => format!("{}:{}", h, fallback.port())
                .parse()
                .unwrap_or(fallback),
            (None, None) => fallback,
        }
    }

    async fn generate_image_endpoint(
        State(state): State<AppState>,
        Json(req): Json<ImageRequest>,
    ) -> impl IntoResponse {
        let size = req.size.unwrap_or_else(|| "1024x1024".to_string());
        match image_service::generate_and_save_image(
            &state.http_client,
            &req.prompt,
            &size,
            None,
            None,
        )
        .await
        {
            Ok(url) => (StatusCode::OK, Json(serde_json::json!({ "url": url }))).into_response(),
            Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
        }
    }

    async fn highlight_endpoint(Json(req): Json<HighlightRequest>) -> Json<HighlightResponse> {
        let html = highlight_service::highlight_code(&req.code, &req.language, req.dark_mode);
        Json(HighlightResponse { html })
    }

    async fn serve_media(
        Path(filename): Path<String>,
        Query(q): Query<DownloadQuery>,
    ) -> Response {
        serve_safe_file("data/media", &filename, "image/png", q.download == Some(1)).await
    }

    async fn serve_pdf(Path(filename): Path<String>) -> Response {
        serve_safe_file("data/pdfs", &filename, "application/pdf", true).await
    }

    async fn serve_safe_file(
        base_dir: &str,
        filename: &str,
        content_type: &'static str,
        as_attachment: bool,
    ) -> Response {
        let clean = sanitize_filename(filename);
        if clean.is_empty() || clean != filename {
            return (StatusCode::BAD_REQUEST, "Invalid filename").into_response();
        }
        let path = PathBuf::from(base_dir).join(&clean);
        match tokio::fs::read(&path).await {
            Ok(bytes) => {
                let mut resp = (StatusCode::OK, bytes).into_response();
                let headers = resp.headers_mut();
                headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(content_type));
                if as_attachment {
                    if let Ok(cd) =
                        HeaderValue::from_str(&format!("attachment; filename=\"{}\"", clean))
                    {
                        headers.insert(header::CONTENT_DISPOSITION, cd);
                    }
                }
                resp
            }
            Err(_) => (StatusCode::NOT_FOUND, "File not found").into_response(),
        }
    }

    fn sanitize_filename(name: &str) -> String {
        name.chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.')
            .collect::<String>()
            .replace("..", "")
    }
}

#[cfg(feature = "ssr")]
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    server::run().await
}

#[cfg(feature = "csr")]
fn main() {
    console_error_panic_hook::set_once();
    leptos::mount_to_body(rust_ai_chatbot::app::App);
}

#[cfg(all(not(feature = "ssr"), not(feature = "csr")))]
pub fn main() {}
