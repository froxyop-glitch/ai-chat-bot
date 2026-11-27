use leptos::*;

#[component]
pub fn InputBox(
    is_streaming: ReadSignal<bool>,
    on_send: Callback<String>,
) -> impl IntoView {
    let (draft, set_draft) = create_signal(String::new());

    let submit = move || {
        let text = draft.get();
        if text.trim().is_empty() || is_streaming.get() {
            return;
        }
        set_draft.set(String::new());
        on_send.call(text);
    };

    let on_keydown = move |ev: ev::KeyboardEvent| {
        if ev.key() == "Enter" && !ev.shift_key() {
            ev.prevent_default();
            submit();
        }
    };

    let insert_prefix = move |prefix: &'static str| {
        set_draft.update(|cur| {
            if !cur.starts_with(prefix) {
                *cur = format!("{}{}", prefix, cur);
            }
        });
    };

    view! {
        <div class="composer-container">
            <div class="composer-box">
                <textarea
                    class="composer-textarea"
                    placeholder="Message RustChat... (Try /generate-image, /make-pdf, or ask for HTML/code)"
                    rows="2"
                    prop:value=draft
                    disabled=move || is_streaming.get()
                    on:input=move |ev| set_draft.set(event_target_value(&ev))
                    on:keydown=on_keydown
                ></textarea>

                <div class="composer-footer">
                    <div class="composer-tools">
                        <button
                            type="button"
                            class="tool-chip"
                            title="Generate an image with AI"
                            on:click=move |_| insert_prefix("/generate-image ")
                        >
                            "✦ Image"
                        </button>
                        <button
                            type="button"
                            class="tool-chip"
                            title="Create a structured PDF report"
                            on:click=move |_| insert_prefix("/make-pdf ")
                        >
                            "▤ PDF Report"
                        </button>
                    </div>

                    <button
                        type="button"
                        class="send-btn"
                        disabled=move || is_streaming.get() || draft.get().trim().is_empty()
                        on:click=move |_| submit()
                    >
                        {move || if is_streaming.get() { "Thinking..." } else { "Send ↑" }}
                    </button>
                </div>
            </div>
            <p class="composer-hint">
                "Enter to send • Shift+Enter for new line • 100% Rust (Axum + Leptos WASM + SQLite)"
            </p>
        </div>
    }
}
