# Imagen única para los binarios Rust del workspace (ingest, mcp, agent).
# Se elige el binario con el build arg BIN.
FROM rust:1 AS build
ARG BIN
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY ingest ingest
COPY mcp mcp
COPY agent agent
RUN cargo build --release -p ${BIN}

FROM debian:bookworm-slim
ARG BIN
COPY --from=build /app/target/release/${BIN} /usr/local/bin/app
ENTRYPOINT ["/usr/local/bin/app"]
