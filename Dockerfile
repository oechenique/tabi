# Imagen única con los binarios Rust del workspace (ingest, mcp y agent).
# Van juntos porque el agente levanta mcp como proceso hijo y lo busca en su misma carpeta.
# docker-compose.yml elige cuál corre cada servicio con entrypoint.
FROM rust:1-bookworm AS build
# Opcional: menos compilaciones en paralelo si Docker tiene poca memoria (DuckDB pide mucha).
# docker compose build --build-arg CARGO_BUILD_JOBS=2
ARG CARGO_BUILD_JOBS
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY ingest ingest
COPY mcp mcp
COPY agent agent
# Las cachés evitan recompilar DuckDB en cada build. target queda fuera de la imagen: se copian los binarios.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/app/target \
    cargo build --release --locked -p ingest -p mcp -p agent \
    && mkdir /salida \
    && cp target/release/ingest target/release/mcp target/release/agent /salida/

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*
COPY --from=build /salida/ /usr/local/bin/
CMD ["agent", "serve"]
