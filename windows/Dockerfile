# What windows/cargo.sh runs in: Rust, MinGW and Wine.
FROM rust:1.98.1-slim-trixie

RUN apt-get update \
 && apt-get install -y --no-install-recommends gcc-mingw-w64-x86-64-win32 wine wine64 \
 && rm -rf /var/lib/apt/lists/*
RUN rustup target add x86_64-pc-windows-gnu && rustup component add clippy

# The same user as outside: what a build leaves in `target` belongs to them, and Wine wants to own its files.
ARG USER_ID GROUP_ID
RUN groupadd --gid "$GROUP_ID" dev \
 && useradd --uid "$USER_ID" --gid "$GROUP_ID" --create-home --no-log-init dev \
 && install -d -o dev -g dev /cargo
USER dev

# WINEDLLOVERRIDES: no .NET and no Internet Explorer, which Wine would offer to download.
# LANG: Windows allows any letter in the name of a file, Wine only those of the language here.
# XDG_RUNTIME_DIR: without it, Wine complains each time that it finds no screen.
ENV CARGO_HOME=/cargo \
    CARGO_BUILD_TARGET=x86_64-pc-windows-gnu \
    CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine \
    LANG=C.UTF-8 \
    WINEDEBUG=-all \
    WINEDLLOVERRIDES=mscoree,mshtml= \
    XDG_RUNTIME_DIR=/tmp
# A new Windows user, made once: every run starts from this one.
RUN wineboot --init && wineserver --wait
