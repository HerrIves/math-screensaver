# Isolated MathSaver runner; pinned reviewed Ubuntu Noble base and Actions runner.
FROM mcr.microsoft.com/playwright@sha256:eff16c30e6f3f4af0a03fa4b706120d5e9b0891c344a27d64559aff5900a4a27
ARG RUNNER_VERSION=2.338.2
ARG RUNNER_SHA256=baebf204307bac6193480852732f0aba2ae97b6c5597c244f4d5558390147c40
ARG RUSTUP_VERSION=1.28.2
RUN apt-get update -q && apt-get install -y --no-install-recommends \
    git curl ca-certificates python3 build-essential pkg-config time mesa-vulkan-drivers \
    libvulkan1 libxkbcommon-dev libwayland-dev \
    && rm -rf /var/lib/apt/lists/* \
    && install -d -m 0755 -o 1001 -g 1001 /opt/hostedtoolcache \
    && install -d -m 0700 -o 1001 -g 1001 /home/pwuser/runner \
    && curl --fail --location --retry 3 --max-time 120 \
       "https://github.com/actions/runner/releases/download/v${RUNNER_VERSION}/actions-runner-linux-x64-${RUNNER_VERSION}.tar.gz" -o /tmp/runner.tar.gz \
    && printf '%s  %s\n' "${RUNNER_SHA256}" /tmp/runner.tar.gz | sha256sum --check --status \
    && tar -xzf /tmp/runner.tar.gz -C /home/pwuser/runner \
    && rm /tmp/runner.tar.gz && chown -R 1001:1001 /home/pwuser/runner
COPY entrypoint.sh /usr/local/bin/mathsaver-runner-entrypoint.sh
RUN sed -i 's/\r$//' /usr/local/bin/mathsaver-runner-entrypoint.sh \
    && chmod 0755 /usr/local/bin/mathsaver-runner-entrypoint.sh
ENV HOME=/home/pwuser RUSTUP_HOME=/home/pwuser/.rustup CARGO_HOME=/home/pwuser/.cargo \
    RUNNER_TOOL_CACHE=/opt/hostedtoolcache PATH=/home/pwuser/.cargo/bin:$PATH \
    NO_PROXY=127.0.0.1,localhost,::1 no_proxy=127.0.0.1,localhost,::1
USER 1001:1001
# Exact Rust version; verify official rustup-init published checksum over TLS.
RUN set -eu; url="https://static.rust-lang.org/rustup/archive/${RUSTUP_VERSION}/x86_64-unknown-linux-gnu/rustup-init"; \
    curl --fail --location --retry 3 "$url" -o /tmp/rustup-init; \
    curl --fail --location --retry 3 "$url.sha256" -o /tmp/rustup-init.sha256; \
    printf '%s  %s\n' "$(cut -d ' ' -f 1 /tmp/rustup-init.sha256)" /tmp/rustup-init | sha256sum --check --status; \
    chmod 0700 /tmp/rustup-init; /tmp/rustup-init -y --profile minimal --default-toolchain 1.101.0; \
    rustc +1.101.0 --version; rm /tmp/rustup-init /tmp/rustup-init.sha256
WORKDIR /home/pwuser/runner
ENTRYPOINT ["/usr/local/bin/mathsaver-runner-entrypoint.sh"]
