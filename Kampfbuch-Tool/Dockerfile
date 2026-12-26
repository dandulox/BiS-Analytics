# Kampfbuch – Web-Version für den vServer (nur kampfbuch-server, keine Spieldateien)
FROM rust:1-slim AS bau
WORKDIR /bau
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY web ./web
RUN cargo build --release --bin kampfbuch-server

FROM debian:bookworm-slim
RUN useradd --system --uid 10001 kampfbuch && mkdir -p /daten && chown kampfbuch /daten
COPY --from=bau /bau/target/release/kampfbuch-server /usr/local/bin/kampfbuch-server
USER kampfbuch
ENV KAMPFBUCH_PORT=8080 KAMPFBUCH_BIND=0.0.0.0 KAMPFBUCH_DATEN=/daten
VOLUME /daten
EXPOSE 8080
CMD ["kampfbuch-server"]
