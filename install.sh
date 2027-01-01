#!/usr/bin/env bash
# SM Craft - install or update (Linux, x86_64)
#   curl -fsSL https://raw.githubusercontent.com/solomarch/sm-craft/main/install.sh | bash
# Running it again updates to the newest release. SOLOCRAFT_FORCE=1 reinstalls.
set -euo pipefail

REPO="${SOLOCRAFT_REPO:-${SMCRAFT_REPO:-solomarch/sm-craft}}"
DATA_HOME="${XDG_DATA_HOME:-$HOME/.local/share}"
INSTALL_DIR="$DATA_HOME/solocraft-launcher"
BIN_DIR="$HOME/.local/bin"
DATA_ROOT="$DATA_HOME/SMCraft"
if [ ! -d "$DATA_ROOT" ] && [ -d "$DATA_HOME/SoloCraft" ]; then
  DATA_ROOT="$DATA_HOME/SoloCraft"
fi
CLIENT_DIR="$DATA_ROOT/client"   # where the launcher looks for the in-game mod jars
APPIMAGE="$INSTALL_DIR/SM-Craft-Launcher.AppImage"

cleanup_parts() {
  rm -f "$APPIMAGE.part" "$CLIENT_DIR"/smcraft-client-*.jar.part "$CLIENT_DIR"/solocraft-client-*.jar.part
}
trap cleanup_parts EXIT INT TERM

if [ "${1:-}" = "--uninstall" ] || [ "${SOLOCRAFT_UNINSTALL:-}" = "1" ]; then
  if pgrep -f "SM-Craft-Launcher\.AppImage|/solocraft-launcher|smcraft-ui" >/dev/null 2>&1; then
    echo "SM Craft is running. Close it (and any game started from it), then run uninstall again."
    exit 1
  fi
  if [ -x "$APPIMAGE" ]; then
    APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGE" --uninstall-client >/dev/null 2>&1 || true
  fi
  rm -rf "$INSTALL_DIR"
  rm -f "$BIN_DIR/solocraft" "$DATA_HOME/applications/solocraft-launcher.desktop"
  rm -f "$CLIENT_DIR"/smcraft-client-*.jar "$CLIENT_DIR"/smcraft-client-*.jar.part "$CLIENT_DIR"/solocraft-client-*.jar "$CLIENT_DIR"/solocraft-client-*.jar.part
  find "$DATA_ROOT/instances" -maxdepth 3 \( -path "*/.minecraft/mods/smcraft-client.jar*" -o -path "*/.minecraft/mods/solocraft-client.jar*" \) -delete 2>/dev/null || true
  echo "Uninstalled SM Craft launcher and removed SM Craft Client jars."
  exit 0
fi

command -v curl >/dev/null 2>&1 || { echo "Please install curl first."; exit 1; }
[ "$(uname -m)" = "x86_64" ] || { echo "Only x86_64 builds are published for now (this is $(uname -m))."; exit 1; }

