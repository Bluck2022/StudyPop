<div align="center">

<img src="assets/harper_win_icon.png" alt="HarperWin Icon" width="96" height="96" />

# HarperWin & HarperStudy

**純 Rust 製 Windows 向け軽量ツール：多言語オフライン校正・リアルタイム入力翻訳・自然なニューラル音声・ローカル単語帳スイート**

![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20(x64)-0078D4?style=flat-square&logo=windows)
![Version](https://img.shields.io/badge/Release-v2.1.0-10B981?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-3B82F6?style=flat-square)

**🌐 言語：**
[English](../README.md) ·
[简体中文](README.zh-CN.md) ·
[Suomi](README.fi.md) ·
[Svenska](README.sv.md) ·
[Deutsch](README.de.md) ·
[Français](README.fr.md) ·
[Español](README.es.md) ·
**日本語**

</div>

---

## 1. オフライン言語パックの追加方法（例：フィンランド語）

英語は内蔵の **Harper** エンジンで即座に利用できます。その他 21 言語（**フィンランド語、スウェーデン語、ドイツ語、フランス語、スペイン語、日本語、中国語など**）は Windows 標準の **`ISpellChecker`** を利用し、API キー不要・100% オフラインで動作します。

### 方法 1：アプリ内からワンクリックで追加（推奨・フィンランド語の例）

<p align="center">
  <img src="screenshots/finnish-lang-pack.png" alt="フィンランド語言語パックの追加" width="820" />
</p>

1. **HarperWin 設定**を開きます（トレイアイコンをダブルクリック、または `Ctrl+Alt+H`）。
2. 下部カード右上の **校正言語** ドロップダウンを開きます。
3. 英語 ✓ のすぐ下にある **フィンランド語 (`Suomi`)** の横の緑色 **言語パック追加** ボタンをクリックし、Windows の管理者確認（UAC）で **はい** を選択します。
4. バックグラウンドで `Language.Basic~~~fi-FI~0.0.1.0` が自動インストールされ（約 15〜60 秒）、緑色の **`✓`** が表示されればオフライン校正が使えます！

### 方法 2：Windows 設定から手動追加

**Windows 設定**（`Win + I`）→ **時刻と言語** → **言語と地域** → **言語の追加** から **Suomi（フィンランド語）** を選び、**基本入力（Basic typing）** のみチェックしてインストールします。

---

## 2. 言語別 Edge 自然ニューラル音声（v2.1.0 新機能）

<p align="center">
  <img src="screenshots/voice-settings.png" alt="音声設定" width="820" />
</p>

- Microsoft Edge 内蔵の **`Online (Natural)`** ニューラル音声を言語ごとに自動優先選択（日本語 **Nanami / Keita**、英語 **Aria / Andrew**、フィンランド語 **Noora / Harri**、ドイツ語 **Katja** など）。
- **🎙 音声設定** から言語別に好みの話者を選択・速度調整（`0.70x ~ 1.30x`）・即時試聴（**▶**）が可能です。

---

## 3. 画面プレビュー・ショートカット・ダウンロード

<p align="center">
  <img src="screenshots/harperwin-settings.png" alt="HarperWin 設定" width="820" />
</p>

<p align="center">
  <img src="screenshots/harperstudy-review.png" alt="HarperStudy 単語帳" width="820" />
</p>

| ショートカット | 機能 |
| :--- | :--- |
| `Alt + Q` | 選択した単語・例文を検索してデッキへ保存（変更可能） |
| `Ctrl + Alt + T` | 入力翻訳バーを開く（`Enter` で確定入力） |
| `Ctrl + Alt + G` | 選択テキストを手動校正 |
| `F2` | 吹き出しの修正案を適用 |
| `Ctrl + Alt + H` | **HarperWin 設定**を開く |

**[Releases](https://github.com/Bluck2022/HarperWin/releases)** から **`HarperWin-v2.1.0-win-x64.zip`** をダウンロードして解凍し、`HarperWin.exe` を起動してください。（[MIT ライセンス](../LICENSE)）
