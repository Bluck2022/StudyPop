<div align="center">

<img src="assets/harper_win_icon.png" alt="HarperWin Icon" width="96" height="96" />

# HarperWin & HarperStudy

**Leichtgewichtige Pure-Rust Windows-Suite für mehrsprachige Offline-Korrektur, Live-Übersetzung, natürliche neuronale Stimmen & lokales Karteikarten-Lernen**

![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20(x64)-0078D4?style=flat-square&logo=windows)
![Version](https://img.shields.io/badge/Release-v2.1.0-10B981?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-3B82F6?style=flat-square)

**🌐 Sprache:**
[English](../README.md) ·
[简体中文](README.zh-CN.md) ·
[Suomi](README.fi.md) ·
[Svenska](README.sv.md) ·
**Deutsch** ·
[Français](README.fr.md) ·
[Español](README.es.md) ·
[日本語](README.ja.md)

</div>

---

## 1. Offline-Sprachpakete hinzufügen (Beispiel: Finnisch)

Englisch funktioniert sofort dank der integrierten **Harper**-Engine. Für 21 weitere Sprachen (**Finnisch, Schwedisch, Deutsch, Norwegisch, Dänisch, Französisch, Spanisch, Japanisch usw.**) nutzt HarperWin die nativen **Windows `ISpellChecker`-Sprachpakete** — 100 % offline und ohne API-Key.

### Methode 1: Ein-Klick-Installation in der App (Empfohlen — Beispiel Finnisch)

<p align="center">
  <img src="screenshots/finnish-lang-pack.png" alt="Finnisches Sprachpaket hinzufügen" width="820" />
</p>

1. Öffnen Sie **HarperWin Einstellungen** (`Ctrl+Alt+H` oder Doppelklick auf das Tray-Symbol).
2. Klicken Sie unten rechts auf das Auswahlfeld **Sprache**.
3. Klicken Sie neben **Finnisch (`Suomi`)** (direkt unter Englisch ✓) auf die grüne Schaltfläche **Sprachpaket** und bestätigen Sie die Windows-UAC-Abfrage mit **Ja**.
4. Das offizielle Windows-Paket `Language.Basic~~~fi-FI~0.0.1.0` wird automatisch im Hintergrund installiert (ca. 15–60 Sek.). Sobald das grüne **`✓`** erscheint, ist die Offline-Korrektur sofort einsatzbereit!

### Methode 2: Manuell über Windows-Einstellungen

Öffnen Sie **Windows-Einstellungen** (`Win + I`) → **Zeit und Sprache** → **Sprache und Region** → **Sprache hinzufügen** → **Suomi (Finnisch)** wählen und nur **Standardeingabe (Basic typing)** installieren.

---

## 2. Natürliche Edge-Stimmen pro Sprache (Neu in v2.1.0)

<p align="center">
  <img src="screenshots/voice-settings.png" alt="Stimmen-Einstellungen" width="820" />
</p>

- Verwendet standardmäßig die hochwertigen **`Online (Natural)`**-Stimmen von Microsoft Edge (**Katja / Conrad** für Deutsch, **Noora / Harri** für Finnisch, **Aria / Andrew** für Englisch, **Sofie** für Schwedisch).
- Über **🎙 Stimmen** lässt sich für jede Sprache individuell die bevorzugte Stimme und Geschwindigkeit (`0.70x ~ 1.30x`) wählen und sofort probehören (**▶**).

---

## 3. Vorschau, Kürzel & Download

<p align="center">
  <img src="screenshots/harperwin-settings.png" alt="HarperWin Einstellungen" width="820" />
</p>

<p align="center">
  <img src="screenshots/harperstudy-review.png" alt="HarperStudy Vokabeln" width="820" />
</p>

| Tastenkürzel | Funktion |
| :--- | :--- |
| `Alt + Q` | Markiertes Wort nachschlagen & im Stapel speichern (anpassbar) |
| `Ctrl + Alt + T` | Live-Übersetzungsleiste öffnen (`Enter` zum Einfügen) |
| `Ctrl + Alt + G` | Markierten Text manuell prüfen & korrigieren |
| `F2` | Korrekturvorschlag übernehmen |
| `Ctrl + Alt + H` | **HarperWin Einstellungen** öffnen |

Laden Sie **`HarperWin-v2.1.0-win-x64.zip`** unter **[Releases](https://github.com/Bluck2022/HarperWin/releases)** herunter, entpacken Sie beide `.exe`-Dateien in denselben Ordner und starten Sie `HarperWin.exe`. ([MIT-Lizenz](../LICENSE))