echo "SM Craft - looking for the latest version ..."
json="$(curl -fsSL -H "User-Agent: solocraft-installer" "https://api.github.com/repos/$REPO/releases/latest")" || {
  echo "Could not read the latest release of $REPO. Is the repository public, and has a release been published yet?"
  exit 1
}
tag="$(printf '%s' "$json" | grep -m1 '"tag_name"' | sed -E 's/.*"tag_name": *"([^"]+)".*/\1/')"
urls="$(printf '%s' "$json" | grep -o '"browser_download_url": *"[^"]*"' | sed -E 's/.*"(https[^"]*)"/\1/')"

mkdir -p "$INSTALL_DIR" "$BIN_DIR" "$CLIENT_DIR" "$DATA_HOME/applications"
have=""
[ -f "$INSTALL_DIR/version.txt" ] && have="$(cat "$INSTALL_DIR/version.txt")"

if [ "$have" = "$tag" ] && [ -x "$APPIMAGE" ] && [ -z "${SOLOCRAFT_FORCE:-}" ]; then
  echo "SM Craft is already up to date ($tag)."
else
  if pgrep -f "SM-Craft-Launcher\.AppImage|/solocraft-launcher|smcraft-ui" >/dev/null 2>&1; then
    echo "SM Craft is running. Close it (and any game started from it), then run this command again."
    exit 1
  fi
  app_url="$(printf '%s\n' "$urls" | grep -i '\.AppImage$' | head -n1 || true)"
  [ -n "$app_url" ] || { echo "Release $tag has no Linux build yet (it may still be building). Try again in a few minutes."; exit 1; }
  echo "Downloading $(basename "$app_url") ($tag) ..."
  curl -fL --progress-bar -o "$APPIMAGE.part" "$app_url"
  mv -f "$APPIMAGE.part" "$APPIMAGE"
  chmod +x "$APPIMAGE"
  echo "$tag" > "$INSTALL_DIR/version.txt"

  ln -sf "$APPIMAGE" "$BIN_DIR/solocraft"
  cat > "$DATA_HOME/applications/solocraft-launcher.desktop" <<DESK
[Desktop Entry]
Type=Application
Name=SM Craft
Comment=Minecraft launcher
Exec=env APPIMAGE_EXTRACT_AND_RUN=1 "$APPIMAGE"
Icon=applications-games
Terminal=false
Categories=Game;
DESK
  echo "Installed SM Craft $tag."
fi

# In-game menu mod: one small jar per Minecraft version, picked automatically by the launcher.
count=0
keep_names=""
for u in $(printf '%s\n' "$urls" | grep -E '/(smcraft|solocraft)-client-.*\.jar$' || true); do
  b="$(basename "$u")"
  keep_names="$keep_names|$b"
  f="$CLIENT_DIR/$b"
  if curl -fsSL -z "$f" -o "$f.part" "$u" && [ -s "$f.part" ]; then
    mv -f "$f.part" "$f"
    count=$((count + 1))
  else
    rm -f "$f.part"
  fi
done
if [ -n "$keep_names" ]; then
  for existing in "$CLIENT_DIR"/smcraft-client-*.jar "$CLIENT_DIR"/solocraft-client-*.jar; do
    [ -e "$existing" ] || continue
    case "$keep_names|" in
      *"|$(basename "$existing")|"*) ;;
      *) rm -f "$existing" ;;
    esac
  done
  # Refresh installed client mod copies only when the instance's mcVersion matches an available jar
  if [ -d "$DATA_ROOT/instances" ]; then
    latest_121="$(ls -1 "$CLIENT_DIR"/smcraft-client-1.21.x-*.jar "$CLIENT_DIR"/solocraft-client-1.21.x-*.jar 2>/dev/null | sort -V | tail -n1 || true)"
    for d in "$DATA_ROOT/instances"/*/; do
      [ -d "$d" ] || continue
      mods_dir="$d/.minecraft/mods"
      m="$mods_dir/smcraft-client.jar"
      legacy_m="$mods_dir/solocraft-client.jar"
      meta="$d/instance.json"
      ( [ -f "$m" ] || [ -f "$legacy_m" ] ) && [ -f "$meta" ] || continue
      mc_ver="$(grep -m1 -E '"(mcVersion|mc_version)"' "$meta" | sed -E 's/.*"(mcVersion|mc_version)"[[:space:]]*:[[:space:]]*"([^"]+)".*/\2/' || true)"
      [ -n "$mc_ver" ] || continue
      src_jar=""
      case "$mc_ver" in
        1.21*) src_jar="$latest_121" ;;
        *) src_jar="$(ls -1 "$CLIENT_DIR"/smcraft-client-"${mc_ver}"-*.jar "$CLIENT_DIR"/solocraft-client-"${mc_ver}"-*.jar 2>/dev/null | sort -V | tail -n1 || true)" ;;
      esac
      if [ -n "$src_jar" ] && [ -f "$src_jar" ]; then
        if cp -f "$src_jar" "$m" 2>/dev/null; then
          rm -f "$legacy_m" 2>/dev/null || true
        fi
      fi
    done
  fi
fi
echo "SM Craft Client mod files: $(ls "$CLIENT_DIR" 2>/dev/null | grep -c '\.jar$' || true) available ($count new)."

case ":$PATH:" in *":$BIN_DIR:"*) ;; *) echo "Note: add $BIN_DIR to your PATH to start it by typing 'solocraft'." ;; esac
echo "Done. Start it from your app menu ('SM Craft') or run: solocraft"
echo "If it does not open: run  APPIMAGE_EXTRACT_AND_RUN=1 $APPIMAGE  to see the error (Arch/Manjaro: sudo pacman -S fuse2 may help)."
