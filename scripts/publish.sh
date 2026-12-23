#!/bin/sh
# Puts the project on your GitHub and releases the version in Cargo.toml; GitHub
# builds it for every platform. In the project folder, after "gh auth login -s workflow":
#   sh scripts/publish.sh public      # anyone can install it with one command
#   sh scripts/publish.sh private     # only you; you download it while signed in
# The visibility only counts the first time.
set -eu
cd "$(dirname "$0")/.."

fail() { echo "Error: $*" >&2; exit 1; }
for c in git gh; do
    command -v "$c" >/dev/null || fail "'$c' is missing"
done
case "${1:-}" in
    public) visibility=--public ;;
    private) visibility=--private ;;
    *) fail "state the visibility: sh scripts/publish.sh public | private" ;;
esac
gh auth status >/dev/null 2>&1 || fail "sign in to GitHub first: gh auth login -s workflow"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)

[ -d .git ] || git init -q -b main
me=$(gh api user -q .login)
git config user.name >/dev/null || git config user.name "$me"
git config user.email >/dev/null || git config user.email "$(gh api user -q .id)+$me@users.noreply.github.com"
git add -A
git diff --cached --quiet || git commit -q -m "Calma $version"
if git rev-parse -q --verify "refs/tags/v$version" >/dev/null; then
    fail "version $version has already been released; raise the number in Cargo.toml"
fi
if git remote get-url origin >/dev/null 2>&1; then
    git push -q -u origin HEAD || fail "the push failed; does the repository hold changes that are not here?"
else
    gh repo create calma "$visibility" --source . --remote origin --push
fi
git tag "v$version"
git push -q origin "v$version" || { git tag -d "v$version" >/dev/null; fail "could not push the tag"; }
repo=$(gh repo view --json nameWithOwner -q .nameWithOwner)
echo "Version $version is being built: https://github.com/$repo/actions"
echo "When it finishes: https://github.com/$repo/releases/latest"
