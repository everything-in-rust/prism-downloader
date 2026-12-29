<p align="center">
  <img src="../../crates/prism-app/assets/prism.png" alt="Prism Downloader logo" width="116" />
</p>

<h1 align="center">Prism Downloader</h1>

<p align="center">
  <strong>基于 Rust 构建的快速、开源、零臃肿下载管理器、多格式解压器与媒体转换器。</strong><br />
  动态任务窃取 · 支持任意格式 · 流媒体与种子 · 浏览器瞬间接管 · 一键媒体转换
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="README.zh-CN.md"><strong>简体中文</strong></a> ·
  <a href="README.es.md">Español</a> ·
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

## 实际运行效果

真实测试：从 `geo.mirror.pkgbuild.com` 下载 **`archlinux-x86_64.iso` (1.24 GB)**：

- **约 8 分钟下载完 1.24 GB — 比单线程 `curl` 快 13 倍**
- **活跃多线程下载时仅占用 ~27.8 MB 内存**
- **实时动态任务窃取**（紫色进度条 `#9*`–`#12*` 会在快速分片达到 `100%` 时自动拆分慢分片的剩余尾部）

### 95% — 12 个并行流（4 个动态窃取）
![Prism Downloader 95%](../../docs/screenshots/prism-work-stealing.png)

### 83% — 动态任务窃取生效（`#9*` & `#10*`）
![Prism Downloader 83%](../../docs/screenshots/prism-multistream.png)

### 73% — 8 个均衡并行流
![Prism Downloader 73%](../../docs/screenshots/prism-8-streams.png)

---

## 安装（无需安装 Rust！）

普通用户**无需**安装 Rust。直接前往 Releases 页面获取 **Windows (x64)**、**macOS (Apple Silicon)** 或 **Linux (x64)** 安装包及 `SHA256SUMS.txt`：

<p align="center">
  <a href="https://github.com/open-sorcerer-lab/prism-downloader/releases/latest">
    <img src="https://img.shields.io/badge/下载最新版本-Windows%20%7C%20macOS%20%7C%20Linux-22d3ee?style=for-the-badge&logo=github&logoColor=062430" alt="Download Latest Release" />
  </a>
</p>

> *首次运行提示：当前构建尚未进行代码签名，Windows SmartScreen 或 macOS Gatekeeper 可能会弹出提示（Windows 点击**更多信息 → 仍要运行**，macOS **右键 → 打开**）。*

### 浏览器扩展（Chrome / Edge / Brave）
Prism 内置的 **2 步设置向导** 只需 30 秒即可完成配置：
1. 在设置向导或**设置**中点击**打开扩展文件夹并复制路径**。
2. 打开 `chrome://extensions` 或 `edge://extensions`，开启**开发者模式**。
3. 点击**加载已解压的扩展程序**，选择 `extension/` 文件夹即可！
4. 之后每次在浏览器点击下载，**Chrome 会自动暂停、取消并移除重复下载**，**Prism 立即弹出到前台**并显示实时**速度、剩余时间和动态分片进度**！

---

## 核心特性

- **动态任务窃取：** 快速连接提前完成分片后，自动将最慢分片的剩余部分对半拆分并接力下载。
- **零手动依赖：** 内置纯 Rust 的直链下载、`.m3u8` (HLS) 并行流、`.zip` / `.7z` / `.tar.*` / `.gz` / `.zst` / `.xz` / `.bz2` 解压与图片格式转换；`ffmpeg`、`yt-dlp`、`aria2c` 在首次需要时经用户确认后静默下载（无命令行弹窗）。
- **零合并直写：** 预分配单个 `.part` 文件，直接按字节偏移写入，无需下载后慢速合并。
- **真正的跨平台自动接管：** 支持 **Windows、macOS、Linux** 系统托盘后台运行、关闭确认、桌面快捷方式与开机自启。
- **断点续传与 SHA-256 校验：** 使用原子 `.prism.json` 状态文件，支持完整性校验。

---

## CLI 用法
```bash
prism download https://example.com/large-file.zip -j 8
prism download https://example.com/archive.tar.zst --extract
prism download https://example.com/video.mp4 --convert-to mp3
prism extract ./archive.tar.gz -o ./out
prism convert ./photo.png --to webp
prism convert ./movie.mp4 --to mp3
```

---

## 隐私与许可
Prism Downloader **零遥测、零统计、零数据收集**，详见 [隐私政策](../../PRIVACY.md)。  
MIT License — 由 [**Open Sorcerer Lab**](https://github.com/open-sorcerer-lab) 构建。
