<p align="center">
  <img src="../../crates/prism-app/assets/prism.png" alt="Prism Downloader logo" width="116" />
</p>

<h1 align="center">Prism Downloader</h1>

<p align="center">
  <strong>Gestor de descargas, extractor multiformato y conversor multimedia rápido, de código abierto y sin bloat, hecho en Rust.</strong><br />
  Robo dinámico de trabajo · Cualquier formato · Streams y torrents · Captura instantánea del navegador · Conversión en un clic
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="README.zh-CN.md">简体中文</a> ·
  <a href="README.es.md"><strong>Español</strong></a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.pt-BR.md">Português</a> ·
  <a href="README.fr.md">Français</a>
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

## En acción (Funcionando)

Prueba real descargando **`archlinux-x86_64.iso` (1.24 GB)** desde `geo.mirror.pkgbuild.com`:

- **1.24 GB en ~8 minutos — 13× más rápido que `curl` en un solo flujo**
- **~27.8 MB de RAM** durante la descarga multiflujo activa
- **Robo dinámico de trabajo en vivo** (las barras moradas `#9*`–`#12*` dividen los fragmentos lentos automáticamente cuando los rápidos llegan al `100%`)

### 95% — 12 flujos paralelos (4 robados dinámicamente)
![Prism Downloader 95%](../../docs/screenshots/prism-work-stealing.png)

### 83% — Robo dinámico en marcha (`#9*` y `#10*`)
![Prism Downloader 83%](../../docs/screenshots/prism-multistream.png)

### 73% — 8 flujos paralelos equilibrados
![Prism Downloader 73%](../../docs/screenshots/prism-8-streams.png)

---

## Instalación (¡No necesitas Rust!)

Los usuarios normales **no** necesitan instalar Rust. Descarga la última versión para **Windows (x64)**, **macOS (Apple Silicon)** o **Linux (x64)** junto con `SHA256SUMS.txt` desde la página de Releases:

<p align="center">
  <a href="https://github.com/open-sorcerer-lab/prism-downloader/releases/latest">
    <img src="https://img.shields.io/badge/Descargar%20Última%20Versión-Windows%20%7C%20macOS%20%7C%20Linux-22d3ee?style=for-the-badge&logo=github&logoColor=062430" alt="Download Latest Release" />
  </a>
</p>

> *Primera ejecución: como las compilaciones aún no están firmadas, Windows SmartScreen o macOS Gatekeeper pueden mostrar un aviso (**Más información → Ejecutar de todas formas** en Windows, **Clic derecho → Abrir** en macOS).*

### Extensión del navegador (Chrome / Edge / Brave)
El **asistente de configuración de 2 pasos** integrado te guía en 30 segundos:
1. Haz clic en **Open extension folder & copy path** en el asistente (o en **Settings**).
2. Abre `chrome://extensions` o `edge://extensions` y activa el **Modo para desarrolladores**.
3. Haz clic en **Cargar descomprimida**, elige la carpeta `extension/` y listo.
4. Cada vez que descargues algo en tu navegador, **Chrome pausa y elimina el duplicado** y **Prism pasa al frente** con **velocidad, ETA y barras por fragmento** en tiempo real.

---

## Características clave

- **Robo dinámico de trabajo:** cuando un flujo termina antes, divide a la mitad el fragmento más lento y ayuda a terminarlo.
- **Sin requisitos manuales:** descargas directas, HLS `.m3u8` paralelo, extracción `.zip`/`.7z`/`.tar.*`/`.gz`/`.zst`/`.xz`/`.bz2` y conversión de imágenes integrados en Rust puro; `ffmpeg`, `yt-dlp` y `aria2c` se descargan en segundo plano bajo confirmación del usuario (sin ventana de terminal).
- **Escritura directa sin fusión:** preasigna un único archivo `.part` y escribe cada bloque en su posición exacta.
- **Piloto automático multiplataforma:** bandeja del sistema, confirmación al cerrar con descargas activas, acceso directo e inicio automático en **Windows, macOS y Linux**.
- **Reanudación segura y SHA-256:** archivos de estado atómicos `.prism.json`.

---

## Uso CLI
```bash
prism download https://example.com/large-file.zip -j 8
prism download https://example.com/archive.tar.zst --extract
prism download https://example.com/video.mp4 --convert-to mp3
prism extract ./archive.tar.gz -o ./out
prism convert ./photo.png --to webp
prism convert ./movie.mp4 --to mp3
```

---

## Privacidad y Licencia
Prism Downloader tiene **cero telemetría y cero seguimiento**. Lee la [Política de privacidad](../../PRIVACY.md).  
Licencia MIT — creado por [**Open Sorcerer Lab**](https://github.com/open-sorcerer-lab).
