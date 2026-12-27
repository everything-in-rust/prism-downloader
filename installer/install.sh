#!/usr/bin/env bash
set -euo pipefail

# Prism Downloader Linux installer (installs binaries, icon, app menu & desktop shortcut)
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APP_DIR="${HOME}/.local/share/prism-downloader"
BIN_DIR="${HOME}/.local/bin"
ICON_DIR="${HOME}/.local/share/icons/hicolor/256x256/apps"
APPS_DIR="${HOME}/.local/share/applications"
DESKTOP_DIR="${HOME}/Desktop"

echo "Installing Prism Downloader to ${APP_DIR}..."
mkdir -p "${APP_DIR}" "${BIN_DIR}" "${ICON_DIR}" "${APPS_DIR}"

cp -f "${SCRIPT_DIR}/prism-app" "${BIN_DIR}/prism-app"
cp -f "${SCRIPT_DIR}/prism" "${BIN_DIR}/prism"
chmod +x "${BIN_DIR}/prism-app" "${BIN_DIR}/prism"

cp -rf "${SCRIPT_DIR}/extension" "${APP_DIR}/"
cp -f "${SCRIPT_DIR}/README.md" "${SCRIPT_DIR}/LICENSE" "${SCRIPT_DIR}/PRIVACY.md" "${APP_DIR}/"
if [ -f "${SCRIPT_DIR}/prism.png" ]; then
  cp -f "${SCRIPT_DIR}/prism.png" "${ICON_DIR}/prism-downloader.png"
fi

DESKTOP_ENTRY="${APPS_DIR}/prism-downloader.desktop"
cat > "${DESKTOP_ENTRY}" <<EOF
[Desktop Entry]
Type=Application
Name=Prism Downloader
Comment=Fast multi-connection download manager and parallel ZIP extractor
Exec="${BIN_DIR}/prism-app"
Icon=prism-downloader
Terminal=false
Categories=Network;Utility;
EOF
chmod +x "${DESKTOP_ENTRY}"

if [ -d "${DESKTOP_DIR}" ]; then
  cp -f "${DESKTOP_ENTRY}" "${DESKTOP_DIR}/prism-downloader.desktop"
  chmod +x "${DESKTOP_DIR}/prism-downloader.desktop"
  echo "Created Desktop shortcut at ${DESKTOP_DIR}/prism-downloader.desktop"
fi

echo "Done! Launch Prism Downloader from your app menu, Desktop, or run: prism-app"
echo "Browser extension folder: ${APP_DIR}/extension"
