#!/usr/bin/env bash
# Sync latest GitHub Release assets of xiejun23/Trine onto your Aliyun ECS website directory.
# Usage on Aliyun ECS:
#   bash scripts/sync-release.sh /var/www/trine
set -euo pipefail

REPO="xiejun23/Trine"
SITE_DIR="${1:-$(cd "$(dirname "${BASH_SOURCE[0]}")/../site" && pwd)}"
DL_DIR="$SITE_DIR/downloads"
mkdir -p "$DL_DIR"

echo "[Trine Sync] Fetching latest release metadata from GitHub ($REPO)..."
JSON="$(curl -fsSL "https://api.github.com/repos/$REPO/releases/latest")"
TAG="$(printf '%s' "$JSON" | python3 -c "import sys,json; print(json.load(sys.stdin)['tag_name'])")"
PUB="$(printf '%s' "$JSON" | python3 -c "import sys,json; print(json.load(sys.stdin)['published_at'][:10])")"
echo "[Trine Sync] Latest tag: $TAG ($PUB)"

FILES=(
  "trine-${TAG}-aarch64-apple-darwin.tar.gz"
  "trine-${TAG}-x86_64-apple-darwin.tar.gz"
  "trine-${TAG}-x86_64-pc-windows-msvc.zip"
  "trine-${TAG}-x86_64-unknown-linux-gnu.tar.gz"
)

for f in "${FILES[@]}"; do
  URL="https://github.com/$REPO/releases/download/$TAG/$f"
  echo "[Trine Sync] Downloading $f ..."
  curl -fsSL -o "$DL_DIR/$f.tmp" "$URL"
  mv "$DL_DIR/$f.tmp" "$DL_DIR/$f"
done

python3 - "$SITE_DIR/release.json" "$DL_DIR" "$TAG" "$PUB" "$REPO" <<'PY'
import json, os, sys
out_path, dl_dir, tag, pub, repo = sys.argv[1:]
def fmt_size(fname):
    b = os.path.getsize(os.path.join(dl_dir, fname))
    return f"{b / (1024 * 1024):.1f} MB"
def item(label, label_en, arch, fname):
    return {
        "label": label, "label_en": label_en, "arch": arch, "file": fname,
        "size": fmt_size(fname),
        "github_url": f"https://github.com/{repo}/releases/download/{tag}/{fname}",
        "mirror_url": f"./downloads/{fname}",
    }
manifest = {
    "version": tag,
    "published_at": pub,
    "repo": repo,
    "mirror_available": True,
    "assets": {
        "macos-arm64": item("macOS (Apple Silicon)", "macOS (Apple Silicon)", "M1 / M2 / M3 / M4 · arm64", f"trine-{tag}-aarch64-apple-darwin.tar.gz"),
        "macos-x64": item("macOS (Intel)", "macOS (Intel)", "x86_64", f"trine-{tag}-x86_64-apple-darwin.tar.gz"),
        "windows-x64": item("Windows", "Windows", "Windows 10/11 · x64 (.zip)", f"trine-{tag}-x86_64-pc-windows-msvc.zip"),
        "linux-x64": item("Linux", "Linux", "x86_64 · Ubuntu / Debian / Arch", f"trine-{tag}-x86_64-unknown-linux-gnu.tar.gz"),
    },
}
with open(out_path, "w", encoding="utf-8") as fh:
    json.dump(manifest, fh, ensure_ascii=False, indent=2)
print(f"[Trine Sync] Updated {out_path} -> {tag} (Aliyun mirror enabled)")
PY
