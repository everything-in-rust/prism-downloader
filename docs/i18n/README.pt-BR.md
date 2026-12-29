<p align="center">
  <img src="../../crates/prism-app/assets/prism.png" alt="Prism Downloader logo" width="116" />
</p>

<h1 align="center">Prism Downloader</h1>

<p align="center">
  <strong>Gerenciador de downloads, extrator multiformato e conversor de mídia rápido, open-source e leve feito em Rust.</strong><br />
  Work stealing dinâmico · Qualquer formato · Streams e torrents · Captura instantânea do navegador · Conversão em um clique
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="README.zh-CN.md">简体中文</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.ja.md">日本語</a> ·
  <a href="README.pt-BR.md"><strong>Português</strong></a> ·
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

## Em Ação (Funcionando)

Teste real baixando **`archlinux-x86_64.iso` (1.24 GB)** direto de `geo.mirror.pkgbuild.com`:

- **1.24 GB em ~8 minutos — 13× mais rápido que `curl` em fluxo único**
- **~27.8 MB de RAM** durante download multifluxo ativo
- **Work stealing dinâmico ao vivo** (barras roxas `#9*`–`#12*` dividem partes lentas automaticamente quando as rápidas chegam a `100%`)

### 95% — 12 fluxos paralelos (4 divididos dinamicamente)
![Prism Downloader 95%](../../docs/screenshots/prism-work-stealing.png)

### 83% — Work stealing ativo (`#9*` e `#10*`)
![Prism Downloader 83%](../../docs/screenshots/prism-multistream.png)

### 73% — 8 fluxos paralelos equilibrados
![Prism Downloader 73%](../../docs/screenshots/prism-8-streams.png)

---

## Instalação (Sem precisar de Rust!)

Baixe a última versão para **Windows (x64)**, **macOS (Apple Silicon)** ou **Linux (x64)** junto com `SHA256SUMS.txt` direto na página de Releases:

<p align="center">
  <a href="https://github.com/open-sorcerer-lab/prism-downloader/releases/latest">
    <img src="https://img.shields.io/badge/Baixar%20Última%20Versão-Windows%20%7C%20macOS%20%7C%20Linux-22d3ee?style=for-the-badge&logo=github&logoColor=062430" alt="Download Latest Release" />
  </a>
</p>

> *Primeira execução: como os builds ainda não são assinados, Windows SmartScreen ou macOS Gatekeeper podem exibir um aviso (**Mais informações → Executar assim mesmo** no Windows, **Botão direito → Abrir** no macOS).*

### Extensão do navegador (Chrome / Edge / Brave)
O **assistente de 2 passos** integrado conclui tudo em 30 segundos:
1. Clique em **Open extension folder & copy path** no assistente (ou em **Settings**).
2. Abra `chrome://extensions` ou `edge://extensions` e ative o **Modo do desenvolvedor**.
3. Clique em **Carregar sem compactação** e selecione a pasta `extension/`.

---

## Privacidade e Licença
**Zero telemetria e zero rastreamento.** Veja a [Política de Privacidade](../../PRIVACY.md).  
Licença MIT — [**Open Sorcerer Lab**](https://github.com/open-sorcerer-lab).
