# RustChat — Hostable Rust AI Chatbot (Netlify + Docker/PaaS)

A production-ready, hostable AI chatbot web application built with **Rust + Leptos WebAssembly**, styled with a Claude-inspired minimalist UI.

It supports **two deployment modes** from the same codebase:
1. **Netlify (Static WASM + Edge Functions)** — Compiles the full Leptos UI, `localStorage` persistence, syntax highlighting (`src/highlight_wasm.rs`), live HTML/SVG Artifacts, and pure-Rust PDF generation (`src/pdf_wasm.rs`) into WebAssembly via **Trunk**, paired with **Netlify Edge Functions** (`netlify/edge-functions/`) for zero-buffer real-time SSE token streaming.
2. **Docker / Render / Fly.io / Railway (Full-Stack Rust SSR + SQLite)** — Runs `axum` + `sqlx` SQLite + `printpdf` + `syntect` via `cargo-leptos`.

---

## Option 1: Deploy to Netlify (Recommended for Static + Edge)

1. Go to [app.netlify.com](https://app.netlify.com/) → **Add new site** → **Import an existing project**.
2. Connect GitHub and select `froxyop-glitch/ai-chat-bot`.
3. Netlify automatically detects `netlify.toml`:
   - **Build command**: `bash scripts/netlify-build.sh` (installs `rustup` + `wasm32-unknown-unknown` + `trunk` and runs `trunk build --release`)
   - **Publish directory**: `dist`
   - **Edge Functions**: `/api/chat/stream`, `/api/config`, `/api/health`
4. Optional Environment Variables in **Site configuration → Environment variables**:
   - `LLM_PROVIDER` (`openai`, `anthropic`, or `gemini`)
   - `LLM_MODEL` (e.g. `gpt-4o-mini`, `claude-3-5-sonnet-latest`, `gemini-2.5-flash`)
   - `LLM_API_KEY` (your API key; or leave unset and let visitors enter their own key in **⚙ Settings**)
   - `IMAGE_API_KEY` (optional, defaults to `LLM_API_KEY`)
   - `ALLOW_CLIENT_API_KEYS` (`true` by default)
5. Click **Deploy site**!

---

## Option 2: Deploy Full-Stack Rust SSR + SQLite (Docker / Render / Fly.io / Railway)

- **Docker Compose**:
  ```bash
  cp .env.example .env
  docker compose up -d --build
  ```
- **Render**: Connect repo with `render.yaml`.
- **Fly.io**: `fly launch --no-deploy && fly volumes create rustchat_data --size 1 && fly deploy`
- **Railway**: Connect repo with `railway.json`.

---

## Local Development

- **Netlify/WASM CSR mode (with Trunk)**:
  ```bash
  rustup target add wasm32-unknown-unknown
  cargo install trunk
  trunk serve
  ```
- **Full-Stack Axum SSR mode (with cargo-leptos)**:
  ```bash
  rustup target add wasm32-unknown-unknown
  cargo install cargo-leptos
  cp .env.example .env
  cargo leptos watch
  ```
