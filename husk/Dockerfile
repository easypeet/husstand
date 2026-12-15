FROM rust:1-alpine AS build
WORKDIR /src
RUN apk add --no-cache musl-dev gcc
# Avhengighetene bygges først, så oppdateringer går raskt.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && cargo build --release --locked && rm -rf src
COPY src src
COPY dist dist
COPY icon.png ./
RUN touch src/main.rs && cargo build --release --locked

FROM alpine:3.22
RUN apk add --no-cache tzdata curl jq
COPY --from=build /src/target/release/husk /usr/bin/husk
COPY run.sh /run.sh
CMD ["/run.sh"]
LABEL io.hass.type="app" io.hass.version="0.1.0" io.hass.arch="aarch64|amd64"
