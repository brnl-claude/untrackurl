# syntax=docker/dockerfile:1
FROM rust:1-alpine AS build
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY build.rs ./
COPY rules ./rules
COPY CHANGELOG.md ./
COPY static ./static
COPY src ./src
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked \
 && cp target/release/untrackurl /untrackurl

# Static binary; distroless/static ships CA certificates for outbound TLS.
FROM gcr.io/distroless/static-debian12:nonroot
COPY --from=build /untrackurl /untrackurl
ENV PORT=8080
EXPOSE 8080
USER 65532:65532
ENTRYPOINT ["/untrackurl"]
