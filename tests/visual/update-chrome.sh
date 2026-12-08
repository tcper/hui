#!/bin/sh
# Re-renders the Chrome reference images. Needs Playwright's headless shell:
#   npx playwright install chromium-headless-shell
set -e
cd "$(dirname "$0")"
shell=$(find "$HOME/Library/Caches/ms-playwright" "$HOME/.cache/ms-playwright" -name chrome-headless-shell -type f 2>/dev/null | sort | tail -1)
profile=$(mktemp -d)
for page in *.html; do
  "$shell" --user-data-dir="$profile" --hide-scrollbars --force-device-scale-factor=1 \
    --window-size=800,600 --screenshot="chrome/${page%.html}.png" "file://$PWD/$page" >/dev/null 2>&1
  echo "chrome/${page%.html}.png"
done
rm -rf "$profile"
