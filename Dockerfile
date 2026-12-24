FROM oven/bun:1 AS web
WORKDIR /web
COPY web/package.json web/bun.lock ./
RUN bun install --frozen-lockfile
COPY web/ ./
RUN bun run build

FROM rust:1.100-slim-trixie AS api
WORKDIR /api
COPY backend/Cargo.toml backend/Cargo.lock ./
# Kutubxonalar alohida qatlamda: kod o'zgarsa, ular qayta yig'ilmaydi.
RUN mkdir src && echo 'fn main() {}' > src/main.rs && touch src/lib.rs && cargo build --release --locked && rm -r src
COPY backend/src ./src
RUN touch src/main.rs src/lib.rs && cargo build --release --locked

FROM debian:trixie-slim
RUN useradd --system --no-create-home crm
COPY --from=api /api/target/release/crm /usr/local/bin/crm
COPY --from=web /web/dist /web
ENV WEB_DIR=/web LISTEN=0.0.0.0:8080
USER crm
EXPOSE 8080
# Ko'tarilayotganda har soniyada, keyin siyrak: har tekshiruv serverda yangi jarayon ochadi.
HEALTHCHECK --interval=30s --start-interval=1s --timeout=3s --start-period=90s --retries=3 \
  CMD ["bash", "-c", "exec 3<>/dev/tcp/127.0.0.1/8080 && printf 'GET /api/health/ready HTTP/1.0\\r\\n\\r\\n' >&3 && head -1 <&3 | grep -q ' 200'"]
ENTRYPOINT ["crm"]
CMD ["api"]
