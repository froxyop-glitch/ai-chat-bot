#[allow(unused_imports)]
use crate::components::browser_utils::{extract_primary_artifact, wasm};
use crate::components::{
    chat_window::ChatWindow,
    code_artifact_panel::CodeArtifactPanel,
    settings_modal::SettingsModal,
    sidebar::Sidebar,
};
#[allow(unused_imports)]
use crate::models::{
    ChatHistoryItem, ChatSession, ClientAiConfig, CodeArtifact, CreateChatRequest, Message,
    PublicServerConfig, SsePayload,
};
use leptos::*;
use leptos_meta::*;

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();

    let (chats, set_chats) = create_signal::<Vec<ChatSession>>(vec![]);
    let (active_chat_id, set_active_chat_id) = create_signal::<Option<String>>(None);
    let (messages, set_messages) = create_signal::<Vec<Message>>(vec![]);
    let (active_artifact, set_active_artifact) = create_signal::<Option<CodeArtifact>>(None);
    let (dark_mode, set_dark_mode) = create_signal(false);
    let (sidebar_open, set_sidebar_open) = create_signal(true);

    let (settings_open, set_settings_open) = create_signal(false);
    let (server_config, set_server_config) = create_signal::<Option<PublicServerConfig>>(None);
    let (client_config, set_client_config) = create_signal(ClientAiConfig::default());

    let (is_streaming, set_is_streaming) = create_signal(false);
    let (streaming_text, set_streaming_text) = create_signal(String::new());
    let (streaming_status, set_streaming_status) = create_signal::<Option<String>>(None);
    let (error_banner, set_error_banner) = create_signal::<Option<String>>(None);

    // Hydrate theme, client BYOK settings, server config, and existing chats
    #[cfg(any(feature = "hydrate", feature = "csr"))]
    create_effect(move |_| {
        set_dark_mode.set(wasm::load_dark_mode());
        set_client_config.set(wasm::load_client_config());
        spawn_local(async move {
            if let Ok(cfg_resp) = gloo_net::http::Request::get("/api/config").send().await {
                if let Ok(cfg) = cfg_resp.json::<PublicServerConfig>().await {
                    set_server_config.set(Some(cfg));
                }
            }

            #[cfg(feature = "csr")]
            {
                let list = wasm::load_local_chats();
                let first_id = list.first().map(|c| c.id.clone());
                set_chats.set(list);
                if let Some(cid) = first_id {
                    set_active_chat_id.set(Some(cid.clone()));
                    set_messages.set(wasm::load_local_messages(&cid));
                }
            }

            #[cfg(feature = "hydrate")]
            if let Ok(resp) = gloo_net::http::Request::get("/api/chats").send().await {
                if let Ok(list) = resp.json::<Vec<ChatSession>>().await {
                    let first_id = list.first().map(|c| c.id.clone());
                    set_chats.set(list);
                    if let Some(cid) = first_id {
                        set_active_chat_id.set(Some(cid.clone()));
                        if let Ok(mresp) = gloo_net::http::Request::get(&format!(
                            "/api/chats/{}/messages",
                            cid
                        ))
                        .send()
                        .await
                        {
                            if let Ok(msgs) = mresp.json::<Vec<Message>>().await {
                                set_messages.set(msgs);
                            }
                        }
                    }
                }
            }
        });
    });

    let toggle_dark = Callback::new(move |_| {
        set_dark_mode.update(|d| {
            *d = !*d;
            wasm::save_dark_mode(*d);
        });
    });

    let toggle_sidebar = Callback::new(move |_| {
        set_sidebar_open.update(|o| *o = !*o);
    });

    let open_settings = Callback::new(move |_| {
        set_settings_open.set(true);
    });

    let close_settings = Callback::new(move |_| {
        set_settings_open.set(false);
    });

    let save_settings = Callback::new(move |cfg: ClientAiConfig| {
        set_client_config.set(cfg);
    });

    let select_chat = Callback::new(move |chat_id: String| {
        set_active_chat_id.set(Some(chat_id.clone()));
        set_active_artifact.set(None);
        set_error_banner.set(None);

        #[cfg(feature = "csr")]
        {
            set_messages.set(wasm::load_local_messages(&chat_id));
        }

        #[cfg(feature = "hydrate")]
        spawn_local(async move {
            if let Ok(resp) =
                gloo_net::http::Request::get(&format!("/api/chats/{}/messages", chat_id))
                    .send()
                    .await
            {
                if let Ok(msgs) = resp.json::<Vec<Message>>().await {
                    set_messages.set(msgs);
                }
            }
        });
    });

    let new_chat = Callback::new(move |_| {
        set_error_banner.set(None);
        set_active_artifact.set(None);

        #[cfg(feature = "csr")]
        {
            let created = ChatSession {
                id: uuid::Uuid::new_v4().to_string(),
                user_id: "local-user".to_string(),
                title: "New Chat".to_string(),
                created_at: String::new(),
                updated_at: String::new(),
            };
            let cid = created.id.clone();
            set_chats.update(|list| {
                list.insert(0, created);
                wasm::save_local_chats(list);
            });
            set_active_chat_id.set(Some(cid));
            set_messages.set(vec![]);
        }

        #[cfg(feature = "hydrate")]
        spawn_local(async move {
            if let Ok(req) = gloo_net::http::Request::post("/api/chats")
                .json(&CreateChatRequest { title: None })
            {
                if let Ok(resp) = req.send().await {
                    if let Ok(created) = resp.json::<ChatSession>().await {
                        let cid = created.id.clone();
                        set_chats.update(|list| list.insert(0, created));
                        set_active_chat_id.set(Some(cid));
                        set_messages.set(vec![]);
                    }
                }
            }
        });
    });

    let delete_chat = Callback::new(move |chat_id: String| {
        #[cfg(feature = "csr")]
        {
            wasm::delete_local_messages(&chat_id);
            set_chats.update(|list| {
                list.retain(|c| c.id != chat_id);
                wasm::save_local_chats(list);
            });
            if active_chat_id.get_untracked().as_deref() == Some(chat_id.as_str()) {
                let next_id = chats.get_untracked().first().map(|c| c.id.clone());
                set_active_chat_id.set(next_id.clone());
                if let Some(nid) = next_id {
                    set_messages.set(wasm::load_local_messages(&nid));
                } else {
                    set_messages.set(vec![]);
                }
            }
        }

        #[cfg(feature = "hydrate")]
        spawn_local(async move {
            let _ = gloo_net::http::Request::delete(&format!("/api/chats/{}", chat_id))
                .send()
                .await;
            set_chats.update(|list| list.retain(|c| c.id != chat_id));
            if active_chat_id.get_untracked().as_deref() == Some(chat_id.as_str()) {
                let next_id = chats.get_untracked().first().map(|c| c.id.clone());
                set_active_chat_id.set(next_id.clone());
                if let Some(nid) = next_id {
                    if let Ok(resp) = gloo_net::http::Request::get(&format!(
                        "/api/chats/{}/messages",
                        nid
                    ))
                    .send()
                    .await
                    {
                        if let Ok(msgs) = resp.json::<Vec<Message>>().await {
                            set_messages.set(msgs);
                            return;
                        }
                    }
                }
                set_messages.set(vec![]);
            }
        });
    });

    let send_message = Callback::new(move |prompt: String| {
        set_error_banner.set(None);
        #[cfg(any(feature = "hydrate", feature = "csr"))]
        spawn_local(async move {
            let chat_id = match active_chat_id.get_untracked() {
                Some(id) => id,
                None => {
                    #[cfg(feature = "csr")]
                    {
                        let created = ChatSession {
                            id: uuid::Uuid::new_v4().to_string(),
                            user_id: "local-user".to_string(),
                            title: "New Chat".to_string(),
                            created_at: String::new(),
                            updated_at: String::new(),
                        };
                        let cid = created.id.clone();
                        set_chats.update(|list| {
                            list.insert(0, created);
                            wasm::save_local_chats(list);
                        });
                        set_active_chat_id.set(Some(cid.clone()));
                        cid
                    }
                    #[cfg(feature = "hydrate")]
                    {
                        let Ok(req) = gloo_net::http::Request::post("/api/chats")
                            .json(&CreateChatRequest { title: None })
                        else {
                            set_error_banner.set(Some("Failed to prepare chat request".into()));
                            return;
                        };
                        let Ok(resp) = req.send().await else {
                            set_error_banner.set(Some("Failed to create new chat session".into()));
                            return;
                        };
                        let Ok(created) = resp.json::<ChatSession>().await else {
                            set_error_banner.set(Some("Invalid server response".into()));
                            return;
                        };
                        let cid = created.id.clone();
                        set_chats.update(|list| list.insert(0, created));
                        set_active_chat_id.set(Some(cid.clone()));
                        cid
                    }
                }
            };

            let history: Vec<ChatHistoryItem> = {
                #[cfg(feature = "csr")]
                {
                    messages
                        .get_untracked()
                        .into_iter()
                        .map(|m| ChatHistoryItem {
                            role: m.role,
                            content: m.content,
                        })
                        .collect()
                }
                #[cfg(not(feature = "csr"))]
                {
                    vec![]
                }
            };

            let user_msg = Message {
                id: format!("user-{}", messages.get_untracked().len()),
                chat_id: chat_id.clone(),
                role: "user".to_string(),
                content: prompt.clone(),
                image_url: None,
                pdf_url: None,
                pdf_title: None,
                created_at: String::new(),
            };

            set_messages.update(|list| {
                list.push(user_msg);
                #[cfg(feature = "csr")]
                wasm::save_local_messages(&chat_id, list);
            });

            #[cfg(feature = "csr")]
            {
                let derived = derive_local_title(&prompt);
                set_chats.update(|list| {
                    for c in list.iter_mut() {
                        if c.id == chat_id && c.title == "New Chat" {
                            c.title = derived.clone();
                        }
                    }
                    wasm::save_local_chats(list);
                });
            }

            set_is_streaming.set(true);
            set_streaming_text.set(String::new());
            set_streaming_status.set(None);

            let cfg_snapshot = client_config.get_untracked();
            let cid_for_done = chat_id.clone();
            let res = wasm::stream_chat_sse(
                chat_id,
                prompt,
                history,
                Some(cfg_snapshot),
                move |event| match event {
                    SsePayload::ChatUpdated { chat_id: cid, title } => {
                        set_chats.update(|list| {
                            for c in list.iter_mut() {
                                if c.id == cid {
                                    c.title = title.clone();
                                }
                            }
                            #[cfg(feature = "csr")]
                            wasm::save_local_chats(list);
                        });
                    }
                    SsePayload::Token { text } => {
                        set_streaming_status.set(None);
                        set_streaming_text.update(|s| s.push_str(&text));
                    }
                    SsePayload::Status { text } => {
                        set_streaming_status.set(Some(text));
                    }
                    SsePayload::ImageGenerated { .. } | SsePayload::PdfGenerated { .. } => {}
                    SsePayload::Done { mut message } => {
                        #[cfg(feature = "csr")]
                        if message.pdf_url.as_deref() == Some("wasm-local") {
                            let title = message
                                .pdf_title
                                .clone()
                                .unwrap_or_else(|| "AI Report".to_string());
                            message.pdf_url = wasm::create_pdf_blob_url(&title, &message.content);
                        }

                        if let Some(artifact) =
                            extract_primary_artifact(&message.id, &message.content)
                        {
                            if artifact.is_previewable {
                                set_active_artifact.set(Some(artifact));
                            }
                        }
                        set_messages.update(|list| {
                            list.push(message);
                            #[cfg(feature = "csr")]
                            wasm::save_local_messages(&cid_for_done, list);
                        });
                        set_streaming_text.set(String::new());
                        set_streaming_status.set(None);
                    }
                    SsePayload::Error { message } => {
                        set_error_banner.set(Some(message));
                    }
                },
            )
            .await;

            if let Err(err) = res {
                set_error_banner.set(Some(err));
            }
            set_is_streaming.set(false);
        });
    });

    let open_artifact = Callback::new(move |artifact: CodeArtifact| {
        set_active_artifact.set(Some(artifact));
    });

    let close_artifact = Callback::new(move |_| {
        set_active_artifact.set(None);
    });

    let current_chat_title = Signal::derive(move || {
        let cid = active_chat_id.get();
        chats
            .get()
            .into_iter()
            .find(|c| Some(&c.id) == cid.as_ref())
            .map(|c| c.title)
            .unwrap_or_else(|| "New Chat".to_string())
    });

    view! {
        {#[cfg(not(feature = "csr"))]
        view! {
            <Stylesheet id="leptos" href="/pkg/rust-ai-chatbot.css"/>
            <Link rel="icon" type_="image/svg+xml" href="/favicon.svg"/>
        }}
        <Title text="RustChat — 100% Rust AI Workspace"/>

        <div class=move || {
            let theme = if dark_mode.get() { "theme-dark" } else { "theme-light" };
            let split = if active_artifact.get().is_some() { "with-artifact" } else { "" };
            format!("app-shell {} {}", theme, split)
        }>
            <Sidebar
                chats=chats
                active_chat_id=active_chat_id
                dark_mode=dark_mode
                sidebar_open=sidebar_open
                on_new_chat=new_chat
                on_select_chat=select_chat
                on_delete_chat=delete_chat
                on_toggle_dark=toggle_dark
                on_open_settings=open_settings
            />

            <ChatWindow
                chat_title=current_chat_title
                messages=messages
                streaming_text=streaming_text
                streaming_status=streaming_status
                is_streaming=is_streaming
                error_banner=error_banner
                dark_mode=dark_mode
                sidebar_open=sidebar_open
                on_toggle_sidebar=toggle_sidebar
                on_open_settings=open_settings
                on_send_message=send_message
                on_open_artifact=open_artifact
            />

            <CodeArtifactPanel
                artifact=active_artifact
                dark_mode=dark_mode
                on_close=close_artifact
            />

            <SettingsModal
                open=settings_open
                server_config=server_config
                client_config=client_config
                on_save=save_settings
                on_close=close_settings
            />
        </div>
    }
}

#[cfg(feature = "csr")]
fn derive_local_title(prompt: &str) -> String {
    let cleaned = prompt
        .trim_start_matches("/generate-image")
        .trim_start_matches("/make-pdf")
        .trim();
    let base = if cleaned.is_empty() {
        prompt.trim()
    } else {
        cleaned
    };
    let mut chars = base.chars();
    let truncated: String = chars.by_ref().take(48).collect();
    if chars.next().is_some() {
        format!("{}...", truncated.trim_end())
    } else {
        truncated
    }
}
