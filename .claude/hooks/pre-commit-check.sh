#!/bin/sh
# PreToolUse hook on Bash: before Claude runs `git commit`, require clippy,
# eslint and the type check to pass, and every test to pass with enough
# coverage (see the coverage scripts in package.json). Exit code 2 blocks the
# commit and shows the errors to Claude.
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"

input=$(cat)
if command -v node >/dev/null 2>&1; then
  cmd=$(printf '%s' "$input" | node "$CLAUDE_PROJECT_DIR/.claude/hooks/tool-input.mjs" command)
else
  # Without Node, look at the whole call: never let a commit through unchecked.
  cmd=$input
fi
# Only a command that runs `git commit` (or `git -C <dir> commit`), not one
# that merely mentions it in some text.
printf '%s' "$cmd" \
  | grep -Eq '(^|[;&|(]|[[:space:]])git([[:space:]]+-C[[:space:]]+[^[:space:]]+)?[[:space:]]+commit([[:space:]]|$)' \
  || exit 0

cd "$CLAUDE_PROJECT_DIR" || exit 0

# Fail fast, before the checks below take minutes: every commit bumps the
# version (the commit-msg hook checks the details), so an unchanged staged
# version is wrong, unless amending.
case "$cmd" in
  *--amend*) ;;
  *)
    version_of() { git show "$1:package.json" 2>/dev/null | node -p 'JSON.parse(require("fs").readFileSync(0, "utf8")).version' 2>/dev/null; }
    staged=$(version_of "")
    head=$(version_of HEAD)
    if [ -n "$staged" ] && [ "$staged" = "$head" ]; then
      printf 'Commit blocked: the version is still %s. Run `npm run bump -- <major|minor|patch>` (as the owner said) and put the "Version: …" line in the message.\n' "$head" >&2
      exit 2
    fi
    ;;
esac

if ! out=$(cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --quiet -- -D warnings 2>&1); then
  printf 'Commit blocked: cargo clippy failed.\n%s\n' "$out" | tail -40 >&2
  exit 2
fi
if ! out=$(npx --no-install eslint . 2>&1); then
  printf 'Commit blocked: eslint failed.\n%s\n' "$out" | tail -40 >&2
  exit 2
fi
if ! out=$(npx --no-install tsc --noEmit 2>&1); then
  printf 'Commit blocked: the type check failed.\n%s\n' "$out" | tail -40 >&2
  exit 2
fi
if ! command -v cargo-llvm-cov >/dev/null 2>&1; then
  printf 'Commit blocked: cargo-llvm-cov is missing. Install it with:\n  rustup component add llvm-tools-preview && cargo install cargo-llvm-cov --locked\n' >&2
  exit 2
fi
if ! out=$(npm run --silent coverage:rust 2>&1); then
  printf 'Commit blocked: Rust tests failed or coverage is below the minimum.\n%s\n' "$out" | tail -40 >&2
  exit 2
fi
if ! out=$(npm run --silent coverage 2>&1); then
  printf 'Commit blocked: frontend tests failed or coverage is below the minimum.\n%s\n' "$out" | tail -40 >&2
  exit 2
fi
exit 0
