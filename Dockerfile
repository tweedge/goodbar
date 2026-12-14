# Build stage: a static binary linked against musl.
FROM rust:1.100.1-alpine@sha256:2f8c15e04967a212aa08ed42123f793030e0db65b3d5da840b54cc48ef4bd51b AS build
ARG TARGETARCH
RUN apk add --no-cache gcc musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY templates ./templates
RUN case "$TARGETARCH" in \
      amd64) TARGET=x86_64-unknown-linux-musl ;; \
      arm64) TARGET=aarch64-unknown-linux-musl ;; \
      *) echo "unsupported TARGETARCH: $TARGETARCH" >&2; exit 1 ;; \
    esac \
    && rustup target add "$TARGET" \
    && cargo build --release --locked --target "$TARGET" \
    && cp "target/$TARGET/release/goodbar" /goodbar

# Runtime stage: scratch - the static binary and nothing else. No shell, no
# package manager, no libc, and no certificate store: the TLS roots the online
# checks need are compiled into the binary.
FROM scratch
COPY --from=build /goodbar /goodbar
USER 65532:65532
ENTRYPOINT ["/goodbar"]
