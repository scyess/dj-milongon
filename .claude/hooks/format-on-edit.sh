#!/bin/sh
# PostToolUse hook: format the file Claude just edited or wrote.
# Formatting failures never block the edit; they are just reported.
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"

file=$(node "$CLAUDE_PROJECT_DIR/.claude/hooks/tool-input.mjs" file_path)
[ -z "$file" ] || [ ! -f "$file" ] && exit 0

case "$file" in
  */node_modules/*|*/target/*|*/dist/*) exit 0 ;;
  *.rs)
    # From the project folder, so it's the pinned toolchain's rustfmt.
    cd "$CLAUDE_PROJECT_DIR" && rustfmt --edition 2024 "$file" 2>&1 \
      || echo "rustfmt failed on $file" >&2 ;;
  *.ts|*.tsx|*.js|*.mjs|*.jsx|*.css|*.json|*.html|*.md)
    cd "$CLAUDE_PROJECT_DIR" && npx --no-install prettier --write --log-level warn "$file" \
      || echo "prettier failed on $file" >&2 ;;
esac
exit 0
