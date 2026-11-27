# syntax=docker/dockerfile:1

# ---- Stage 1: Build Full-Stack Rust + WASM Bundle ----
FROM rust:1.82-bookworm AS builder

RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config \
    libssl-dev \
    binaryen \
    curl \
    && rm -rf /var/lib/apt/lists/*

RUN rustup target add wasm32-unknown-unknown

# Install prebuilt cargo-leptos (fast) with fallback to cargo install
RUN curl -L --proto '=https' --tlsv1.2 -sSf https://raw.githubusercontent.com/cargo-bins/cargo-binstall/main/install-from-binstall-release.sh | bash \
    && cargo binstall -y cargo-leptos || cargo install --locked cargo-leptos

WORKDIR /app
COPY . .

RUN cargo leptos build --release

# ---- Stage 2: Minimal Production Runtime ----
FROM debian:bookworm-slim AS runtime

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    libssl3 \
    curl \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY --from=builder /app/target/release/rust-ai-chatbot /app/rust-ai-chatbot
COPY --from=builder /app/target/site /app/target/site
COPY --from=builder /app/Cargo.toml /app/Cargo.toml
COPY --from=builder /app/migrations /app/migrations

RUN mkdir -p /app/data/media /app/data/pdfs

ENV HOST="0.0.0.0"
ENV PORT="3000"
ENV LEPTOS_ENV="PROD"
ENV LEPTOS_SITE_ADDR="0.0.0.0:3000"
ENV LEPTOS_SITE_ROOT="target/site"
ENV DATABASE_URL="sqlite://data/chatbot.db?mode=rwc"
ENV ALLOW_CLIENT_API_KEYS="true"

EXPOSE 3000

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS http://127.0.0.1:${PORT}/api/health || exit 1

CMD ["/app/rust-ai-chatbot"]
