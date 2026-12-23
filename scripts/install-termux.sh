#!/bin/sh
# Calma on a phone, without a cable: GitHub builds the APK and Termux installs it.
# In the project folder, after "gh auth login -s workflow":
#   sh scripts/install-termux.sh
# Run it again to update.
set -eu
cd "$(dirname "$0")/.."

fail() { echo "Error: $*" >&2; exit 1; }
for c in git gh keytool base64; do
    command -v "$c" >/dev/null || fail "'$c' is missing. In Termux: pkg install git gh openjdk-17"
done
gh auth status >/dev/null 2>&1 || fail "sign in to GitHub first: gh auth login -s workflow"

# 1. The code goes to a repository of your own (private, if it is created here).
[ -d .git ] || git init -q -b main
me=$(gh api user -q .login)
git config user.name >/dev/null || git config user.name "$me"
git config user.email >/dev/null || git config user.email "$(gh api user -q .id)+$me@users.noreply.github.com"
git add -A
git diff --cached --quiet || git commit -q -m "Calma"
if git remote get-url origin >/dev/null 2>&1; then
    echo "Sending the code to GitHub..."
    git push -q -u origin HEAD || fail "the push failed; does the repository hold changes that are not here?"
else
    echo "Creating the private repository $me/calma..."
    gh repo create calma --private --source . --remote origin --push
fi
repo=$(gh repo view --json nameWithOwner -q .nameWithOwner)

# 2. Your signing key: created once and never replaced.
key="$HOME/calma.keystore"
secrets=$(gh secret list --repo "$repo") || fail "could not read the secrets of $repo"
if ! echo "$secrets" | grep -q '^CALMA_KEYSTORE'; then
    [ -f "$key" ] || keytool -genkeypair -keystore "$key" -storepass android -keypass android \
        -alias androiddebugkey -dname "CN=Calma" -keyalg RSA -keysize 2048 -validity 10000
    base64 "$key" | gh secret set CALMA_KEYSTORE --repo "$repo"
    echo "Keep a copy of $key somewhere other than the phone."
fi

# 3. Build on GitHub and wait.
latest() { gh run list --repo "$repo" --workflow android.yml --limit 1 --json databaseId -q '.[0].databaseId'; }
before=$(latest 2>/dev/null || true)
n=0
# Right after the first push, GitHub may not know the workflow file yet.
until gh workflow run android.yml --repo "$repo"; do
    n=$((n + 1))
    [ "$n" -le 5 ] || fail "GitHub did not start the build; see https://github.com/$repo/actions"
    sleep "${CALMA_WAIT:-4}"
done
id=$before
n=0
while [ "$id" = "$before" ]; do
    n=$((n + 1))
    [ "$n" -le 30 ] || fail "the build did not appear; see https://github.com/$repo/actions"
    sleep "${CALMA_WAIT:-4}"
    id=$(latest)
done
echo "Building (this takes several minutes)..."
gh run watch "$id" --repo "$repo" --exit-status || fail "the build failed: gh run view $id --log-failed"

# 4. Download the APK and open the Android installer.
tmp=$(mktemp -d)
gh run download "$id" --repo "$repo" -n calma-apk -D "$tmp"
apk="$HOME/calma.apk"
mv "$tmp/calma.apk" "$apk"
rmdir "$tmp"
if [ -d "$HOME/storage/downloads" ]; then
    cp "$apk" "$HOME/storage/downloads/calma.apk"
fi
if command -v termux-open >/dev/null; then
    termux-open "$apk"
    echo "Confirm the installation on the Android screen. If nothing opens, tap calma.apk in Downloads."
else
    echo "The APK is in $apk"
fi
