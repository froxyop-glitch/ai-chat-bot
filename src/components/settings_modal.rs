use crate::components::browser_utils::wasm;
use crate::models::{ClientAiConfig, PublicServerConfig};
use leptos::*;

#[component]
pub fn SettingsModal(
    open: ReadSignal<bool>,
    server_config: ReadSignal<Option<PublicServerConfig>>,
    client_config: ReadSignal<ClientAiConfig>,
    on_save: Callback<ClientAiConfig>,
    on_close: Callback<()>,
) -> impl IntoView {
    let (provider, set_provider) = create_signal(String::from("openai"));
    let (model, set_model) = create_signal(String::new());
    let (api_key, set_api_key) = create_signal(String::new());
    let (api_url, set_api_url) = create_signal(String::new());
    let (image_provider, set_image_provider) = create_signal(String::from("openai"));
    let (image_api_key, set_image_api_key) = create_signal(String::new());

    create_effect(move |_| {
        if open.get() {
            let cur = client_config.get_untracked();
            let srv = server_config.get_untracked();
            set_provider.set(
                cur.provider
                    .clone()
                    .or_else(|| srv.as_ref().map(|s| s.default_provider.clone()))
                    .unwrap_or_else(|| "openai".to_string()),
            );
            set_model.set(cur.model.clone().unwrap_or_default());
            set_api_key.set(cur.api_key.clone().unwrap_or_default());
            set_api_url.set(cur.api_url.clone().unwrap_or_default());
            set_image_provider.set(cur.image_provider.clone().unwrap_or_else(|| "openai".to_string()));
            set_image_api_key.set(cur.image_api_key.clone().unwrap_or_default());
        }
    });

    let save_handler = move |_| {
        let opt = |s: String| {
            let trimmed = s.trim().to_string();
            if trimmed.is_empty() { None } else { Some(trimmed) }
        };
        let next = ClientAiConfig {
            provider: opt(provider.get()),
            model: opt(model.get()),
            api_key: opt(api_key.get()),
            api_url: opt(api_url.get()),
            image_provider: opt(image_provider.get()),
            image_api_key: opt(image_api_key.get()),
        };
        wasm::save_client_config(&next);
        on_save.call(next);
        on_close.call(());
    };

    let clear_handler = move |_| {
        let cleared = ClientAiConfig::default();
        wasm::save_client_config(&cleared);
        on_save.call(cleared);
        on_close.call(());
    };

    view! {
        <Show when=move || open.get()>
            <div class="modal-backdrop" on:click=move |_| on_close.call(())>
                <div class="modal-card" on:click=move |ev| ev.stop_propagation()>
                    <header class="modal-header">
                        <div>
                            <h2 class="modal-title">"Workspace AI Settings"</h2>
                            <p class="modal-sub">
                                "Configure your own API keys in browser storage or use the hosted server defaults."
                            </p>
                        </div>
                        <button class="artifact-close-btn" on:click=move |_| on_close.call(())>
                            "×"
                        </button>
                    </header>

                    <div class="modal-status-row">
                        {move || {
                            match server_config.get() {
                                Some(sc) if sc.server_llm_configured => view! {
                                    <span class="status-pill ok">
                                        {format!("Hosted Server Key Active ({} / {})", sc.default_provider, sc.default_model)}
                                    </span>
                                }.into_view(),
                                Some(_) => view! {
                                    <span class="status-pill warn">
                                        "No Server Key Set — Enter Your Key Below"
                                    </span>
                                }.into_view(),
                                None => view! {
                                    <span class="status-pill">"Checking server configuration..."</span>
                                }.into_view(),
                            }
                        }}
                    </div>

                    <div class="modal-form">
                        <label class="form-field">
                            <span>"LLM Provider"</span>
                            <select
                                prop:value=provider
                                on:change=move |ev| set_provider.set(event_target_value(&ev))
                            >
                                <option value="openai">"OpenAI-Compatible (OpenAI, Groq, OpenRouter, Ollama)"</option>
                                <option value="anthropic">"Anthropic (Claude)"</option>
                                <option value="gemini">"Google Gemini"</option>
                            </select>
                        </label>

                        <label class="form-field">
                            <span>"Model (optional override)"</span>
                            <input
                                type="text"
                                placeholder="e.g. gpt-4o-mini, claude-3-5-sonnet-latest, gemini-2.5-flash"
                                prop:value=model
                                on:input=move |ev| set_model.set(event_target_value(&ev))
                            />
                        </label>

                        <label class="form-field">
                            <span>"LLM API Key (stored only in this browser)"</span>
                            <input
                                type="password"
                                placeholder="sk-... or AIza... (leave blank to use server key)"
                                prop:value=api_key
                                on:input=move |ev| set_api_key.set(event_target_value(&ev))
                            />
                        </label>

                        <label class="form-field">
                            <span>"Custom Endpoint URL (optional)"</span>
                            <input
                                type="text"
                                placeholder="https://api.openai.com/v1/chat/completions"
                                prop:value=api_url
                                on:input=move |ev| set_api_url.set(event_target_value(&ev))
                            />
                        </label>

                        <div class="form-row-2">
                            <label class="form-field">
                                <span>"Image Provider"</span>
                                <select
                                    prop:value=image_provider
                                    on:change=move |ev| set_image_provider.set(event_target_value(&ev))
                                >
                                    <option value="openai">"OpenAI (DALL-E 3)"</option>
                                    <option value="flux">"Flux (Together / BFL)"</option>
                                    <option value="gemini">"Google Imagen"</option>
                                </select>
                            </label>

                            <label class="form-field">
                                <span>"Image API Key (optional)"</span>
                                <input
                                    type="password"
                                    placeholder="Defaults to LLM API Key"
                                    prop:value=image_api_key
                                    on:input=move |ev| set_image_api_key.set(event_target_value(&ev))
                                />
                            </label>
                        </div>
                    </div>

                    <footer class="modal-footer">
                        <button class="code-btn" on:click=clear_handler>"Reset to Server Defaults"</button>
                        <button class="send-btn" on:click=save_handler>"Save Settings"</button>
                    </footer>
                </div>
            </div>
        </Show>
    }
}
