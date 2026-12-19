#!/bin/sh
# Arma dist/GlyphCraft.app con el ícono del cisne. No instala nada: para
# tenerla en Aplicaciones, arrastrala vos desde la carpeta dist.
set -eu
cd "$(dirname "$0")"
# desde el Finder, la terminal puede no saber dónde está Rust
PATH="$HOME/.cargo/bin:$PATH"

echo "1/4  Compilando… / Building…"
cargo build --release

echo "2/4  Armando el ícono… / Making the icon…"
ICONOS=target/GlyphCraft.iconset
mkdir -p "$ICONOS"
for t in 16 32 128 256 512; do
    sips -z "$t" "$t" assets/icon.png --out "$ICONOS/icon_${t}x${t}.png" >/dev/null
    d=$((t * 2))
    sips -z "$d" "$d" assets/icon.png --out "$ICONOS/icon_${t}x${t}@2x.png" >/dev/null
done

echo "3/4  Armando la app… / Putting the app together…"
APP=dist/GlyphCraft.app
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
iconutil -c icns "$ICONOS" -o "$APP/Contents/Resources/GlyphCraft.icns"
# se copia aparte y se renombra, para no pisar una app que esté abierta
cp target/release/glyphcraft "$APP/Contents/MacOS/GlyphCraft.nuevo"
mv -f "$APP/Contents/MacOS/GlyphCraft.nuevo" "$APP/Contents/MacOS/GlyphCraft"
VERSION=$(sed -n 's/^version *= *"\(.*\)"/\1/p' Cargo.toml | head -n 1)
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleName</key><string>GlyphCraft</string>
    <key>CFBundleDisplayName</key><string>GlyphCraft</string>
    <key>CFBundleIdentifier</key><string>app.glyphcraft.editor</string>
    <key>CFBundleExecutable</key><string>GlyphCraft</string>
    <key>CFBundleIconFile</key><string>GlyphCraft</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>$VERSION</string>
    <key>CFBundleVersion</key><string>$VERSION</string>
    <key>CFBundleDevelopmentRegion</key><string>en</string>
    <key>CFBundleLocalizations</key><array><string>en</string><string>es</string></array>
    <key>LSApplicationCategoryType</key><string>public.app-category.graphics-design</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>NSHighResolutionCapable</key><true/>
    <key>NSDesktopFolderUsageDescription</key><string>To export your fonts to the Desktop and open projects saved there.</string>
    <key>NSDocumentsFolderUsageDescription</key><string>To open and save your projects.</string>
    <key>NSDownloadsFolderUsageDescription</key><string>To open downloaded fonts and projects.</string>
</dict>
</plist>
PLIST
# los avisos de permisos en cada idioma salen del módulo de textos de la app
for l in es en; do
    mkdir -p "$APP/Contents/Resources/$l.lproj"
    "$APP/Contents/MacOS/GlyphCraft" --infoplist-strings "$l" > "$APP/Contents/Resources/$l.lproj/InfoPlist.strings"
done

echo "4/4  Firmando para esta Mac… / Signing for this Mac…"
touch "$APP"
# la firma no admite las etiquetas que el Finder pega a las carpetas
intento=1
# dentro de Documentos, macOS puede volver a pegarlas enseguida: se reintenta
until xattr -cr "$APP" && codesign --force --sign - "$APP"; do
    if [ "$intento" -ge 5 ]; then
        echo "No se pudo firmar la app. / Could not sign the app."
        exit 1
    fi
    intento=$((intento + 1))
    sleep 1
done

echo "Listo / Done: $(pwd)/$APP"
