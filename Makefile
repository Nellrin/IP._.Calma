# Calma: build and install. "make" on its own shows the help.
CARGO  ?= cargo
PREFIX ?= $(HOME)/.local
TARGET := $(or $(CARGO_TARGET_DIR),target)

ifeq ($(OS),Windows_NT)
HOST := windows
else
HOST := $(shell uname -s)
endif

# Android: local key. The values are those of Android's standard debug key.
KEYSTORE      ?= $(HOME)/.android/debug.keystore
KEYSTORE_PASS ?= android
# Passed through the environment, so that make does not print it in the terminal.
export KEYSTORE_PASS
APK           := $(TARGET)/release/apk/calma.apk
# The version is written only in Cargo.toml.
VERSION       := $(shell sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)

.PHONY: help deps build run test check licenses install bundle uninstall windows android \
        android-install docker-linux docker-windows docker-android clean

help:
	@echo make deps             - installs the system libraries, on Linux
	@echo make build            - builds the release version
	@echo make run              - builds and opens the app
	@echo make test             - runs the tests
	@echo make check            - runs what GitHub checks on a pull request
	@echo make licenses         - rebuilds THIRD-PARTY.md after a change of dependencies
	@echo make install          - installs the app for the current user
	@echo make uninstall        - removes the app and keeps the tasks
	@echo make windows          - builds the .exe from Linux or macOS with MinGW
	@echo make android          - creates the APK, which needs the SDK and the NDK
	@echo make android-install  - sends the APK to the phone with adb
	@echo make docker-linux     - builds for Linux inside Docker, output in dist
	@echo make docker-windows   - builds for Windows inside Docker, output in dist
	@echo make docker-android   - creates the APK inside Docker, with your SDK and NDK

deps:
ifeq ($(HOST),Linux)
	sh packaging/deps-linux.sh
else ifeq ($(HOST),Darwin)
	xcode-select -p || xcode-select --install
else
	@echo Install Rust from https://rustup.rs together with the Visual Studio Build Tools.
endif

build:
	$(CARGO) build --release --locked

run:
	$(CARGO) run --release --locked

test:
	$(CARGO) test --locked --lib

check:
	$(CARGO) fmt --check
	$(CARGO) clippy --locked --all-targets -- -D warnings
	$(CARGO) test --locked --lib
	@if command -v shellcheck >/dev/null; then shellcheck scripts/*.sh packaging/deps-linux.sh; \
	else echo "shellcheck is not installed: GitHub runs it on the pull request."; fi

licenses:
	sh scripts/licenses.sh

ifeq ($(HOST),Linux)
install: build
	install -Dm755 $(TARGET)/release/calma "$(DESTDIR)$(PREFIX)/bin/calma"
	install -Dm644 assets/icon.png "$(DESTDIR)$(PREFIX)/share/icons/hicolor/512x512/apps/calma.png"
	install -d "$(DESTDIR)$(PREFIX)/share/applications"
	sed 's|@BIN@|$(PREFIX)/bin/calma|; s|@ICON@|$(PREFIX)/share/icons/hicolor/512x512/apps/calma.png|' packaging/calma.desktop > "$(DESTDIR)$(PREFIX)/share/applications/calma.desktop"

uninstall:
	rm -f "$(DESTDIR)$(PREFIX)/bin/calma" "$(DESTDIR)$(PREFIX)/share/applications/calma.desktop" "$(DESTDIR)$(PREFIX)/share/icons/hicolor/512x512/apps/calma.png"
else ifeq ($(HOST),Darwin)
APPDIR ?= $(HOME)/Applications
BIN    ?= $(TARGET)/release/calma
BUNDLE = $(APPDIR)/Calma.app/Contents

install: build bundle

# calma.icns is made from assets/icon-macos.png and kept in the repository, because
# "sips" could not write it on GitHub's Mac. Make it again if the picture changes.
bundle:
	mkdir -p "$(BUNDLE)/MacOS" "$(BUNDLE)/Resources"
	cp "$(BIN)" "$(BUNDLE)/MacOS/calma"
	sed 's/@VERSION@/$(VERSION)/' packaging/macos/Info.plist > "$(BUNDLE)/Info.plist"
	cp packaging/macos/calma.icns "$(BUNDLE)/Resources/calma.icns"

uninstall:
	rm -rf "$(APPDIR)/Calma.app"
else
# Windows: cargo copies calma.exe into the .cargo\bin folder of the user.
install:
	$(CARGO) install --path . --locked --force

uninstall:
	$(CARGO) uninstall calma
endif

windows:
	rustup target add x86_64-pc-windows-gnu
	CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc $(CARGO) build --release --locked --target x86_64-pc-windows-gnu
	mkdir -p dist
	cp $(TARGET)/x86_64-pc-windows-gnu/release/calma.exe dist/

# The SDK and NDK are installed through Android Studio, where you accept the licences yourself.
# The prebuilt Skia needs NDK r30 or newer. "-z defs" makes an older one fail here, at the
# build, instead of closing the app when it opens.
android:
	@test -n "$$ANDROID_HOME" || { echo "ANDROID_HOME is not set (the SDK folder)."; exit 1; }
	@test -n "$$ANDROID_NDK_ROOT" || { echo "ANDROID_NDK_ROOT is not set (the NDK folder)."; exit 1; }
	rustup target add aarch64-linux-android
	command -v cargo-apk >/dev/null || $(CARGO) install cargo-apk --locked
	@mkdir -p "$(dir $(KEYSTORE))"
	test -f "$(KEYSTORE)" || keytool -genkeypair -keystore "$(KEYSTORE)" -storepass:env KEYSTORE_PASS \
		-keypass:env KEYSTORE_PASS -alias androiddebugkey -dname "CN=Android Debug,O=Android,C=US" \
		-keyalg RSA -keysize 2048 -validity 10000
	CARGO_APK_RELEASE_KEYSTORE="$(KEYSTORE)" CARGO_APK_RELEASE_KEYSTORE_PASSWORD="$$KEYSTORE_PASS" \
		RUSTFLAGS="-Clink-arg=-Wl,-z,defs" $(CARGO) apk build --release --lib --target aarch64-linux-android

android-install: android
	"$$ANDROID_HOME/platform-tools/adb" install -r $(APK)

docker-linux:
	docker build --target linux --output dist .

docker-windows:
	docker build --target windows --output dist .

# Linux only: the SDK on your computer is mounted inside the container.
docker-android:
	@test -n "$$ANDROID_HOME" || { echo "ANDROID_HOME is not set (the SDK folder)."; exit 1; }
	@test -n "$$ANDROID_NDK_ROOT" || { echo "ANDROID_NDK_ROOT is not set (the NDK folder)."; exit 1; }
	docker build --target android-tools -t calma-android .
	mkdir -p dist
	docker run --rm -v "$$ANDROID_HOME:/sdk:ro" -v "$$ANDROID_NDK_ROOT:/ndk:ro" -v "$(CURDIR):/src" \
		-e ANDROID_HOME=/sdk -e ANDROID_NDK_ROOT=/ndk -e CARGO_TARGET_DIR=/tmp/t calma-android \
		sh -c 'make android KEYSTORE=/src/dist/debug.keystore && cp /tmp/t/release/apk/calma.apk /src/dist/ && chown -R '"$$(id -u):$$(id -g)"' /src/dist'

clean:
	$(CARGO) clean
