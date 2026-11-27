# RustChat — 100% Rust Hostable AI Chatbot Website

A production-ready, hostable full-stack AI chatbot web application written entirely in Rust (Axum backend + Leptos WebAssembly frontend), styled with a Claude-inspired minimalist UI.

## Features

- **Real-time SSE Streaming**: Token-by-token responses via Server-Sent Events (`/api/chat/stream`) and SQLite persistence (`sqlx`).
- **Syntax Highlighting & Live Artifacts**: Server-side Rust `syntect` highlighting (`/api/highlight`), one-click Copy Code, and a split-screen **Artifacts** panel with live sandboxed `<iframe>` previews for HTML/CSS/JS/SVG.
- **Pure-Rust PDF Generation**: `pulldown-cmark` + `printpdf` compiles responses or `/make-pdf` reports into downloadable `.pdf` files (`/api/pdf`).
- **AI Image Generation**: Supports `/generate-image` and natural tool-calling via OpenAI DALL-E 3, Flux, or Gemini Imagen.
- **Host-Ready Settings (BYOK + Server Keys)**:
  - Works out-of-the-box with server environment keys (`LLM_API_KEY`, `IMAGE_API_KEY`).
  - Also includes an in-app **⚙ Settings** modal so visitors can supply their own OpenAI-compatible, Anthropic, or Gemini keys stored only in browser `localStorage` (toggleable via `ALLOW_CLIENT_API_KEYS`).
- **Cloud-Ready Binding & Health Check**: Automatically binds `0.0.0.0:$PORT` and exposes `GET /api/health` + `GET /api/config`.

---

## Option A: Deploy with Docker / Docker Compose (Any VPS)

```bash
cp .env.example .env
# Edit .env and set LLM_API_KEY (and optional IMAGE_API_KEY)
docker compose up -d --build
```

The server listens on `http://0.0.0.0:3000` with persistent SQLite, generated images, and PDFs stored in `./data`.

> **Reverse Proxy Tip (Nginx / Caddy):** For Caddy, SSE works out of the box (`reverse_proxy localhost:3000`). For Nginx, set `proxy_buffering off;` on `/api/chat/stream` so tokens stream smoothly without buffering.

---

## Option B: Deploy to Render (Blueprint)

1. Push this folder to a GitHub repository.
2. In Render, choose **New + -> Blueprint** and select the repo (`render.yaml` is preconfigured with Docker, `/app/data` persistent disk, and `/api/health`).
3. Set `LLM_API_KEY` (and optionally `IMAGE_API_KEY`) in the Render Environment tab.

---

## Option C: Deploy to Fly.io

```bash
fly launch --no-deploy
fly volumes create rustchat_data --size 1 --region iad
fly secrets set LLM_API_KEY=your-key-here IMAGE_API_KEY=your-key-here
fly deploy
```

---

## Option D: Deploy to Railway

1. Push this folder to GitHub and create a new Railway project from the repository (`railway.json` + `Dockerfile` are preconfigured).
2. Add a persistent volume mounted at `/app/data` and set `LLM_API_KEY` in Railway Variables.

---

## Option E: Local Development

```bash
rustup target add wasm32-unknown-unknown
cargo install cargo-leptos
cp .env.example .env
cargo leptos watch
```
Open `http://127.0.0.1:3000`.
