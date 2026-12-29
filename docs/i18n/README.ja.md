<p align="center">
  <img src="../../crates/prism-app/assets/prism.png" alt="Prism Downloader logo" width="116" />
</p>

<h1 align="center">Prism Downloader</h1>

<p align="center">
  <strong>Rust 製の高速・軽量・オープンソースなダウンローダー、多形式展開ツール &amp; メディア変換ツール。</strong><br />
  動的ワークスティーリング · あらゆる形式 · ストリーム &amp; トレント · ブラウザ即時引き継ぎ · ワンクリック変換
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="README.zh-CN.md">简体中文</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.ko.md">한국어</a> ·
  <a href="README.ja.md"><strong>日本語</strong></a> ·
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

## 動作デモ

`geo.mirror.pkgbuild.com` から **`archlinux-x86_64.iso` (1.24 GB)** を実際にダウンロードしたテスト結果：

- **1.24 GB を約 8 分で完了 — 単一ストリーム `curl` の 13 倍高速**
- **マルチストリーム動作中のメモリ使用量は約 27.8 MB**
- **リアルタイム動的ワークスティーリング**（紫のバー `#9*`–`#12*` が高速チャンク完了後に遅い区間を自動分割）

### 95% — 12 並列ストリーム（4 件を動的に分割）
![Prism Downloader 95%](../../docs/screenshots/prism-work-stealing.png)

### 83% — ワークスティーリング動作中（`#9*` & `#10*`）
![Prism Downloader 83%](../../docs/screenshots/prism-multistream.png)

### 73% — 8 並列ストリーム
![Prism Downloader 73%](../../docs/screenshots/prism-8-streams.png)

---

## インストール（Rust 不要！）

一般ユーザーは Rust をインストールする必要はありません。Releases ページから **Windows (x64)**、**macOS (Apple Silicon)**、**Linux (x64)** 版と `SHA256SUMS.txt` を入手できます：

<p align="center">
  <a href="https://github.com/open-sorcerer-lab/prism-downloader/releases/latest">
    <img src="https://img.shields.io/badge/最新リリースをダウンロード-Windows%20%7C%20macOS%20%7C%20Linux-22d3ee?style=for-the-badge&logo=github&logoColor=062430" alt="Download Latest Release" />
  </a>
</p>

> *初回起動時：未署名ビルドのため Windows SmartScreen や macOS Gatekeeper の警告が表示される場合があります（Windows：**詳細情報 → 実行**、macOS：**右クリック → 開く**）。*

### ブラウザ拡張機能（Chrome / Edge / Brave）
内蔵の **2 ステップ設定ウィザード** で 30 秒で完了します：
1. ウィザードまたは **Settings** で **Open extension folder & copy path** をクリック。
2. `chrome://extensions` または `edge://extensions` を開き **デベロッパーモード** を ON。
3. **パッケージ化されていない拡張機能を読み込む** から `extension/` フォルダを選択。
4. ブラウザでダウンロードすると **Chrome の重複ダウンロードを停止** し、**Prism が自動で前面に表示**されて **速度・ETA・各チャンク進捗** を表示します。

---

## 主な機能

- **動的ワークスティーリング：** 先に終わった接続が遅い区間の残りを半分に分割して高速化。
- **手動の前提ツール不要：** 直リンク、`.m3u8` (HLS)、`.zip`/`.7z`/`.tar.*`/`.gz`/`.zst`/`.xz`/`.bz2` 展開、画像変換は純 Rust 内蔵。`ffmpeg` / `yt-dlp` / `aria2c` は初回利用時に確認の上でバックグラウンド取得（CMD ウィンドウ非表示）。
- **マージ不要の直接書き込み：** 単一の `.part` ファイルへオフセット書き込み。
- **クロス OS オートパイロット：** **Windows / macOS / Linux** 対応システムトレイ常駐・終了確認・デスクトップショートカット。

---

## プライバシーとライセンス
Prism Downloader は**テレメトリやトラッキングを一切行いません**。詳細は [プライバシーポリシー](../../PRIVACY.md) をご覧ください。  
MIT License — [**Open Sorcerer Lab**](https://github.com/open-sorcerer-lab)
