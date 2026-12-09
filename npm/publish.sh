#!/bin/sh
# Stages the npm packages for a release: the platform packages with the binaries from that
# GitHub release, then hui-rs itself. Staged versions go live when you approve them on
# npmjs.com (Staged Packages tab) with your two-factor code, so nothing here bypasses 2FA.
# In GitHub Actions it signs in with npm trusted publishing, or with NPM_TOKEN when that is
# set (a granular token is enough, e.g. "Read and write (stage only)"). The token is read
# from the environment and never written to disk. Needs npm 11.15 or later.
# NPM_DRY_RUN=1 checks everything without uploading.
#
#   npm/publish.sh 0.6.0 [directory with the release .tar.gz files]
set -eu
version=${1:?usage: npm/publish.sh VERSION [ARCHIVE_DIR]}
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if [ -n "${NPM_TOKEN:-}" ]; then
  printf '//registry.npmjs.org/:_authToken=${NPM_TOKEN}\n' > "$work/npmrc"
  export NPM_CONFIG_USERCONFIG="$work/npmrc"
fi
dry=${NPM_DRY_RUN:+--dry-run}

archives=${2:-$work/archives}
if [ $# -lt 2 ]; then
  mkdir -p "$archives"
  for arch in aarch64 x86_64; do
    file="hui-rs-$arch-apple-darwin-v$version.tar.gz"
    curl -fsSL -o "$archives/$file" "https://github.com/tcper/hui/releases/download/v$version/$file"
  done
fi

set_version() {
  node -e '
    const fs = require("fs"), [file, v] = process.argv.slice(1);
    const pkg = JSON.parse(fs.readFileSync(file, "utf8"));
    pkg.version = v;
    for (const name of Object.keys(pkg.optionalDependencies ?? {})) pkg.optionalDependencies[name] = v;
    fs.writeFileSync(file, JSON.stringify(pkg, null, 2) + "\n");
  ' "$1/package.json" "$version"
}

for pair in arm64:aarch64 x64:x86_64; do
  cpu=${pair%%:*}
  name="hui-rs-${pair#*:}-apple-darwin-v$version"
  tar xzf "$archives/$name.tar.gz" -C "$work"
  cp -R "$here/platforms/darwin-$cpu" "$work/darwin-$cpu"
  mkdir -p "$work/darwin-$cpu/bin"
  cp "$work/$name/hui" "$work/darwin-$cpu/bin/hui"
  set_version "$work/darwin-$cpu"
  (cd "$work/darwin-$cpu" && npm stage publish --access public $dry)
done

cp -R "$here/hui-rs" "$work/hui-rs"
set_version "$work/hui-rs"
(cd "$work/hui-rs" && npm stage publish --access public $dry)
