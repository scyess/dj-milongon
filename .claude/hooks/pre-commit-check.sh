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
case "$cmd" in
  *"git commit"*) ;;
  *) exit 0 ;;
esac

cd "$CLAUDE_PROJECT_DIR" || exit 0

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
