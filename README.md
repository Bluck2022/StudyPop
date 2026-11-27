<div align="center">

<img src="docs/assets/harper_win_icon.png" alt="HarperWin Icon" width="96" height="96" />

# HarperWin & HarperStudy

**Lightweight Pure-Rust Windows Suite for Offline Multi-Language Proofreading, Live Input Translation, Natural Neural TTS & Local Spaced-Repetition Flashcards**

![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20(x64)-0078D4?style=flat-square&logo=windows)
![Language](https://img.shields.io/badge/Built%20with-Pure%20Rust-DEA584?style=flat-square&logo=rust)
![Offline](https://img.shields.io/badge/Proofreading-100%25%20Offline-10B981?style=flat-square)
![Version](https://img.shields.io/badge/Release-v2.1.0-10B981?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-3B82F6?style=flat-square)

**🌐 Language:**
**English** ·
[简体中文](docs/README.zh-CN.md) ·
[Suomi](docs/README.fi.md) ·
[Svenska](docs/README.sv.md) ·
[Deutsch](docs/README.de.md) ·
[Français](docs/README.fr.md) ·
[Español](docs/README.es.md) ·
[日本語](docs/README.ja.md)

No subscription · No account login · 100% offline multi-language proofreading · Local SRS flashcards with Edge Natural neural voices

</div>

---

## Table of Contents

1. [How to Add Offline Language Packs (Example: Finnish)](#1-how-to-add-offline-language-packs-example-finnish)
2. [Natural Neural Pronunciation & Per-Language Voices (New in v2.1.0)](#2-natural-neural-pronunciation--per-language-voices-new-in-v210)
3. [Interface Preview](#3-interface-preview)
4. [Core Features](#4-core-features)
5. [Global Hotkeys](#5-global-hotkeys)
6. [Download & Quick Start](#6-download--quick-start)
7. [Build from Source](#7-build-from-source)

---

## 1. How to Add Offline Language Packs (Example: Finnish)

HarperWin ships with the built-in **Harper English grammar & spell engine** out of the box. For 21 additional languages (**Finnish, Swedish, German, Norwegian, Danish, French, Spanish, Italian, Portuguese, Dutch, Chinese, Japanese, Korean, Polish, Russian, etc.**), HarperWin uses Windows' native **`ISpellChecker` offline language packs** — completely free, 100% local, and requiring **no API key**.

> **Tip:** The language dropdown is ordered for Nordic & European learners: **English → Finnish (`Suomi`) → Swedish (`Svenska`) → German (`Deutsch`) → Norwegian (`Norsk`) → ...**

### Method 1: One-Click Install Inside HarperWin (Recommended — Finnish Example)

<p align="center">
  <img src="docs/screenshots/finnish-lang-pack.png" alt="Add Finnish Offline Language Pack" width="820" />
</p>

1. Open **HarperWin Settings** (double-click the HarperWin tray icon in the bottom-right taskbar or press `Ctrl+Alt+H`).
2. In the bottom card (**Multi-Language Proofreading & Hotkeys**), open the **Proofread Lang** dropdown in the top-right corner.
3. Find **Finnish (`芬兰语 Suomi`)** right below **English ✓**, and click the green **Add Pack (`添加语言包`)** button next to it:
   - A green **`✓`** means the offline language pack is already installed and ready to use.
   - Clicking **Add Pack** triggers a Windows administrator prompt (UAC) — click **Yes**.
4. HarperWin silently installs the official Windows Basic Typing capability (`Language.Basic~~~fi-FI~0.0.1.0`) in the background (typically 15–60 seconds).
5. Once complete, a green **`✓`** appears next to **Finnish (`Suomi`)**. Select it (or leave it on **Auto Detect**) to enjoy instant offline Finnish proofreading across any editor, browser, or chat app!

### Method 2: Manual Install via Windows Settings (For Restricted/Enterprise PCs)

1. Open **Windows Settings** (`Win + I`) → **Time & language** → **Language & region**.
2. Click **Add a language**, search for **Suomi (Finnish)**, and click **Next**.
3. Keep only **Basic typing** checked (no need for Speech or Windows display language) and click **Install**.
4. Return to **HarperWin Settings** and reopen the language dropdown — **Finnish ✓** will light up automatically.

### Method 3 (Optional): Custom LLM API for Deep Contextual Rewriting

If you also want deep sentence-level grammar polishing in Finnish, German, English, etc., click **Translate / LLM API** in Settings and enter any OpenAI-compatible endpoint (**DeepSeek / OpenAI / local Ollama**).

---

## 2. Natural Neural Pronunciation & Per-Language Voices (New in v2.1.0)

<p align="center">
  <img src="docs/screenshots/voice-settings.png" alt="Per-Language Edge Natural Voice Settings" width="820" />
</p>

- **Automatic Edge `Online (Natural)` Neural Voices**: Says goodbye to robotic legacy Windows SAPI5 voices (`Microsoft Zira`). Both `HarperStudy` and `HarperWin` automatically prioritize studio-quality Microsoft Edge neural voices per language — e.g., **Aria / Emma / Andrew** (English), **Noora / Harri** (Finnish), **Sofie** (Swedish), **Katja** (German), **Denise** (French), **Elvira** (Spanish), **Nanami** (Japanese), and **Xiaoxiao** (Chinese).
- **Per-Language Voice Selection & Instant Preview**: Click **🎙 Voices** in `HarperStudy` or `HarperWin Settings` to choose your favorite voice independently for each of 11 languages, adjust playback speed (`0.70x ~ 1.30x`), and click **▶ Preview** to audition immediately. Settings sync automatically across both apps.
- **Smart Card Language Detection**: Automatically detects each flashcard's language from its deck name (e.g., `Finnish::Daily`, `芬兰语::日常`, `German`) and text heuristics so every language speaks with its own native voice — including in the native bottom-right desktop flashcard popup.

---

## 3. Interface Preview

### HarperWin Settings
Minimalist dark UI (with light/dark toggle), 8-language auto-OS interface, launch at startup, scheduled flashcard engine, and multi-language proofreading:

<p align="center">
  <img src="docs/screenshots/harperwin-settings.png" alt="HarperWin Settings" width="820" />
</p>

### Multi-Select Popup Study Decks
Anki-style nested sub-decks (`Parent::Child`). Click **📂 Select Decks ▾** to pick multiple decks for bottom-right timed review popups (selecting a parent automatically includes all nested sub-decks):

<p align="center">
  <img src="docs/screenshots/popup-study-decks.png" alt="Multi-Select Popup Study Decks" width="820" />
</p>

### HarperStudy Local Vocabulary & SRS Flashcards
12-week review heatmap, SM-2 spaced repetition, flashcards, spelling & cloze active recall, and Markdown / CSV export:

<p align="center">
  <img src="docs/screenshots/harperstudy-review.png" alt="HarperStudy Flashcard Review" width="820" />
</p>

### Nested Deck Tree & Live Popup Bell Toggle
Create, rename, or delete nested decks in **📂 Manage Decks** and toggle **`🔔 Popup` / `🔕 Off`** on any deck row with instant two-way sync to `HarperWin`:

<p align="center">
  <img src="docs/screenshots/harperstudy-decks.png" alt="HarperStudy Deck Tree Manager" width="820" />
</p>

---

## 4. Core Features

- **System-Wide Offline Multi-Language Proofreading**: Bubble hints (`F2` to accept), real-time auto-replace, or manual hotkey (`Ctrl+Alt+G`); built-in Harper English engine (US/UK/CA/AU dialects + custom whitelist) + 21 Windows offline language packs.
- **Live Input Translate HUD (`Ctrl+Alt+T`)**: Rounded dark floating bar that translates as you type and commits straight into any active app on `Enter`.
- **Global Lookup & Save (`Alt+Q`, customizable)**: Highlight any word or sentence anywhere to look it up and save directly to a chosen deck (automatically remembering your latest default deck).
- **Scheduled Bottom-Right Flashcard Popups**: Custom interval (`0.1 ~ 1440` min), batch size (`1 ~ 100` cards), multi-deck tree selection, and natural multi-language audio playback.
- **HarperStudy Standalone Vocabulary App**: 100% local `vocab.json` & `config.json`, nested decks, flashcards, spelling/cloze recall, 12-week heatmap, and Markdown/CSV export.
- **Ultra-Light & Privacy-First**: Pure Rust native binaries, tiny tray footprint, optional Windows Startup, isolated extension-free app window with zero sign-in popups.

---

## 5. Global Hotkeys

| Hotkey | Action | Customizable |
| :--- | :--- | :---: |
| `Alt + Q` | Look up selected word/sentence & save to a study deck | ✅ Record in Settings |
| `Ctrl + Alt + T` | Toggle Live Input Translate HUD (`Enter` to insert) | — |
| `Ctrl + Alt + G` | Manually proofread & fix selected text | — |
| `F2` | Accept current proofreading bubble suggestion | — |
| `Ctrl + Alt + H` | Open **HarperWin Settings** | — |

---

## 6. Download & Quick Start

1. Go to the **[Releases](https://github.com/Bluck2022/HarperWin/releases)** page and download **`HarperWin-v2.1.0-win-x64.zip`** (or both `HarperWin.exe` and `HarperStudy.exe`).
2. Extract both `.exe` files into the same folder.
3. Double-click **`HarperWin.exe`** to launch (portable, no installer needed; Windows 10/11 x64).

---

## 7. Build from Source

```powershell
git clone https://github.com/Bluck2022/HarperWin.git
cd HarperWin
cargo build --release --bins
```

Outputs: `target\release\HarperWin.exe` and `target\release\HarperStudy.exe`.

---

## License

[MIT License](LICENSE)
