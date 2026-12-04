<div align="center">

<img src="docs/assets/harper_win_icon.png" alt="StudyPop Icon" width="96" height="96" />

# StudyPop

**Lightweight Pure-Rust Windows Suite for Offline Multi-Language Proofreading, Instant Word Lookup, Live Bi-Directional Input Translation & Spaced-Repetition Flashcards**

![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20macOS%20%7C%20Ubuntu%20Linux-0078D4?style=flat-square)
![Language](https://img.shields.io/badge/Built%20with-Pure%20Rust-DEA584?style=flat-square&logo=rust)
![Offline](https://img.shields.io/badge/Proofreading-100%25%20Offline-10B981?style=flat-square)
![Version](https://img.shields.io/badge/Release-v3.8.0-10B981?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-3B82F6?style=flat-square)

**🌐 Documentation Language:**
**English** ·
[简体中文](docs/README.zh-CN.md) ·
[Suomi](docs/README.fi.md) ·
[Svenska](docs/README.sv.md) ·
[Deutsch](docs/README.de.md) ·
[Français](docs/README.fr.md) ·
[Español](docs/README.es.md) ·
[日本語](docs/README.ja.md)

No subscription · No account required · 100% offline proofreading · Natural multi-language pronunciation · Portable SRS flashcards

</div>

---

## Table of Contents

1. [Interface & Workflow Preview](#1-interface--workflow-preview)
2. [Core Features](#2-core-features)
3. [How to Add Offline Language Packs (Example: Finnish)](#3-how-to-add-offline-language-packs-example-finnish)
4. [Multi-Language Pronunciation Settings](#4-multi-language-pronunciation-settings)
5. [Global Hotkeys](#5-global-hotkeys)
6. [Download & Quick Start](#6-download--quick-start)
7. [Build from Source](#7-build-from-source)

---

## 1. Interface & Workflow Preview

### 1.1 Real-Time Offline English & Multi-Language Grammar Proofreading
Catch grammar and spelling mistakes anywhere you type — with customizable pause delay (`0.8s / 1.5s / 2.5s / 4.0s` or custom), wavy-underlined error highlights, one-key `F2` fix acceptance, and direct `+ Add to Vocab`:

<p align="center">
  <img src="docs/screenshots/grammar-proofread.png" alt="StudyPop Grammar Proofreading" width="760" />
</p>

### 1.2 Global Hotkey Word Lookup (`Ctrl+Q`)
Highlight any word or sentence in any app to see phonetics, multiple meanings grouped by part of speech, English dictionary definitions, and save straight into your chosen study deck (supporting 22 target translation languages):

<p align="center">
  <img src="docs/screenshots/word-lookup.png" alt="StudyPop Word Lookup Popup" width="760" />
</p>

### 1.3 Live Bi-Directional Input Translate HUD (`Ctrl+Alt+T`)
Type naturally in a dark floating bar, watch the translation update live as you type across any language pair, and press `Enter` to insert directly into your active chat, email, or document:

<p align="center">
  <img src="docs/screenshots/live-translate-hud.png" alt="StudyPop Live Translate HUD" width="760" />
</p>

### 1.4 Bottom-Right Scheduled Flashcard Popups
Reinforce vocabulary effortlessly throughout the day with unobtrusive bottom-right popups (with optional auto-pronunciation, adaptive sizing by card type, and SM-2 spaced repetition ratings):

<p align="center">
  <img src="docs/screenshots/popup-flashcard.png" alt="StudyPop Bottom-Right Flashcard Popup" width="480" />
</p>

### 1.5 Vocabulary & Spaced-Repetition Workbench (`StudyPopVocab`)
12-week review heatmap, SM-2 spaced repetition, 19 Anki-class card types, nested deck sidebar, and offline `.apkg` / `.csv` / `.md` import & export:

<p align="center">
  <img src="docs/screenshots/harperstudy-review.png" alt="StudyPop Vocabulary Flashcard Review" width="840" />
</p>

<p align="center">
  <img src="docs/screenshots/harperstudy-decks.png" alt="StudyPop Nested Deck Tree Manager" width="840" />
</p>

### 1.6 Redesigned Sidebar Settings & Multi-Select Study Decks
Clean two-column desktop settings with instant tab switching, light/dark themes, 8-language interface localization, and nested deck selection for scheduled popups:

<p align="center">
  <img src="docs/screenshots/harperwin-settings.png" alt="StudyPop Settings" width="820" />
</p>

<p align="center">
  <img src="docs/screenshots/popup-study-decks.png" alt="Multi-Select Popup Study Decks" width="820" />
</p>

---

## 2. Core Features

- **System-Wide Offline Multi-Language Proofreading**: Built-in English grammar & spell engine out of the box plus 21 Windows offline language packs (Finnish, Swedish, German, Norwegian, Danish, French, Spanish, Italian, Portuguese, Dutch, Chinese, Japanese, Korean, Polish, Russian, etc.). Supports customizable pause-before-check delay (`0.3s – 10.0s`) and custom whitelist dictionaries.
- **Multi-Meaning Lookup & 22 Target Languages (`Ctrl+Q`, customizable)**: Instant phonetics, grouped part-of-speech translations, English dictionary definitions, and one-click saving to any nested deck.
- **Live Bi-Directional Input Translate HUD (`Ctrl+Alt+T`)**: Translate sentences in real time as you type and commit straight into any active application with `Enter`. Supports free fast translation or any OpenAI-compatible LLM API (DeepSeek / OpenAI / Ollama).
- **19 Built-In Anki-Class Card Types (100% Offline)**: Words, Sentences, Basic Q&A, Bidirectional Reverse, Multi-Cloze (`{{c1::...}}`), Dual-Sided Image Cards, Image Occlusion, Type Answer, True/False, Single & Multiple Choice, Offline LaTeX Math, 9-Language Syntax-Highlighted Coding Cards, Ordering, Matching, Audio Listening, Video Study, Error Log, and Scenario Cards.
- **Adaptive Scheduled Popups**: Anchored to the bottom-right corner by default, dynamically sizing for text vs. rich-media cards, with **Smart Cycle** & **Due Only** modes, auto-pronunciation toggle, and live two-way deck bell sync (`🔔 Popup` / `🔕 Muted`).
- **Full 8-Language Interface**: Seamless switching across English, Simplified Chinese, Finnish, Swedish, German, French, Spanish, and Japanese.
- **Portable, Fast & Privacy-First**: Pure Rust native binaries (`StudyPop.exe` + `StudyPopVocab.exe`), 100% local `vocab.json` & `media/` storage, silent Windows startup option, and lightweight background update checks.

---

## 3. How to Add Offline Language Packs (Example: Finnish)

StudyPop includes English proofreading out of the box. For 21 additional languages, StudyPop uses Windows' built-in offline language packs — free, completely offline, and requiring no API key.

<p align="center">
  <img src="docs/screenshots/finnish-lang-pack.png" alt="Add Finnish Offline Language Pack" width="820" />
</p>

1. Open **StudyPop Settings** (double-click the system tray icon or press `Ctrl+Alt+H`) and go to **Proofread & Hotkeys**.
2. Open the **Proofread Lang** dropdown in the top-right corner of the card.
3. Click **Add Pack** next to **Suomi (Finnish)** (or any other language) and approve the Windows UAC prompt.
4. Once installed, a green **`✓`** appears and offline proofreading works across any app immediately.

---

## 4. Multi-Language Pronunciation Settings

<p align="center">
  <img src="docs/screenshots/voice-settings.png" alt="Multi-Language Pronunciation Settings" width="820" />
</p>

- **Automatic Per-Language Voice Selection**: Automatically matches clear, natural pronunciation for each language across flashcards, popups, and lookup cards.
- **Independent Voice & Speed Controls**: Open **Voices & TTS** in Settings (or **Voices** in `StudyPopVocab`) to pick your preferred voice per language, tune playback speed (`0.70x – 1.30x`), and preview immediately.
- **Smart Language Detection**: Automatically detects card language from deck names (e.g. `Finnish::Daily`, `German::Phrases`) and card text.

---

## 5. Global Hotkeys

| Hotkey | Action | Customizable |
| :--- | :--- | :---: |
| `Ctrl + Q` | Look up selected word/sentence & save to a study deck | ✅ Record in Settings |
| `Ctrl + Alt + T` | Toggle Live Bi-Directional Input Translate HUD (`Enter` to insert) | — |
| `Ctrl + Alt + G` | Manually proofread & fix selected text | — |
| `F2` | Accept current proofreading card suggestion | — |
| `Ctrl + Alt + H` | Open **StudyPop Settings** | — |

---

## 6. Download & Quick Start (Which Version Should I Download?)

Go to the **[Releases](https://github.com/Bluck2022/StudyPop/releases)** page and pick the package matching your OS and CPU architecture (`x86_64` vs `arm64`):

| OS | CPU Architecture | Recommended File | Portable / Standalone Alternative |
| :--- | :--- | :--- | :--- |
| **Windows 10 / 11** | **`x86_64`** (64-bit Intel / AMD PC) | **`StudyPop-v3.8.0-win-x64.zip`** | `StudyPop.exe` + `StudyPopVocab.exe` |
| **macOS 12+ (Apple Silicon)** | **`arm64`** (M1 / M2 / M3 / M4 Mac) | **`StudyPop-v3.8.0-macos-arm64.zip`** | — |
| **macOS 12+ (Intel Mac)** | **`x86_64`** (Intel-based Mac) | **`StudyPop-v3.8.0-macos-x64.zip`** | — |
| **Ubuntu Desktop 24.04+** | **`x86_64`** (`amd64` — standard 64-bit Intel / AMD PC) | **`studypop_3.8.0_amd64.deb`** | `StudyPop-v3.8.0-linux-amd64.tar.gz` |
| **Ubuntu Desktop 24.04+** | **`arm64`** (`aarch64` — ARM PC / Raspberry Pi / Apple Silicon VM) | **`studypop_3.8.0_arm64.deb`** | `StudyPop-v3.8.0-linux-arm64.tar.gz` |

> **Note:** On Ubuntu/Debian, **`amd64` means `x86_64`** (standard 64-bit Intel and AMD CPUs). You can check your CPU architecture anytime by running `uname -m` (`x86_64` → choose `amd64` / `x64`; `aarch64` or `arm64` → choose `arm64`).

### Windows Quick Start
1. Extract **`StudyPop-v3.8.0-win-x64.zip`** into any folder (both `StudyPop.exe` and `StudyPopVocab.exe` together).
2. Double-click **`StudyPop.exe`** to launch (portable, no installer required).

### macOS Quick Start
1. Unzip **`StudyPop-v3.8.0-macos-arm64.zip`** (Apple Silicon) or **`StudyPop-v3.8.0-macos-x64.zip`** (Intel) and drag **`StudyPop.app`** to `/Applications`.
2. On first launch (ad-hoc signed), right-click `StudyPop.app` → **Open** (or run `xattr -cr /Applications/StudyPop.app`), and grant **Accessibility** permission when prompted to enable global hotkeys (`Ctrl+Q`, `Ctrl+Option+T`, `Ctrl+Option+G`, `F2`) and real-time proofreading.

### Ubuntu Desktop Quick Start
1. Install the `.deb` package matching your CPU (`amd64` for `x86_64`, or `arm64` for ARM):
   ```bash
   sudo apt install ./studypop_3.8.0_amd64.deb   # for x86_64 PCs
   # or:
   sudo apt install ./studypop_3.8.0_arm64.deb   # for arm64 / aarch64 devices
   ```
2. Launch **StudyPop** from the Ubuntu app launcher, and click **Setup Ubuntu Global Shortcuts** in the top-bar tray menu (or run `StudyPop --install-shortcuts`) to bind `Ctrl+Q`, `Ctrl+Alt+T`, `Ctrl+Alt+G`, and `Ctrl+Alt+H` on both Wayland and X11.
3. Optional: install additional offline spellcheck dictionaries via `sudo apt install hunspell-fi hunspell-de-de hunspell-sv` (English is built in).

---

## 7. Build from Source

```powershell
git clone https://github.com/Bluck2022/StudyPop.git
cd StudyPop
cargo build --release --bins
```

Outputs: `target\release\StudyPop.exe` and `target\release\StudyPopVocab.exe`.

---

## License

[MIT License](LICENSE)
