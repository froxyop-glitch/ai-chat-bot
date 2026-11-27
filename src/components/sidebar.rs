use crate::models::ChatSession;
use leptos::*;

#[component]
pub fn Sidebar(
    chats: ReadSignal<Vec<ChatSession>>,
    active_chat_id: ReadSignal<Option<String>>,
    dark_mode: ReadSignal<bool>,
    sidebar_open: ReadSignal<bool>,
    on_new_chat: Callback<()>,
    on_select_chat: Callback<String>,
    on_delete_chat: Callback<String>,
    on_toggle_dark: Callback<()>,
    on_open_settings: Callback<()>,
) -> impl IntoView {
    let (search_query, set_search_query) = create_signal(String::new());

    let filtered_chats = move || {
        let q = search_query.get().trim().to_lowercase();
        chats
            .get()
            .into_iter()
            .filter(|c| q.is_empty() || c.title.to_lowercase().contains(&q))
            .collect::<Vec<_>>()
    };

    view! {
        <aside class=move || {
            if sidebar_open.get() { "sidebar open" } else { "sidebar collapsed" }
        }>
            <div class="sidebar-header">
                <div class="brand">
                    <span class="brand-mark">"R"</span>
                    <div class="brand-text">
                        <span class="brand-title">"RustChat"</span>
                        <span class="brand-subtitle">"Pure Rust • WASM"</span>
                    </div>
                </div>
                <button
                    class="new-chat-btn"
                    title="Start a new conversation"
                    on:click=move |_| on_new_chat.call(())
                >
                    "+ New Chat"
                </button>
            </div>

            <div class="sidebar-search">
                <input
                    type="text"
                    placeholder="Search conversations..."
                    prop:value=search_query
                    on:input=move |ev| set_search_query.set(event_target_value(&ev))
                />
            </div>

            <div class="sidebar-section-label">"Recent Chats"</div>

            <nav class="chat-list">
                <For
                    each=filtered_chats
                    key=|chat| format!("{}:{}", chat.id, chat.title)
                    children=move |chat| {
                        let chat_id_select = chat.id.clone();
                        let chat_id_delete = chat.id.clone();
                        let chat_id_active = chat.id.clone();
                        let title = chat.title.clone();

                        view! {
                            <div
                                class=move || {
                                    if active_chat_id.get().as_deref() == Some(chat_id_active.as_str()) {
                                        "chat-item active"
                                    } else {
                                        "chat-item"
                                    }
                                }
                                on:click=move |_| on_select_chat.call(chat_id_select.clone())
                            >
                                <span class="chat-item-title">{title}</span>
                                <button
                                    class="chat-delete-btn"
                                    title="Delete chat"
                                    on:click=move |ev| {
                                        ev.stop_propagation();
                                        on_delete_chat.call(chat_id_delete.clone());
                                    }
                                >
                                    "×"
                                </button>
                            </div>
                        }
                    }
                />
            </nav>

            <div class="sidebar-footer">
                <button
                    class="theme-toggle-btn"
                    on:click=move |_| on_open_settings.call(())
                >
                    <span>"⚙ AI Settings"</span>
                </button>
                <button
                    class="theme-toggle-btn"
                    on:click=move |_| on_toggle_dark.call(())
                >
                    <span>{move || if dark_mode.get() { "☀ Light Mode" } else { "☾ Dark Mode" }}</span>
                </button>
            </div>
        </aside>
    }
}
