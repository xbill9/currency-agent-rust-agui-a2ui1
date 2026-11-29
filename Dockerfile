# Build stage
FROM rust:1-slim-bookworm AS builder
RUN apt-get update && apt-get install -y pkg-config libssl-dev && rm -rf /var/lib/apt/lists/*
WORKDIR /usr/src/currency-agent
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY tests ./tests
RUN cargo build --release --bin currency-agent

# Run stage
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y ca-certificates libssl3 && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=builder /usr/src/currency-agent/target/release/currency-agent /app/currency-agent
# Cloud Run sets PORT; the agent defaults to 10000 without it.
EXPOSE 8080
CMD ["/app/currency-agent"]
