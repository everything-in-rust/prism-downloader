<p align="center">
  <img src="../../crates/prism-app/assets/prism.png" alt="Prism Downloader logo" width="116" />
</p>

<h1 align="center">Prism Downloader</h1>

<p align="center">
  <strong>Rust로 만든 빠르고 가벼운 오픈소스 다운로드 매니저, 다중 포맷 압축 해제기 &amp; 미디어 변환기.</strong><br />
  동적 작업 가져오기 · 모든 파일 형식 · 스트림 &amp; 토렌트 · 즉시 브라우저 인계 · 원클릭 변환
</p>

<p align="center">
  <a href="../../README.md">English</a> ·
  <a href="README.zh-CN.md">简体中文</a> ·
  <a href="README.es.md">Español</a> ·
  <a href="README.ko.md"><strong>한국어</strong></a> ·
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

## 실제 작동 화면

`geo.mirror.pkgbuild.com`에서 **`archlinux-x86_64.iso` (1.24 GB)** 실제 다운로드 테스트:

- **1.24 GB를 약 8분 만에 다운로드 — 단일 스트림 `curl`보다 13배 빠름**
- **활성 다중 스트림 다운로드 중 RAM 사용량 약 27.8 MB**
- **실시간 동적 작업 가져오기** (보라색 바 `#9*`–`#12*`가 빠른 청크 완료 즉시 느린 꼬리 부분을 자동 분할)

### 95% — 12개 병렬 스트림 (4개 동적 분할)
![Prism Downloader 95%](../../docs/screenshots/prism-work-stealing.png)

### 83% — 동적 작업 가져오기 작동 중 (`#9*` & `#10*`)
![Prism Downloader 83%](../../docs/screenshots/prism-multistream.png)

### 73% — 8개 균형 병렬 스트림
![Prism Downloader 73%](../../docs/screenshots/prism-8-streams.png)

---

## 설치 (Rust 설치 불필요!)

일반 사용자는 Rust를 설치할 필요가 없습니다. Releases 페이지에서 **Windows (x64)**, **macOS (Apple Silicon)**, **Linux (x64)** 최신 빌드와 `SHA256SUMS.txt`를 바로 받으세요:

<p align="center">
  <a href="https://github.com/open-sorcerer-lab/prism-downloader/releases/latest">
    <img src="https://img.shields.io/badge/최신%20릴리스%20다운로드-Windows%20%7C%20macOS%20%7C%20Linux-22d3ee?style=for-the-badge&logo=github&logoColor=062430" alt="Download Latest Release" />
  </a>
</p>

> *첫 실행 안내: 아직 코드 서명이 없으므로 Windows SmartScreen 또는 macOS Gatekeeper 경고가 뜰 수 있습니다 (Windows: **추가 정보 → 실행**, macOS: **우클릭 → 열기**).*

### 브라우저 확장 프로그램 (Chrome / Edge / Brave)
내장 **2단계 설정 마법사**로 30초 만에 완료됩니다:
1. 설정 마법사(또는 **Settings**)에서 **Open extension folder & copy path**를 클릭합니다.
2. `chrome://extensions` 또는 `edge://extensions`를 열고 **개발자 모드**를 켭니다.
3. **압축해제된 확장 프로그램을 로드합니다**를 클릭하고 `extension/` 폴더를 선택합니다.
4. 이후 브라우저에서 다운로드를 시작하면 **Chrome 중복 다운로드를 중지**하고 **Prism이 즉시 앞으로 올라와** 실시간 **속도, ETA, 청크별 진행률**을 표시합니다.

---

## 주요 기능

- **동적 작업 가져오기:** 빠르게 끝난 스트림이 가장 느린 스트림의 남은 구간을 절반으로 나눠 함께 받습니다.
- **수동 사전 설치 없음:** 직통 다운로드, `.m3u8` (HLS) 병렬 다운로드, `.zip`/`.7z`/`.tar.*`/`.gz`/`.zst`/`.xz`/`.bz2` 압축 해제, 이미지 변환은 순수 Rust 내장. `ffmpeg`/`yt-dlp`/`aria2c`는 필요 시 동의 후 터미널 창 없이 자동 다운로드됩니다.
- **병합 없는 직접 쓰기:** 단일 `.part` 파일에 오프셋별로 바로 기록합니다.
- **크로스 플랫폼 자동 모드:** **Windows, macOS, Linux** 트레이 상주, 다운로드 중 종료 확인, 바탕화면 바로가기 및 자동 시작 지원.

---

## CLI 사용법
```bash
prism download https://example.com/large-file.zip -j 8
prism download https://example.com/archive.tar.zst --extract
prism download https://example.com/video.mp4 --convert-to mp3
prism extract ./archive.tar.gz -o ./out
prism convert ./photo.png --to webp
prism convert ./movie.mp4 --to mp3
```

---

## 개인정보 보호 및 라이선스
Prism Downloader는 **추적이나 원격 분석을 전혀 수집하지 않습니다.** 자세한 내용은 [개인정보 처리방침](../../PRIVACY.md)을 참고하세요.  
MIT License — [**Open Sorcerer Lab**](https://github.com/open-sorcerer-lab)
