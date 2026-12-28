#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"
VERSION="$(sed -n 's/^version = "\([^"]*\)".*/\1/p' "$ROOT/gui/Cargo.toml" | head -n 1)"
if [ -z "$VERSION" ]; then
  echo "未能从 gui/Cargo.toml 读取版本号" >&2
  exit 1
fi

ARCH="$(lipo -archs "$ROOT/gui/target/release/seco-gui" 2>/dev/null || true)"
case "$ARCH" in
  *arm64* ) ARCH_LABEL="arm64" ;;
  *x86_64* ) ARCH_LABEL="x86_64" ;;
  * ) ARCH_LABEL="macos" ;;
esac

PKG_DIR="$ROOT/build/release"
STAGE="$PKG_DIR/dmg-staging"
DMG="$PKG_DIR/SecoNext-${VERSION}-macos-${ARCH_LABEL}.dmg"
ZIP="$PKG_DIR/SecoNext-${VERSION}-macos-${ARCH_LABEL}.zip"
SUMS="$PKG_DIR/SHA256SUMS.txt"

echo "==> 先执行标准 App 构建与签名（v${VERSION}, ${ARCH_LABEL}）"
"$ROOT/scripts/build-app.sh"

APP="$ROOT/build/SecoNext.app"
rm -rf "$PKG_DIR"
mkdir -p "$STAGE"

ditto "$APP" "$STAGE/SecoNext.app"
xattr -cr "$STAGE/SecoNext.app"
codesign --verify --verbose "$STAGE/SecoNext.app"
ln -s /Applications "$STAGE/Applications"

echo "==> 生成 DMG 安装镜像: $DMG"
hdiutil create -volname "SecoNext" -srcfolder "$STAGE" -ov -format UDZO "$DMG"

echo "==> 生成 ZIP 发行压缩包: $ZIP"
ditto -c -k --sequesterRsrc --keepParent "$APP" "$ZIP"

rm -rf "$STAGE"

echo "==> 生成 SHA-256 校验清单"
(
  cd "$PKG_DIR"
  shasum -a 256 "$(basename "$DMG")" "$(basename "$ZIP")" > "$(basename "$SUMS")"
  cat "$(basename "$SUMS")"
)

echo "==> 发行包目录: $PKG_DIR"
