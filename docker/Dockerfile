# Askarr server image. Build from the repository root:
#   docker build -f docker/Dockerfile -t askarr .
#
# It holds the server and the two agent programs, Claude Code and Codex, each at a fixed
# version. The programs run as a second user, `agent`, which cannot read the database
# or the master key (docs/conception/07-securite.md, section 6).

FROM rust:1.100.1-slim-trixie@sha256:391b75c3f92c9be38199a8c5b93a4e05394f1b33e288aac99f327706f918a578 AS build
WORKDIR /src/server
COPY server/ ./
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/server/target \
    cargo build --release --locked && cp target/release/askarr /usr/local/bin/askarr

# The agent programs, as their publishers ship them: binaries only, no Node.
FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0 AS programs
ARG TARGETARCH
ARG CLAUDE_CODE_VERSION=2.1.330
ARG CODEX_VERSION=0.173.0
# Checksums of Claude Code's binary, from the manifest published with this version.
ARG CLAUDE_CODE_SHA256_AMD64=f390eaa0814e6a1bff74cbb47acb74cb9c89d30ced809fe0af5af00c7bfe8ebb
ARG CLAUDE_CODE_SHA256_ARM64=6016f90cac783e367fb1aa97c768a2efb94a0128a5b46b70fb3d8fcbbd9dd444
# Checksums of Codex's archives, as published with its release: the program, and the
# helper through which the model calls tools. Without the helper, every tool call fails.
ARG CODEX_SHA256_AMD64=9f2e6e3cc1979d74c262aab702db9c1140d3c7480594e7bc02955544ccd24619
ARG CODEX_SHA256_ARM64=a85c2cbc13783d191e1828c2474e86099a6d9350dddff42aa5fd88b6d07c39cc
ARG CODEX_HOST_SHA256_AMD64=637c7ff464ad1fc2bc5f21cafb4ceef4a638f9d247f762b754d295bb10faa61d
ARG CODEX_HOST_SHA256_ARM64=7cfb7a5aa5d80639a0986cb1b4efc12c73468aaf5cf8dbf381c4c1badb60305b
SHELL ["/bin/bash", "-o", "pipefail", "-c"]
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/*
# Claude Code: its installer checks what it downloads against the publisher's manifest,
# fetched from the same place. The checksum written here does not move with that place.
RUN case "$TARGETARCH" in \
      amd64) sum="$CLAUDE_CODE_SHA256_AMD64" ;; \
      arm64) sum="$CLAUDE_CODE_SHA256_ARM64" ;; \
      *) echo "no Claude Code binary for $TARGETARCH" >&2; exit 1 ;; \
    esac \
    && curl -fsSL https://claude.ai/install.sh | bash -s -- "$CLAUDE_CODE_VERSION" \
    && install -m 755 "$(readlink -f /root/.local/bin/claude)" /usr/local/bin/claude \
    && echo "${sum}  /usr/local/bin/claude" | sha256sum -c - \
    && claude --version | grep -F "$CLAUDE_CODE_VERSION"
RUN case "$TARGETARCH" in \
      amd64) arch=x86_64; sum="$CODEX_SHA256_AMD64"; host_sum="$CODEX_HOST_SHA256_AMD64" ;; \
      arm64) arch=aarch64; sum="$CODEX_SHA256_ARM64"; host_sum="$CODEX_HOST_SHA256_ARM64" ;; \
      *) echo "no Codex binary for $TARGETARCH" >&2; exit 1 ;; \
    esac \
    && release="https://github.com/openai/codex/releases/download/rust-v${CODEX_VERSION}" \
    && curl -fsSL -o /tmp/codex.tar.gz "${release}/codex-${arch}-unknown-linux-musl.tar.gz" \
    && curl -fsSL -o /tmp/host.tar.gz "${release}/codex-code-mode-host-${arch}-unknown-linux-musl.tar.gz" \
    && printf '%s  %s\n' "$sum" /tmp/codex.tar.gz "$host_sum" /tmp/host.tar.gz | sha256sum -c - \
    && tar -xzf /tmp/codex.tar.gz -C /tmp && tar -xzf /tmp/host.tar.gz -C /tmp \
    && install -m 755 "/tmp/codex-${arch}-unknown-linux-musl" /usr/local/bin/codex \
    && install -m 755 "/tmp/codex-code-mode-host-${arch}-unknown-linux-musl" /usr/local/bin/codex-code-mode-host \
    && rm -f /tmp/*.tar.gz /tmp/codex-* \
    && codex --version | grep -F "$CODEX_VERSION"

FROM debian:trixie-slim@sha256:8aa5a7bf5a1955bddbe7d74fcdd0b91ab30e74362a8b73af672b0481b35b44a0
# `askarr` runs the server; `agent` runs the agent programs and owns only its folders
# under /data/providers. The server is in the group of `agent` to hand it the files of
# a turn.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates tzdata libcap2-bin \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 1001 agent \
    && useradd --system --uid 1001 --gid agent --home-dir /data/providers/home --no-create-home agent \
    && useradd --system --uid 1000 --user-group --groups agent --home-dir /data --no-create-home askarr \
    && mkdir /data && chown askarr:askarr /data
COPY --from=programs /usr/local/bin/claude /usr/local/bin/codex /usr/local/bin/codex-code-mode-host /usr/local/bin/
COPY --from=build /usr/local/bin/askarr /usr/local/bin/askarr
# Allowed, not active: the server switches them on itself to start and stop a program
# as `agent`, and still starts in a container that drops them.
RUN setcap cap_setuid,cap_setgid,cap_kill+p /usr/local/bin/askarr
USER askarr
ENV ASKARR_DATA_DIR=/data \
    ASKARR_AGENT_USER=agent \
    CLAUDE_CONFIG_DIR=/data/providers/claude \
    CLAUDE_CODE_TMPDIR=/data/providers/claude/tmp \
    DISABLE_AUTOUPDATER=1
VOLUME /data
EXPOSE 5056
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s CMD ["askarr", "healthcheck"]
ENTRYPOINT ["askarr"]
CMD ["serve"]
