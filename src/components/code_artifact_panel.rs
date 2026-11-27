use crate::components::browser_utils::wasm;
use crate::models::CodeArtifact;
use leptos::*;

#[component]
pub fn CodeArtifactPanel(
    artifact: ReadSignal<Option<CodeArtifact>>,
    dark_mode: ReadSignal<bool>,
    on_close: Callback<()>,
) -> impl IntoView {
    let (active_tab, set_active_tab) = create_signal("preview");
    let (highlighted_html, set_highlighted_html) = create_signal::<Option<String>>(None);
    let (copied, set_copied) = create_signal(false);

    create_effect(move |_| {
        let dark = dark_mode.get();
        if let Some(art) = artifact.get() {
            if art.is_previewable {
                set_active_tab.set("preview");
            } else {
                set_active_tab.set("code");
            }
            set_copied.set(false);
            let code = art.code.clone();
            let lang = art.language.clone();
            spawn_local(async move {
                if let Some(html) = wasm::fetch_highlighted_code(code, lang, dark).await {
                    set_highlighted_html.set(Some(html));
                }
            });
        }
    });

    view! {
        <Show when=move || artifact.get().is_some()>
            <aside class="artifact-panel">
                {move || {
                    let Some(art) = artifact.get() else {
                        return ().into_view();
                    };
                    let code_for_copy = art.code.clone();
                    let code_for_dl = art.code.clone();
                    let ext = match art.language.to_lowercase().as_str() {
                        "html" | "htm" => "html",
                        "svg" => "svg",
                        "rust" | "rs" => "rs",
                        "python" | "py" => "py",
                        "javascript" | "js" => "js",
                        "typescript" | "ts" => "ts",
                        "css" => "css",
                        _ => "txt",
                    };
                    let dl_filename = format!("artifact.{}", ext);

                    view! {
                        <div class="artifact-inner">
                            <header class="artifact-header">
                                <div class="artifact-title-group">
                                    <span class="artifact-badge">{art.language.to_uppercase()}</span>
                                    <h3 class="artifact-title">{art.title.clone()}</h3>
                                </div>
                                <button
                                    class="artifact-close-btn"
                                    title="Close Artifact panel"
                                    on:click=move |_| on_close.call(())
                                >
                                    "×"
                                </button>
                            </header>

                            <div class="artifact-toolbar">
                                <div class="artifact-tabs">
                                    {if art.is_previewable {
                                        view! {
                                            <button
                                                class=move || if active_tab.get() == "preview" { "tab-btn active" } else { "tab-btn" }
                                                on:click=move |_| set_active_tab.set("preview")
                                            >
                                                "Preview"
                                            </button>
                                        }.into_view()
                                    } else {
                                        ().into_view()
                                    }}
                                    <button
                                        class=move || if active_tab.get() == "code" { "tab-btn active" } else { "tab-btn" }
                                        on:click=move |_| set_active_tab.set("code")
                                    >
                                        "Code"
                                    </button>
                                </div>

                                <div class="artifact-actions">
                                    <button
                                        class="code-btn"
                                        on:click=move |_| {
                                            wasm::copy_to_clipboard(&code_for_copy);
                                            set_copied.set(true);
                                        }
                                    >
                                        {move || if copied.get() { "Copied ✓" } else { "Copy" }}
                                    </button>
                                    <button
                                        class="code-btn"
                                        on:click=move |_| {
                                            wasm::trigger_text_download(&code_for_dl, &dl_filename);
                                        }
                                    >
                                        "Download"
                                    </button>
                                </div>
                            </div>

                            <div class="artifact-content">
                                {move || {
                                    if art.is_previewable && active_tab.get() == "preview" {
                                        view! {
                                            <iframe
                                                class="artifact-iframe"
                                                sandbox="allow-scripts"
                                                srcdoc=art.code.clone()
                                            ></iframe>
                                        }.into_view()
                                    } else {
                                        match highlighted_html.get() {
                                            Some(html) => view! {
                                                <div class="artifact-code-view syntect-wrap" inner_html=html></div>
                                            }.into_view(),
                                            None => view! {
                                                <pre class="artifact-code-view"><code>{art.code.clone()}</code></pre>
                                            }.into_view(),
                                        }
                                    }
                                }}
                            </div>
                        </div>
                    }.into_view()
                }}
            </aside>
        </Show>
    }
}
