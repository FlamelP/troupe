#!/bin/sh
# Compila Troupe con la sua finestra e ne fa un'app per Mac: target/Troupe.app
#   --universale  va bene sia per i Mac con processore Apple sia per quelli Intel
#   --dmg         la mette anche in target/Troupe-mac.dmg, da condividere
set -e
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=12.0
bersagli=$(rustc -vV | sed -n 's/^host: //p')
for a in "$@"; do
	case $a in
	--universale) bersagli="aarch64-apple-darwin x86_64-apple-darwin" ;;
	--dmg) dmg=si ;;
	*) echo "Non conosco $a" >&2; exit 1 ;;
	esac
done
app=target/Troupe.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
pezzi=
for b in $bersagli; do
	cargo build --release --locked --features finestra --target "$b" --target-dir target/app
	pezzi="$pezzi target/app/$b/release/troupe"
done
lipo -create $pezzi -output "$app/Contents/MacOS/troupe"
cp mac/Troupe.icns "$app/Contents/Resources/"
versione=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
sed "s/VERSIONE/$versione/g" mac/Info.plist > "$app/Contents/Info.plist"
codesign --force --sign - "$app"
echo "$app"
if [ "$dmg" = si ]; then
	dentro=$(mktemp -d)
	cp -R "$app" "$dentro/"
	ln -s /Applications "$dentro/Applicazioni"
	hdiutil create -quiet -ov -volname Troupe -srcfolder "$dentro" -format UDZO target/Troupe-mac.dmg
	rm -rf "$dentro"
	echo target/Troupe-mac.dmg
fi
