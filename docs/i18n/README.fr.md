<p align="center">
  <img src="../../crates/prism-app/assets/prism.png" alt="Prism Downloader logo" width="116" />
</p>

<h1 align="center">Prism Downloader</h1>

<p align="center">
  <strong>Gestionnaire de téléchargements, extracteur multi-formats et convertisseur média rapide, open-source et léger écrit en Rust.</strong><br />
  Vol de travail dynamique · Tous formats · Streams &amp; torrents · Prise en charge instantanée du navigateur · Conversion en un clic
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="README.zh-CN.md">简体中文</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.pt-BR.md">Português</a> ·
  <a href="README.fr.md"><strong>Français</strong></a>
</p>

<p align="center">
  <a href="https://github.com/open-sorcerer-lab/prism-downloader/actions">
    <img src="https://img.shields.io/badge/Build-Win%20%7C%20macOS%20%7C%20Linux-22d3ee?style=flat-square" alt="Cross-platform CI" />
  </a>
  <a href="https://github.com/open-sorcerer-lab/prism-downloader/releases/latest">
    <img src="https://img.shields.io/badge/Release-Latest-34d399?style=flat-square" alt="Latest Release" />
  </a>
  <a href="../../LICENSE">
    <img src="https://img.shields.io/badge/License-MIT-f97316?style=flat-square" alt="MIT License" />
  </a>
  <a href="../../PRIVACY.md">
    <img src="https://img.shields.io/badge/Privacy-Zero%20Tracking-818cf8?style=flat-square" alt="Zero Tracking" />
  </a>
</p>

---

## En action (Fonctionnel)

Test réel avec **`archlinux-x86_64.iso` (1,24 Go)** depuis `geo.mirror.pkgbuild.com` :

- **1,24 Go en ~8 minutes — 13× plus rapide que `curl` en flux unique**
- **~27,8 Mo de RAM** pendant un téléchargement multi-flux actif
- **Vol de travail dynamique en direct** (les barres violettes `#9*`–`#12*` découpent automatiquement les segments lents dès que les plus rapides atteignent `100 %`)

### 95 % — 12 flux parallèles (4 volés dynamiquement)
![Prism Downloader 95%](../../docs/screenshots/prism-work-stealing.png)

### 83 % — Vol de travail actif (`#9*` & `#10*`)
![Prism Downloader 83%](../../docs/screenshots/prism-multistream.png)

### 73 % — 8 flux parallèles équilibrés
![Prism Downloader 73%](../../docs/screenshots/prism-8-streams.png)

---

## Installation (Rust non requis !)

Téléchargez la dernière version pour **Windows (x64)**, **macOS (Apple Silicon)** ou **Linux (x64)** avec `SHA256SUMS.txt` depuis la page Releases :

<p align="center">
  <a href="https://github.com/open-sorcerer-lab/prism-downloader/releases/latest">
    <img src="https://img.shields.io/badge/Télécharger%20la%20dernière%20version-Windows%20%7C%20macOS%20%7C%20Linux-22d3ee?style=for-the-badge&logo=github&logoColor=062430" alt="Download Latest Release" />
  </a>
</p>

> *Premier lancement : les builds n'étant pas encore signés, Windows SmartScreen ou macOS Gatekeeper peuvent afficher un avertissement (**Informations complémentaires → Exécuter quand même** sous Windows, **Clic droit → Ouvrir** sous macOS).*

### Extension navigateur (Chrome / Edge / Brave)
L'**assistant en 2 étapes** intégré vous guide en 30 secondes :
1. Cliquez sur **Open extension folder & copy path** dans l'assistant (ou dans **Settings**).
2. Ouvrez `chrome://extensions` ou `edge://extensions` et activez le **Mode développeur**.
3. Cliquez sur **Charger l'extension non empaquetée** et sélectionnez le dossier `extension/`.

---

## Confidentialité et Licence
**Zéro télémétrie et zéro suivi.** Consultez la [Politique de confidentialité](../../PRIVACY.md).  
Licence MIT — [**Open Sorcerer Lab**](https://github.com/open-sorcerer-lab).
