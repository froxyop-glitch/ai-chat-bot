pub mod app;
pub mod components;
pub mod models;

#[cfg(feature = "ssr")]
pub mod ai_service;
#[cfg(feature = "ssr")]
pub mod highlight_service;
#[cfg(feature = "ssr")]
pub mod image_service;
#[cfg(feature = "ssr")]
pub mod pdf_service;

#[cfg(feature = "csr")]
pub mod highlight_wasm;
#[cfg(feature = "csr")]
pub mod pdf_wasm;

#[cfg(feature = "hydrate")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn hydrate() {
    use crate::app::App;
    console_error_panic_hook::set_once();
    leptos::mount_to_body(App);
}
