<div align="center">

<img src="assets/harper_win_icon.png" alt="HarperWin Icon" width="96" height="96" />

# HarperWin & HarperStudy

**Suite Windows légère en Rust pur : correction multilingue hors ligne, traduction en direct, voix neuronales naturelles et cartes mémoire SRS locales**

![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20(x64)-0078D4?style=flat-square&logo=windows)
![Version](https://img.shields.io/badge/Release-v2.1.0-10B981?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-3B82F6?style=flat-square)

**🌐 Langue :**
[English](../README.md) ·
[简体中文](README.zh-CN.md) ·
[Suomi](README.fi.md) ·
[Svenska](README.sv.md) ·
[Deutsch](README.de.md) ·
**Français** ·
[Español](README.es.md) ·
[日本語](README.ja.md)

</div>

---

## 1. Ajouter un pack de langue hors ligne (Exemple : Finnois)

L'anglais fonctionne immédiatement grâce au moteur intégré **Harper**. Pour 21 autres langues (**finnois, suédois, allemand, français, espagnol, japonais, chinois, etc.**), HarperWin s'appuie sur **`ISpellChecker`** de Windows — 100 % hors ligne et sans clé API.

### Méthode 1 : Installation en un clic (Recommandée — Exemple Finnois)

<p align="center">
  <img src="screenshots/finnish-lang-pack.png" alt="Ajouter le pack finnois" width="820" />
</p>

1. Ouvrez **HarperWin Paramètres** (`Ctrl+Alt+H` ou double-clic sur l'icône de la barre des tâches).
2. Ouvrez le menu déroulant **Langue** dans la section de correction multilingue.
3. Cliquez sur le bouton vert **Ajouter pack** à côté de **Finnois (`Suomi`)**, puis acceptez l'invite UAC de Windows (**Oui**).
4. Windows installe `Language.Basic~~~fi-FI~0.0.1.0` en arrière-plan (15–60 s). Une coche verte **`✓`** confirme que la correction hors ligne est prête !

### Méthode 2 : Via les Paramètres Windows

Ouvrez **Paramètres** (`Win + I`) → **Heure et langue** → **Langue et région** → **Ajouter une langue** → choisissez **Suomi (Finnois)** et cochez uniquement **Saisie de base (Basic typing)**.

---

## 2. Voix neuronales Edge par langue (Nouveau v2.1.0)

<p align="center">
  <img src="screenshots/voice-settings.png" alt="Paramètres vocaux" width="820" />
</p>

- Sélectionne automatiquement les voix **`Online (Natural)`** de Microsoft Edge (**Denise / Henri** en français, **Noora / Harri** en finnois, **Aria / Andrew** en anglais, **Katja** en allemand).
- Cliquez sur **🎙 Voix** pour choisir une voix différente pour chaque langue, ajuster la vitesse (`0.70x ~ 1.30x`) et écouter un aperçu (**▶**).

---

## 3. Aperçu, Raccourcis & Téléchargement

<p align="center">
  <img src="screenshots/harperwin-settings.png" alt="HarperWin Paramètres" width="820" />
</p>

<p align="center">
  <img src="screenshots/harperstudy-review.png" alt="HarperStudy Vocabulaire" width="820" />
</p>

| Raccourci | Action |
| :--- | :--- |
| `Alt + Q` | Chercher le texte sélectionné et enregistrer dans un paquet |
| `Ctrl + Alt + T` | Barre de traduction en direct (`Entrée` pour insérer) |
| `Ctrl + Alt + G` | Corriger manuellement le texte sélectionné |
| `F2` | Accepter la suggestion de correction |
| `Ctrl + Alt + H` | Ouvrir **HarperWin Paramètres** |

Téléchargez **`HarperWin-v2.1.0-win-x64.zip`** sur **[Releases](https://github.com/Bluck2022/HarperWin/releases)**, extrayez les fichiers et lancez `HarperWin.exe`. ([Licence MIT](../LICENSE))
