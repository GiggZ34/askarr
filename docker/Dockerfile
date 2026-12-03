# Askarr server image. Build from the repository root:
#   docker build -f docker/Dockerfile -t askarr .
#
# Claude Code and Codex are added to this image with step 3 (agent).

FROM rust:1.100.1-slim-trixie AS build
WORKDIR /src/server
COPY server/ ./
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/server/target \
    cargo build --release --locked && cp target/release/askarr /usr/local/bin/askarr

FROM debian:trixie-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates tzdata \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 1000 --user-group --home-dir /data --no-create-home askarr \
    && mkdir /data && chown askarr:askarr /data
COPY --from=build /usr/local/bin/askarr /usr/local/bin/askarr
USER askarr
ENV ASKARR_DATA_DIR=/data
VOLUME /data
EXPOSE 5056
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s CMD ["askarr", "healthcheck"]
ENTRYPOINT ["askarr"]
CMD ["serve"]
