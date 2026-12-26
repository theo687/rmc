# Bauen direkt auf dem Pi (ARM64), beide Images sind multi-arch.
FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --locked

# Distroless: keine Shell, kein Paketmanager, läuft ohne Root.
FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /src/target/release/claude-matrix-bridge /usr/local/bin/claude-matrix-bridge
ENTRYPOINT ["/usr/local/bin/claude-matrix-bridge"]
