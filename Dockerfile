# Builds Calma without installing anything on the computer other than Docker.
# A windowed app does not run inside Docker: the result goes to dist/.
#   docker build --target linux   --output dist .
#   docker build --target windows --output dist .
# The Linux binary needs glibc 2.36 or newer.

# Pinned compiler version, so that two builds give the same result.
FROM rust:1.100-bookworm AS base
LABEL org.opencontainers.image.title="Calma" \
      org.opencontainers.image.description="Builds Calma; the app runs outside Docker"
WORKDIR /src
COPY . .

FROM base AS linux-build
RUN apt-get update && apt-get install -y --no-install-recommends pkg-config libfontconfig1-dev
RUN cargo test --locked --lib && cargo build --release --locked

FROM scratch AS linux
COPY --from=linux-build /src/target/release/calma /
COPY --from=linux-build /src/packaging/calma.desktop /
COPY --from=linux-build /src/assets/icon.png /calma.png
COPY --from=linux-build /src/LICENSE /src/NOTICE /src/THIRD-PARTY.md /

FROM base AS windows-build
RUN apt-get update && apt-get install -y --no-install-recommends gcc-mingw-w64-x86-64
RUN rustup target add x86_64-pc-windows-gnu
RUN CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc \
    cargo build --release --locked --target x86_64-pc-windows-gnu

FROM scratch AS windows
COPY --from=windows-build /src/target/x86_64-pc-windows-gnu/release/calma.exe /

# Android (see "make docker-android"): the tools only. The SDK and NDK stay
# outside the image, because their licences are accepted by whoever installs them.
FROM rust:1.100-bookworm AS android-tools
RUN apt-get update && apt-get install -y --no-install-recommends openjdk-17-jdk-headless make clang
RUN rustup target add aarch64-linux-android && cargo install cargo-apk --locked
# The platform that Cargo.toml asks for, whether or not the SDK has newer ones.
ENV ANDROID_PLATFORM=android-35
WORKDIR /src
