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
ENV JAVA_HOME=/usr/lib/jvm/java-17-openjdk-amd64 KOTLIN_HOME=/opt/kotlinc
RUN curl -fsSLo /tmp/kotlin.zip https://github.com/JetBrains/kotlin/releases/download/v2.5.0/kotlin-compiler-2.5.0.zip && \
    echo "eed3e0c994d7588d27f74e80c5623a97118006d78ed2c5bb756af97903815a27  /tmp/kotlin.zip" | sha256sum -c && \
    cd /opt && jar xf /tmp/kotlin.zip && chmod +x kotlinc/bin/* && rm /tmp/kotlin.zip
RUN rustup target add aarch64-linux-android && cargo install cargo-apk2 --version 1.7.0 --locked
# The platform that Cargo.toml asks for, whether or not the SDK has newer ones.
ENV ANDROID_PLATFORM=android-35
WORKDIR /src
