#!/usr/bin/env bash
# Packs a release build of the window and of the `vntools` command for one
# system, with the Noto Sans JP font, the license and the manual. Used by
# .github/workflows/release.yml; it can also be run by hand (Git Bash on
# Windows).
#
#   packaging/package.sh windows <folder>  -> dist/VNTools-<v>-windows-x64.zip
#   packaging/package.sh linux   <folder>  -> dist/VNTools-<v>-linux-x64.tar.gz
#                                             and .AppImage (only the window)
#   packaging/package.sh macos   <folder>  -> dist/VNTools-<v>-macos.dmg
#
# <folder> has both programs, such as target/release. The version comes from
# the workspace's Cargo.toml.

set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DIST="$ROOT/dist"
WORK="$ROOT/target/package"
ICONS="$ROOT/tools/vntools-gui/assets"

# Noto Sans JP, pinned to a commit of github.com/google/fonts.
FONT_COMMIT=66a36c8c94b1a5d992ee4e7f392fccfe4945767c
FONT_URL="https://raw.githubusercontent.com/google/fonts/$FONT_COMMIT/ofl/notosansjp"
FONT_SHA256=c2f3b4d463500a2ddcd3849cded1fceeb9fd6d1c32e6cbecd568453ba50fc68f
OFL_SHA256=1c05c68c34f9708415aada51f17e1b0092d2cea709bf4a94cd38114f9e73d7d9

APPIMAGETOOL_URL=https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage

