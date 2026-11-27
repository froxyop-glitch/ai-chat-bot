use crate::components::browser_utils::{
    render_prose_html, split_markdown_segments, wasm, MessageSegment,
};
use crate::models::{CodeArtifact, Message};
use leptos::*;

#[component]
pub fn MessageBubble(
    message: Message,
    dark_mode: ReadSignal<bool>,
    on_open_artifact: Callback<CodeArtifact>,
) -> impl IntoView {
    let is_user = message.role == "user";
    let (copied_msg, set_copied_msg) = create_signal(false);
    let (exporting_pdf, set_exporting_pdf) = create_signal(false);

    let msg_content_for_copy = message.content.clone();
    let msg_content_for_pdf = message.content.clone();
    let msg_id_base = message.id.clone();

    let segments = split_markdown_segments(&message.content);

    let copy_whole_message = move |_| {
        wasm::copy_to_clipboard(&msg_content_for_copy);
        set_copied_msg.set(true);
    };

    let export_message_pdf = move |_| {
        let md = msg_content_for_pdf.clone();
        set_exporting_pdf.set(true);
        spawn_local(async move {
            let _ = wasm::download_pdf("AI Assistant Response".to_string(), md).await;
            set_exporting_pdf.set(false);
        });
    };

    let image_url = message.image_url.clone();
    let pdf_url = message.pdf_url.clone();
    let pdf_title = message
        .pdf_title
        .clone()
        .unwrap_or_else(|| "Generated Document.pdf".to_string());

    view! {
        <article class=if is_user { "message-row user" } else { "message-row assistant" }>
            <div class="message-avatar">
                {if is_user { "You" } else { "AI" }}
            </div>

            <div class="message-body">
                {segments
                    .into_iter()
                    .enumerate()
                    .map(|(idx, seg)| match seg {
                        MessageSegment::Prose(text) => {
                            let html = render_prose_html(&text);
                            view! {
                                <div class="prose" inner_html=html></div>
                            }
                            .into_view()
                        }
                        MessageSegment::Code { language, code } => {
                            let artifact_id = format!("{}-{}", msg_id_base, idx);
                            view! {
                                <CodeBlockCard
                                    artifact_id=artifact_id
                                    language=language
                                    code=code
                                    dark_mode=dark_mode
                                    on_open_artifact=on_open_artifact
                                />
                            }
                            .into_view()
                        }
                    })
                    .collect_view()}

                {image_url.map(|url| {
                    let download_href = if url.starts_with("data:") || url.starts_with("blob:") {
                        url.clone()
                    } else {
                        format!("{}?download=1", url)
                    };
                    view! {
                        <div class="generated-image-card">
                            <img src=url.clone() alt="AI generated image" loading="lazy"/>
                            <div class="media-card-footer">
                                <span>"Generated Image"</span>
                                <a class="media-download-link" href=download_href download="generated-image.png">
                                    "Download PNG"
                                </a>
                            </div>
                        </div>
                    }
                })}

                {pdf_url.map(|url| {
                    let label = pdf_title.clone();
                    view! {
                        <div class="generated-pdf-card">
                            <div class="pdf-card-info">
                                <span class="pdf-badge">"PDF"</span>
                                <span class="pdf-name">{label}</span>
                            </div>
                            <a class="media-download-link" href=url download="report.pdf">
                                "Download PDF"
                            </a>
                        </div>
                    }
                })}

                {if !is_user {
                    view! {
                        <div class="message-actions">
                            <button class="action-pill" on:click=copy_whole_message>
                                {move || if copied_msg.get() { "Copied ✓" } else { "Copy" }}
                            </button>
                            <button
                                class="action-pill"
                                disabled=move || exporting_pdf.get()
                                on:click=export_message_pdf
                            >
                                {move || if exporting_pdf.get() { "Building PDF..." } else { "Export as PDF" }}
                            </button>
                        </div>
                    }
                    .into_view()
                } else {
                    ().into_view()
                }}
            </div>
        </article>
    }
}

#[component]
fn CodeBlockCard(
    artifact_id: String,
    language: String,
    code: String,
    dark_mode: ReadSignal<bool>,
    on_open_artifact: Callback<CodeArtifact>,
) -> impl IntoView {
    let (highlighted_html, set_highlighted_html) = create_signal::<Option<String>>(None);
    let (copied, set_copied) = create_signal(false);

    let code_for_hl = code.clone();
    let lang_for_hl = language.clone();
    create_effect(move |_| {
        let dark = dark_mode.get();
        let c = code_for_hl.clone();
        let l = lang_for_hl.clone();
        spawn_local(async move {
            if let Some(html) = wasm::fetch_highlighted_code(c, l, dark).await {
                set_highlighted_html.set(Some(html));
            }
        });
    });

    let code_for_copy = code.clone();
    let code_for_artifact = code.clone();
    let lang_for_artifact = language.clone();
    let is_previewable = CodeArtifact::supports_live_preview(&language);

    view! {
        <div class="code-card">
            <div class="code-card-header">
                <span class="code-lang">{language.clone()}</span>
                <div class="code-card-actions">
                    <button
                        class="code-btn"
                        on:click=move |_| {
                            let title = if is_previewable {
                                format!("Live {} Artifact", lang_for_artifact.to_uppercase())
                            } else {
                                format!("{} Code Artifact", lang_for_artifact.to_uppercase())
                            };
                            on_open_artifact.call(CodeArtifact {
                                id: artifact_id.clone(),
                                title,
                                language: lang_for_artifact.clone(),
                                code: code_for_artifact.clone(),
                                is_previewable,
                            });
                        }
                    >
                        {if is_previewable { "Live Preview ↗" } else { "Open Artifact ↗" }}
                    </button>
                    <button
                        class="code-btn"
                        on:click=move |_| {
                            wasm::copy_to_clipboard(&code_for_copy);
                            set_copied.set(true);
                        }
                    >
                        {move || if copied.get() { "Copied ✓" } else { "Copy Code" }}
                    </button>
                </div>
            </div>
            <div class="code-card-body">
                {move || match highlighted_html.get() {
                    Some(html) => view! { <div class="syntect-wrap" inner_html=html></div> }.into_view(),
                    None => view! { <pre class="fallback-pre"><code>{code.clone()}</code></pre> }.into_view(),
                }}
            </div>
        </div>
    }
}
