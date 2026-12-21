#!/usr/bin/env bash
# Stage the HaloPDF Nightly-only handoff for the Arch packager.
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
source_tree="$1"
work="$2"
destination="$3"
basename="$4"
stage="$work/$basename"

mkdir -p "$work"
cp -R "$source_tree" "$stage"
mkdir "$stage/bin/.halopdf-nightly"
mv "$stage/bin/halopdf" "$stage/bin/.halopdf-nightly/halopdf"
cp "$here/nightly-arch-launch.sh" "$stage/bin/halopdf"
chmod 755 "$stage/bin/halopdf"
# Keep OCR models under share/halopdf-nightly so the Arch nightly package can install
# side-by-side with stable io.github.winbeau.halopdf without file conflicts on /usr/share/halopdf.
if [[ -d "$stage/share/halopdf" ]]; then
  mv "$stage/share/halopdf" "$stage/share/halopdf-nightly"
fi
tar -C "$work" -czf "$destination/$basename.tar.gz" "$basename"
echo "wrote $destination/$basename.tar.gz"
