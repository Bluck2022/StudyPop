<div align="center">

<img src="assets/harper_win_icon.png" alt="HarperWin Icon" width="96" height="96" />

# HarperWin & HarperStudy

**Kevyt puhtaasti Rustilla toteutettu Windows-työkalupaketti: offline-monikielinen oikoluku, reaaliaikainen syöttökäännös, luonnolliset neuroverkkopuheäänet ja paikallinen kertauskorttisovellus**

![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20(x64)-0078D4?style=flat-square&logo=windows)
![Version](https://img.shields.io/badge/Release-v2.1.0-10B981?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-3B82F6?style=flat-square)

**🌐 Kieli:**
[English](../README.md) ·
[简体中文](README.zh-CN.md) ·
**Suomi** ·
[Svenska](README.sv.md) ·
[Deutsch](README.de.md) ·
[Français](README.fr.md) ·
[Español](README.es.md) ·
[日本語](README.ja.md)

</div>

---

## 1. Offline-kielipaketin lisääminen (Esimerkki: Suomi)

HarperWin sisältää valmiiksi sisäänrakennetun **Harper-englannin kielioppi- ja oikeinkirjoitusmoottorin**. Muille 21 kielelle (**suomi, ruotsi, saksa, norja, tanska, ranska, espanja, japani, kiina jne.**) se hyödyntää Windowsin omaa **`ISpellChecker`-kielipakettia** 100 % paikallisesti ilman API-avainta.

### Tapa 1: Yhden napsautuksen asennus sovelluksessa (Suositeltu — Suomi)

<p align="center">
  <img src="screenshots/finnish-lang-pack.png" alt="Suomen kielipaketin lisääminen" width="820" />
</p>

1. Avaa **HarperWin Asetukset** (kaksoisnapsauta tehtäväpalkin kuvaketta tai paina `Ctrl+Alt+H`).
2. Avaa alimman kortin oikeasta yläkulmasta **Kieli / Proofread Lang** -valikko.
3. Etsi **Suomi** heti **English ✓** -rivin alapuolelta ja napsauta vihreää **Lisää paketti (`添加语言包`)** -painiketta.
4. Hyväksy Windowsin UAC-vahvistus (**Kyllä**). Sovellus asentaa taustalla virallisen `Language.Basic~~~fi-FI~0.0.1.0` -paketin (n. 15–60 s).
5. Kun vihreä **`✓`** ilmestyy **Suomi**-riville, valitse se (tai pidä **Automaattinen** päällä) ja nauti offline-oikoluvusta missä tahansa ohjelmassa!

### Tapa 2: Manuaalinen asennus Windowsin asetuksista

1. Avaa **Windowsin asetukset** (`Win + I`) → **Aika ja kieli** → **Kieli ja alue**.
2. Napsauta **Lisää kieli**, etsi **Suomi** ja valitse vain **Peruskirjoitus (Basic typing)** → **Asenna**.
3. Avaa kielivalikko uudelleen HarperWinissä — **Suomi ✓** aktivoituu automaattisesti.

---

## 2. Luonnolliset Edge-neuroverkkopuheäänet (Uutta v2.1.0)

<p align="center">
  <img src="screenshots/voice-settings.png" alt="Monikieliset puheääniasetukset" width="820" />
</p>

- Valitsee automaattisesti Microsoft Edgen **`Online (Natural)`** -neuroverkkoäänet jokaiselle kielelle (esim. **Noora / Harri** suomeksi, **Aria / Andrew** englanniksi, **Sofie** ruotsiksi, **Katja** saksaksi).
- Napsauta **🎙 Äänet** (`HarperStudy` / `HarperWin`) valitaksesi oman suosikkiäänen kullekin kielelle erikseen, säätääksesi puhenopeutta (`0.70x ~ 1.30x`) ja esikuunnellaksesi (**▶**) välittömästi.

---

## 3. Käyttöliittymä ja pääominaisuudet

<p align="center">
  <img src="screenshots/harperwin-settings.png" alt="HarperWin Asetukset" width="820" />
</p>

<p align="center">
  <img src="screenshots/harperstudy-review.png" alt="HarperStudy Sanasto" width="820" />
</p>

- **Monikielinen oikoluku**: Kuplavihje (`F2` hyväksy), automaattinen korjaus tai manuaalinen (`Ctrl+Alt+G`).
- **Reaaliaikainen käännöspalkki (`Ctrl+Alt+T`)**: Kääntää kirjoittaessa ja syöttää tekstin `Enter`-näppäimellä.
- **Pikahaku ja tallennus (`Alt+Q`)**: Tallenna sanoja ja lauseita sisäkkäisiin korttipakkoihin (`Suomi::Arki`).
- **Ajastetut ponnahduskortit**: Valitse vapaasti useita korttipakkoja ja synkronoi suoraan **HarperStudy**-sanaston kanssa.

## 4. Pikanäppäimet & Lataus

| Pikanäppäin | Toiminto |
| :--- | :--- |
| `Alt + Q` | Pikahaku ja tallennus korttipakkaan (muokattavissa) |
| `Ctrl + Alt + T` | Reaaliaikainen käännöspalkki |
| `Ctrl + Alt + G` | Manuaalinen oikoluku |
| `F2` | Hyväksy oikolukuehdotus |
| `Ctrl + Alt + H` | Avaa **HarperWin Asetukset** |

Lataa uusin versio **[Releases](https://github.com/Bluck2022/HarperWin/releases)** -sivulta (`HarperWin-v2.1.0-win-x64.zip`), pura samaan kansioon ja käynnistä `HarperWin.exe`. ([MIT-lisenssi](../LICENSE))
