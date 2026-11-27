<div align="center">

<img src="assets/harper_win_icon.png" alt="HarperWin Icon" width="96" height="96" />

# HarperWin & HarperStudy

**Lättviktig Windows-svit i ren Rust för offline-rättstavning på flera språk, direktöversättning, naturliga neurala röster och lokala flashcards**

![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20(x64)-0078D4?style=flat-square&logo=windows)
![Version](https://img.shields.io/badge/Release-v2.1.0-10B981?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-3B82F6?style=flat-square)

**🌐 Språk:**
[English](../README.md) ·
[简体中文](README.zh-CN.md) ·
[Suomi](README.fi.md) ·
**Svenska** ·
[Deutsch](README.de.md) ·
[Français](README.fr.md) ·
[Español](README.es.md) ·
[日本語](README.ja.md)

</div>

---

## 1. Så lägger du till offline-språkpaket (Exempel: Finska / Svenska)

Engelska fungerar direkt via den inbyggda **Harper**-motorn. För 21 andra språk (**finska, svenska, tyska, norska, danska, franska, spanska m.fl.**) använder HarperWin Windows inbyggda **`ISpellChecker`** helt offline och utan API-nyckel.

### Metod 1: Ett klick i appen (Rekommenderas — t.ex. Finska `Suomi`)

<p align="center">
  <img src="screenshots/finnish-lang-pack.png" alt="Lägg till språkpaket" width="820" />
</p>

1. Öppna **HarperWin Inställningar** (`Ctrl+Alt+H` eller dubbelklicka på systemfältsikonen).
2. Öppna språklistan **Språk** längst ner till höger.
3. Klicka på den gröna knappen **Lägg till paket** bredvid **Finska (`Suomi`)** (eller **Svenska**) och klicka **Ja** i Windows UAC-rutan.
4. Windows installerar `Language.Basic~~~fi-FI~0.0.1.0` (15–60 s) i bakgrunden. När en grön **`✓`** visas är offline-rättstavningen klar!

### Metod 2: Via Windows-inställningar

Öppna **Inställningar** (`Win + I`) → **Tid och språk** → **Språk och region** → **Lägg till ett språk** → välj t.ex. **Suomi (Finska)** och markera endast **Grundläggande skrift (Basic typing)**.

---

## 2. Naturliga Edge-röster per språk (Nytt i v2.1.0)

<p align="center">
  <img src="screenshots/voice-settings.png" alt="Röstinställningar" width="820" />
</p>

- Prioriterar automatiskt Microsoft Edges **`Online (Natural)`**-röster för varje språk (**Sofie / Mattias** för svenska, **Noora / Harri** för finska, **Aria / Andrew** för engelska, **Katja** för tyska).
- Öppna **🎙 Röster** för att välja din favoritröst per språk, justera hastighet (`0.70x ~ 1.30x`) och förhandslyssna (**▶**) direkt.

---

## 3. Gränssnitt, Genvägar & Nedladdning

<p align="center">
  <img src="screenshots/harperwin-settings.png" alt="HarperWin Inställningar" width="820" />
</p>

<p align="center">
  <img src="screenshots/harperstudy-review.png" alt="HarperStudy Ordlista" width="820" />
</p>

| Genväg | Funktion |
| :--- | :--- |
| `Alt + Q` | Slå upp markerat ord och spara i valfri kortlek (anpassningsbar) |
| `Ctrl + Alt + T` | Öppna direktöversättningsfältet (`Enter` klistrar in) |
| `Ctrl + Alt + G` | Rätta markerad text manuellt |
| `F2` | Godkänn rättstavningsförslag |
| `Ctrl + Alt + H` | Öppna **HarperWin Inställningar** |

Ladda ner **`HarperWin-v2.1.0-win-x64.zip`** från **[Releases](https://github.com/Bluck2022/HarperWin/releases)**, packa upp och kör `HarperWin.exe`. ([MIT-licens](../LICENSE))