VERSION="$(sed -n 's/^version = "\([^"]*\)".*/\1/p' "$ROOT/Cargo.toml" | head -n 1)"
PAGES="https://github.com/Yamato6/VNTools-rs/blob/v$VERSION"

die() {
    echo "package.sh: $*" >&2
    exit 1
}

sha256() {
    if command -v sha256sum > /dev/null; then
        sha256sum "$1" | cut -d ' ' -f 1
    else
        shasum -a 256 "$1" | cut -d ' ' -f 1
    fi
}

# Downloads the font once into target/package/fonts and checks it.
fetch_fonts() {
    local dir="$WORK/fonts"
    mkdir -p "$dir"
    if [ ! -f "$dir/NotoSansJP-VF.ttf" ]; then
        curl -sSfL -o "$dir/NotoSansJP-VF.ttf" "$FONT_URL/NotoSansJP%5Bwght%5D.ttf"
    fi
    if [ ! -f "$dir/OFL.txt" ]; then
        curl -sSfL -o "$dir/OFL.txt" "$FONT_URL/OFL.txt"
    fi
    [ "$(sha256 "$dir/NotoSansJP-VF.ttf")" = "$FONT_SHA256" ] || die "NotoSansJP-VF.ttf: wrong checksum"
    [ "$(sha256 "$dir/OFL.txt")" = "$OFL_SHA256" ] || die "OFL.txt: wrong checksum"
}

# Copies the font and its license into $1/fonts.
add_fonts() {
    mkdir -p "$1/fonts"
    cp "$WORK/fonts/NotoSansJP-VF.ttf" "$WORK/fonts/OFL.txt" "$1/fonts/"
}

# Copies the license and the manual into $1. What the manual links to in the
# rest of the repository is not in the package: it is linked on the web.
add_documents() {
    local picture
    cp "$ROOT/LICENSE" "$1/LICENSE.txt"
    sed "s|](\.\./|]($PAGES/|g" "$ROOT/docs/MANUAL.md" > "$1/MANUAL.md"
    mkdir -p "$1/images"
    sed -n 's|.*](images/\([^)]*\)).*|\1|p' "$ROOT/docs/MANUAL.md" | sort -u |
        while read -r picture; do
            cp "$ROOT/docs/images/$picture" "$1/images/"
        done
}

package_windows() {
    local bin="$1" name="VNTools-$VERSION-windows-x64"
    local stage="$WORK/$name"
    rm -rf "${WORK:?}/${name:?}"
    mkdir -p "$stage"
    cp "$bin/vntools-gui.exe" "$bin/vntools.exe" "$stage/"
    add_fonts "$stage"
    add_documents "$stage"
    rm -f "${DIST:?}/${name:?}.zip"
    if command -v 7z > /dev/null; then
        (cd "$WORK" && 7z a -tzip -mx=9 "$DIST/$name.zip" "$name" > /dev/null)
    else
        (cd "$WORK" && pwsh -NoProfile -Command "Compress-Archive -Path '$name' -DestinationPath '$(cygpath -w "$DIST/$name.zip")'")
    fi
    echo "$DIST/$name.zip"
}

package_linux() {
    local bin="$1" name="VNTools-$VERSION-linux-x64"
    local stage="$WORK/$name"
    rm -rf "${WORK:?}/${name:?}"
    mkdir -p "$stage"
    install -m 755 "$bin/vntools-gui" "$bin/vntools" "$stage/"
    add_fonts "$stage"
    add_documents "$stage"
    tar -C "$WORK" -czf "$DIST/$name.tar.gz" "$name"
    echo "$DIST/$name.tar.gz"

    # The AppImage: the usual /usr layout, started through AppRun.
    local appdir="$WORK/VNTools.AppDir"
    local icons="$appdir/usr/share/icons/hicolor/256x256/apps"
    rm -rf "${WORK:?}/VNTools.AppDir"
    mkdir -p "$appdir/usr/bin" "$appdir/usr/share/vntools" "$appdir/usr/share/applications" "$icons"
    install -m 755 "$bin/vntools-gui" "$appdir/usr/bin/"
    add_fonts "$appdir/usr/share/vntools"
    add_documents "$appdir/usr/share/vntools"
    cp "$ROOT/packaging/linux/vntools.desktop" "$appdir/usr/share/applications/"
    cp "$ROOT/packaging/linux/vntools.desktop" "$appdir/"
    cp "$ICONS/vntools-256.png" "$icons/vntools.png"
    cp "$ICONS/vntools-256.png" "$appdir/vntools.png"
    ln -s usr/bin/vntools-gui "$appdir/AppRun"

    local tool="$WORK/appimagetool"
    if [ ! -x "$tool" ]; then
        curl -sSfL -o "$tool" "$APPIMAGETOOL_URL"
        chmod +x "$tool"
    fi
    rm -f "${DIST:?}/${name:?}.AppImage"
    # Without FUSE (as on CI runners) the tool runs from an extracted copy.
    APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 "$tool" --no-appstream "$appdir" "$DIST/$name.AppImage"
    echo "$DIST/$name.AppImage"
}

package_macos() {
    local bin="$1" name="VNTools-$VERSION-macos"
    local stage="$WORK/$name"
    local app="$stage/VNTools.app"
    rm -rf "${WORK:?}/${name:?}"
    mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
    install -m 755 "$bin/vntools-gui" "$app/Contents/MacOS/"
    install -m 755 "$bin/vntools" "$stage/"
    sed "s/@VERSION@/$VERSION/g" "$ROOT/packaging/macos/Info.plist" > "$app/Contents/Info.plist"
    cp "$ICONS/vntools.icns" "$app/Contents/Resources/"
    add_fonts "$app/Contents/Resources"
    add_documents "$stage"
    # Not signed with a developer identity: an ad-hoc signature, which
    # Apple Silicon needs to run the programs at all.
    codesign --force --deep --sign - "$app"
    codesign --force --sign - "$stage/vntools"
    ln -s /Applications "$stage/Applications"
    rm -f "${DIST:?}/${name:?}.dmg"
    hdiutil create -volname "VNTools $VERSION" -srcfolder "$stage" -ov -format UDZO "$DIST/$name.dmg" > /dev/null
    echo "$DIST/$name.dmg"
}

[ $# -eq 2 ] || die "usage: package.sh windows|linux|macos <folder of the programs>"
[ -n "$VERSION" ] || die "no version in Cargo.toml"
[ "$1" = windows ] && EXE=.exe || EXE=
for program in vntools-gui vntools; do
    [ -f "$2/$program$EXE" ] || die "$2/$program$EXE: not found"
done
mkdir -p "$DIST" "$WORK"
fetch_fonts
case "$1" in
    windows) package_windows "$2" ;;
    linux) package_linux "$2" ;;
    macos) package_macos "$2" ;;
    *) die "unknown system $1" ;;
esac
