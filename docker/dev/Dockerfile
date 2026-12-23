FROM rust:1.100.0-trixie AS dev

ARG UID=1000
ARG GID=1000

SHELL ["/bin/bash", "-o", "pipefail", "-c"]

RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      clang \
      pkg-config \
      libwayland-dev \
      libxkbcommon-dev \
      libfontconfig-dev \
      libfreetype-dev \
      libvulkan1 \
      mesa-vulkan-drivers \
      libegl1 \
      libgl1-mesa-dri \
      fonts-dejavu-core \
      fonts-jetbrains-mono \
      fonts-noto-color-emoji \
      fonts-noto-core \
      openssh-client \
      openssh-sftp-server \
      jq \
      python3 \
      shellcheck \
      linux-perf \
      libc6-dbg \
 && rm -rf /var/lib/apt/lists/*

RUN rustup component add clippy rustfmt rust-analyzer rust-src llvm-tools-preview

RUN curl -fsSL "https://github.com/cargo-bins/cargo-binstall/releases/download/v1.26.1/cargo-binstall-$(uname -m)-unknown-linux-musl.tgz" \
      | tar -xz -C /usr/local/cargo/bin \
 && cargo binstall --no-confirm --locked cargo-nextest@0.9.150 cargo-deny@0.20.2 cargo-insta@1.49.0 cargo-mutants@27.1.0 inferno@0.12.8 rustfilt@0.2.1 \
      cargo-llvm-cov@0.9.4 cargo-machete@0.10.1 typos-cli@1.53.0 lychee@0.24.2 zizmor@1.33.1 \
      cargo-vet@0.10.5 cargo-auditable@0.7.8 \
 && rm -rf /usr/local/cargo/registry /usr/local/cargo/git

ARG TAPLO_VERSION=0.10.0
ARG ACTIONLINT_VERSION=v1.7.12
ARG HADOLINT_VERSION=v2.17.0
ARG GITLEAKS_VERSION=v8.30.1
# taplo publishes no checksums, so they are written here; the others'
# checksum files name the downloads without a path.
# hadolint ignore=DL3003
RUN case "$(uname -m)" in \
      x86_64) actionlint=amd64 hadolint=x86_64 gitleaks=x64 taplo=8fe196b894ccf9072f98d4e1013a180306e17d244830b03986ee5e8eabeb6156 ;; \
      aarch64) actionlint=arm64 hadolint=arm64 gitleaks=arm64 taplo=033681d01eec8376c3fd38fa3703c79316f5e14bb013d859943b60a07bccdcc3 ;; \
      *) echo "no release of the linters for $(uname -m)" >&2; exit 1 ;; \
    esac \
 && mkdir /tmp/tools && cd /tmp/tools \
 && curl -fsSLO "https://github.com/rhysd/actionlint/releases/download/$ACTIONLINT_VERSION/actionlint_${ACTIONLINT_VERSION#v}_linux_$actionlint.tar.gz" \
 && curl -fsSL "https://github.com/rhysd/actionlint/releases/download/$ACTIONLINT_VERSION/actionlint_${ACTIONLINT_VERSION#v}_checksums.txt" \
      | grep "_linux_$actionlint.tar.gz\$" | sha256sum -c - \
 && tar -xzf actionlint_*.tar.gz -C /usr/local/bin actionlint \
 && curl -fsSLO "https://github.com/hadolint/hadolint/releases/download/$HADOLINT_VERSION/hadolint-linux-$hadolint" \
 && curl -fsSL "https://github.com/hadolint/hadolint/releases/download/$HADOLINT_VERSION/checksums.sha256" \
      | grep "hadolint-linux-$hadolint\$" | sha256sum -c - \
 && install -m 0755 "hadolint-linux-$hadolint" /usr/local/bin/hadolint \
 && curl -fsSLO "https://github.com/gitleaks/gitleaks/releases/download/$GITLEAKS_VERSION/gitleaks_${GITLEAKS_VERSION#v}_linux_$gitleaks.tar.gz" \
 && curl -fsSL "https://github.com/gitleaks/gitleaks/releases/download/$GITLEAKS_VERSION/gitleaks_${GITLEAKS_VERSION#v}_checksums.txt" \
      | grep "_linux_$gitleaks.tar.gz\$" | sha256sum -c - \
 && tar -xzf gitleaks_*.tar.gz -C /usr/local/bin gitleaks \
 && curl -fsSL -o taplo.gz "https://github.com/tamasfe/taplo/releases/download/$TAPLO_VERSION/taplo-linux-$(uname -m).gz" \
 && echo "$taplo  taplo.gz" | sha256sum -c - \
 && gunzip taplo.gz \
 && install -m 0755 taplo /usr/local/bin/taplo \
 && rm -rf /tmp/tools

RUN groupadd -g "$GID" dev \
 && useradd -l -m -u "$UID" -g "$GID" -s /bin/bash dev \
 && install -d -o dev -g dev /usr/local/cargo/registry /usr/local/cargo/git /home/dev/target /workspace \
 && install -d -o dev -g dev /home/dev/.config /home/dev/.local /home/dev/.local/state \
 && install -d -o dev -g dev -m 700 "/run/user/$UID"

USER dev
ENV CARGO_TARGET_DIR=/home/dev/target \
    XDG_RUNTIME_DIR=/run/user/$UID \
    LANG=C.UTF-8
WORKDIR /workspace
CMD ["bash"]

FROM dev AS gui

USER root
RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      mesa-utils \
      vulkan-tools \
      wayland-utils \
      wl-clipboard \
 && rm -rf /var/lib/apt/lists/*
USER dev

FROM dev AS fuzz

ARG FUZZ_TOOLCHAIN=nightly-2026-12-22
USER root
RUN rustup toolchain install "$FUZZ_TOOLCHAIN" --profile minimal \
 && cargo binstall --no-confirm --locked cargo-fuzz@0.13.2 \
 && rm -rf /usr/local/cargo/registry/* /usr/local/cargo/git/*
USER dev
# RUSTUP_TOOLCHAIN wins over rust-toolchain.toml. clang and the C flag give the
# grammars' C the sanitizer and coverage the Rust code gets. Thin LTO would link
# each target for minutes.
ENV RUSTUP_TOOLCHAIN=$FUZZ_TOOLCHAIN \
    CARGO_TARGET_DIR=/home/dev/target/fuzz \
    CARGO_PROFILE_RELEASE_LTO=false \
    CC=clang \
    CXX=clang++ \
    CFLAGS=-fsanitize=fuzzer-no-link
