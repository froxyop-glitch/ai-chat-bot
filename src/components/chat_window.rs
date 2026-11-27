use crate::components::{
    browser_utils::render_prose_html,
    input_box::InputBox,
    message_bubble::MessageBubble,
};
use crate::models::{CodeArtifact, Message};
use leptos::*;

#[component]
pub fn ChatWindow(
    chat_title: Signal<String>,
    messages: ReadSignal<Vec<Message>>,
    streaming_text: ReadSignal<String>,
    streaming_status: ReadSignal<Option<String>>,
    is_streaming: ReadSignal<bool>,
    error_banner: ReadSignal<Option<String>>,
    dark_mode: ReadSignal<bool>,
    sidebar_open: ReadSignal<bool>,
    on_toggle_sidebar: Callback<()>,
    on_open_settings: Callback<()>,
    on_send_message: Callback<String>,
    on_open_artifact: Callback<CodeArtifact>,
) -> impl IntoView {
    let starters: Vec<(&'static str, &'static str, &'static str)> = vec![
        (
            "Build a Live Artifact",
            "Create a single-file interactive HTML/CSS/JS Pomodoro timer with a warm minimalist design.",
            "Interactive HTML/CSS/JS preview",
        ),
        (
            "Generate an Image",
            "/generate-image minimalist architectural library bathed in golden hour light, editorial photography",
            "DALL-E 3 / Flux / Imagen",
        ),
        (
            "Create a PDF Report",
            "/make-pdf Rust WebAssembly Architecture Overview",
            "Pure-Rust PDF compilation",
        ),
        (
            "Code & Reasoning",
            "Explain Rust ownership and lifetimes with a clear practical example using structs and slices.",
            "Syntax-highlighted with syntect",
        ),
    ];

    view! {
        <section class="chat-main">
            <header class="chat-header">
                <div class="header-left">
                    <button
                        class="icon-btn"
                        title="Toggle sidebar"
                        on:click=move |_| on_toggle_sidebar.call(())
                    >
                        {move || if sidebar_open.get() { "◧" } else { "☰" }}
                    </button>
                    <h1 class="chat-title">{chat_title}</h1>
                </div>
                <div class="header-right">
                    <button
                        class="header-settings-btn"
                        title="Configure AI provider & API key"
                        on:click=move |_| on_open_settings.call(())
                    >
                        "⚙ Settings"
                    </button>
                    <div class="header-badge">"100% Rust"</div>
                </div>
            </header>

            <Show when=move || error_banner.get().is_some()>
                <div class="error-banner">
                    {move || error_banner.get().unwrap_or_default()}
                </div>
            </Show>

            <div class="messages-scroll">
                <Show
                    when=move || !messages.get().is_empty() || is_streaming.get()
                    fallback=move || {
                        let cards = starters.clone();
                        view! {
                            <div class="welcome-screen">
                                <div class="welcome-emblem">"R"</div>
                                <h2 class="welcome-heading">"How can I help you today?"</h2>
                                <p class="welcome-sub">
                                    "Full-stack Rust AI workspace with real-time SSE streaming, syntax-highlighted Artifacts, image generation, and pure-Rust PDF exports."
                                </p>
                                <div class="starter-grid">
                                    {cards.into_iter().map(|(title, prompt, sub)| {
                                        let p = prompt.to_string();
                                        view! {
                                            <button
                                                class="starter-card"
                                                on:click=move |_| on_send_message.call(p.clone())
                                            >
                                                <span class="starter-title">{title}</span>
                                                <span class="starter-sub">{sub}</span>
                                            </button>
                                        }
                                    }).collect_view()}
                                </div>
                            </div>
                        }
                    }
                >
                    <div class="messages-inner">
                        <For
                            each=move || messages.get()
                            key=|m| m.id.clone()
                            children=move |msg| {
                                view! {
                                    <MessageBubble
                                        message=msg
                                        dark_mode=dark_mode
                                        on_open_artifact=on_open_artifact
                                    />
                                }
                            }
                        />

                        <Show when=move || is_streaming.get()>
                            <article class="message-row assistant streaming">
                                <div class="message-avatar">"AI"</div>
                                <div class="message-body">
                                    <Show when=move || streaming_status.get().is_some()>
                                        <div class="streaming-status">
                                            {move || streaming_status.get().unwrap_or_default()}
                                        </div>
                                    </Show>

                                    {move || {
                                        let txt = streaming_text.get();
                                        if txt.is_empty() {
                                            view! {
                                                <div class="typing-dots">
                                                    <span></span><span></span><span></span>
                                                </div>
                                            }.into_view()
                                        } else {
                                            let html = render_prose_html(&txt);
                                            view! {
                                                <div class="prose streaming-prose" inner_html=html></div>
                                            }.into_view()
                                        }
                                    }}
                                </div>
                            </article>
                        </Show>
                    </div>
                </Show>
            </div>

            <InputBox
                is_streaming=is_streaming
                on_send=on_send_message
            />
        </section>
    }
}
