#!/bin/sh
# Rebuilds THIRD-PARTY.md from Cargo.lock. Run "make licenses" after changing
# dependencies.
set -eu
cd "$(dirname "$0")/.."
# Kept in a variable: if cargo fails, the old file stays as it is.
list=$(cargo tree --locked -e normal --target all --prefix none --format '{p}|{l}')
{
    cat <<'END'
# Third-party components

Calma uses the libraries below, each under its own licence. This list is generated with
`make licenses`. The full licence texts ship with each package on
<https://crates.io>.

Slint is used under its free "Royalty-free 2.0" licence, which requires the attribution
shown in Settings (<https://slint.dev/pricing>). The Inter and Fredoka Bold fonts are
licensed under the OFL 1.1 (`assets/Inter-OFL.txt` and `assets/Fredoka-OFL.txt`). The APK
also contains the Kotlin standard library, under Apache-2.0 (<https://kotlinlang.org>).

| Package | Version | Licence |
|---|---|---|
END
    printf '%s\n' "$list" |
        sed -e 's/ (\*)$//' -e 's/ (proc-macro)//' |
        grep -v '^calma ' |
        LC_ALL=C sort -u |
        sed 's/^\([^ ]*\) v\([^ |]*\)[^|]*|\(.*\)$/| \1 | \2 | \3 |/'
} >THIRD-PARTY.md
