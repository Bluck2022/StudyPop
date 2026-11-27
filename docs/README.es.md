<div align="center">

<img src="assets/harper_win_icon.png" alt="HarperWin Icon" width="96" height="96" />

# HarperWin & HarperStudy

**Suite ligera para Windows en Rust puro: corrección multilingüe sin conexión, traducción en vivo, voces neuronales naturales y tarjetas SRS locales**

![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20(x64)-0078D4?style=flat-square&logo=windows)
![Version](https://img.shields.io/badge/Release-v2.1.0-10B981?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-3B82F6?style=flat-square)

**🌐 Idioma:**
[English](../README.md) ·
[简体中文](README.zh-CN.md) ·
[Suomi](README.fi.md) ·
[Svenska](README.sv.md) ·
[Deutsch](README.de.md) ·
[Français](README.fr.md) ·
**Español** ·
[日本語](README.ja.md)

</div>

---

## 1. Cómo añadir paquetes de idioma sin conexión (Ejemplo: Finés)

El inglés viene integrado con el motor **Harper**. Para otros 21 idiomas (**finés, sueco, alemán, francés, español, japonés, chino, etc.**), HarperWin usa **`ISpellChecker`** nativo de Windows, 100 % sin conexión y sin clave API.

### Método 1: Instalación en un clic dentro de la app (Recomendado — Ejemplo Finés)

<p align="center">
  <img src="screenshots/finnish-lang-pack.png" alt="Añadir paquete de idioma finés" width="820" />
</p>

1. Abre **HarperWin Ajustes** (`Ctrl+Alt+H` o doble clic en el icono de la bandeja).
2. Despliega **Idioma** en la tarjeta inferior de corrección multilingüe.
3. Haz clic en el botón verde **Añadir paquete** junto a **Finés (`Suomi`)** y acepta el aviso de administrador de Windows (**Sí**).
4. Windows instalará `Language.Basic~~~fi-FI~0.0.1.0` en segundo plano (15–60 s). Cuando aparezca el **`✓`** verde, ¡la corrección sin conexión estará lista!

### Método 2: Desde la Configuración de Windows

Abre **Configuración** (`Win + I`) → **Hora e idioma** → **Idioma y región** → **Agregar un idioma** → busca **Suomi (Finés)** y marca únicamente **Escritura básica (Basic typing)**.

---

## 2. Voces neuronales naturales de Edge por idioma (Nuevo en v2.1.0)

<p align="center">
  <img src="screenshots/voice-settings.png" alt="Configuración de voces" width="820" />
</p>

- Elige automáticamente las voces **`Online (Natural)`** de Microsoft Edge (**Elvira / Alvaro** en español, **Noora / Harri** en finés, **Aria / Andrew** en inglés, **Katja** en alemán).
- Pulsa **🎙 Voces** para seleccionar una voz distinta para cada idioma, ajustar la velocidad (`0.70x ~ 1.30x`) y probarla al instante (**▶**).

---

## 3. Vista previa, Atajos y Descarga

<p align="center">
  <img src="screenshots/harperwin-settings.png" alt="HarperWin Ajustes" width="820" />
</p>

<p align="center">
  <img src="screenshots/harperstudy-review.png" alt="HarperStudy Vocabulario" width="820" />
</p>

| Atajo | Función |
| :--- | :--- |
| `Alt + Q` | Buscar texto seleccionado y guardarlo en un mazo (personalizable) |
| `Ctrl + Alt + T` | Abrir barra de traducción en vivo (`Enter` para insertar) |
| `Ctrl + Alt + G` | Corregir texto seleccionado manualmente |
| `F2` | Aceptar sugerencia de corrección |
| `Ctrl + Alt + H` | Abrir **HarperWin Ajustes** |

Descarga **`HarperWin-v2.1.0-win-x64.zip`** en **[Releases](https://github.com/Bluck2022/HarperWin/releases)**, descomprime ambos `.exe` en la misma carpeta y ejecuta `HarperWin.exe`. ([Licencia MIT](../LICENSE))
