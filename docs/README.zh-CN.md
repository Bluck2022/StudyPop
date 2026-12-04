<div align="center">

<img src="assets/harper_win_icon.png" alt="StudyPop Icon" width="96" height="96" />

# StudyPop

**纯 Rust 打造的 Windows 轻量级多语种离线纠错、划词多释义查词、实时双向输入翻译与间隔重复单词本套件**

![Platform](https://img.shields.io/badge/Platform-Windows%20%7C%20macOS%20%7C%20Ubuntu%20Linux-0078D4?style=flat-square)
![Language](https://img.shields.io/badge/Built%20with-Pure%20Rust-DEA584?style=flat-square&logo=rust)
![Offline](https://img.shields.io/badge/Proofreading-100%25%20Offline-10B981?style=flat-square)
![Version](https://img.shields.io/badge/Release-v3.8.0-10B981?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-3B82F6?style=flat-square)

**🌐 选择文档语言：**
[English](../README.md) ·
**简体中文** ·
[Suomi](README.fi.md) ·
[Svenska](README.sv.md) ·
[Deutsch](README.de.md) ·
[Français](README.fr.md) ·
[Español](README.es.md) ·
[日本語](README.ja.md)

无需订阅 · 无需登录 · 100% 离线多语种纠错 · 多语种自然发音 · 本地绿色便携闪卡复习

</div>

---

## 目录

1. [软件界面与核心场景一览](#1-软件界面与核心场景一览)
2. [核心功能介绍](#2-核心功能介绍)
3. [如何添加离线语言包（以芬兰语为例）](#3-如何添加离线语言包以芬兰语为例)
4. [多语种自然发音设置](#4-多语种自然发音设置)
5. [全局快捷键一览](#5-全局快捷键一览)
6. [下载与快速开始](#6-下载与快速开始)
7. [从源码编译](#7-从源码编译)

---

## 1. 软件界面与核心场景一览

### 1.1 实时离线英语与多语种语法纠错
在任意聊天工具、浏览器或编辑器中打字时自动检测语法与拼写错误（支持自定义停顿触发延迟 `0.8s / 1.5s / 2.5s / 4.0s` 或任意秒数），原句红波浪标错，按 `F2` 一键替换修正，并支持直接加入单词本：

<p align="center">
  <img src="screenshots/grammar-proofread.png" alt="StudyPop 语法纠错卡片" width="760" />
</p>

### 1.2 全局快捷键划词查词（`Ctrl+Q`）
选中任意单词或句子即可查看音标、按词性分组的多重释义与英英词典释义，支持 22 种目标翻译语言，一键收藏到指定多级卡片组：

<p align="center">
  <img src="screenshots/word-lookup.png" alt="StudyPop 快捷键取词弹窗" width="760" />
</p>

### 1.3 实时双向输入翻译悬浮条（`Ctrl+Alt+T`）
随时唤起深色圆角翻译输入框，边打字边实时双向翻译，按 `Enter` 直接将译文上屏到当前活跃软件：

<p align="center">
  <img src="screenshots/live-translate-hud.png" alt="StudyPop 实时输入双向翻译悬浮条" width="760" />
</p>

### 1.4 右下角定时闪卡学习弹窗
在工作间隙无打扰推送右下角学习卡片，支持自动朗读、按题型智能调整窗口大小以及 SM-2 间隔重复四档评分：

<p align="center">
  <img src="screenshots/popup-flashcard.png" alt="StudyPop 右下角定时学习弹窗" width="480" />
</p>

### 1.5 单词本与间隔重复复习工作台（`StudyPopVocab`）
内置 12 周复习热力图、SM-2 遗忘曲线调度、19 种 Anki 级题型、多级嵌套卡片组管理以及离线 `.apkg` / `.csv` / `.md` 导入导出：

<p align="center">
  <img src="screenshots/harperstudy-review.png" alt="StudyPop 单词本闪卡复习界面" width="840" />
</p>

<p align="center">
  <img src="screenshots/harperstudy-decks.png" alt="StudyPop 多级卡片组管理" width="840" />
</p>

### 1.6 全新双栏侧边栏设置与多选弹出卡片组
支持 8 国语言界面切换、深浅主题、开机静默自启、多选弹出学习卡片组以及版本更新检查：

<p align="center">
  <img src="screenshots/harperwin-settings.png" alt="StudyPop 设置主界面" width="820" />
</p>

<p align="center">
  <img src="screenshots/popup-study-decks.png" alt="多选弹出学习卡片组" width="820" />
</p>

---

## 2. 核心功能介绍

- **全系统离线多语种纠错**：内置英语语法与拼写引擎（开箱即用，零延迟），外加 21 种 Windows 离线语言包（芬兰语、瑞典语、德语、挪威语、丹麦语、法语、西班牙语、意大利语、葡萄牙语、荷兰语、中文、日语、韩语、波兰语、俄语等）；支持自定义停顿触发延迟（`0.3s – 10.0s`）与个人白名单词典。
- **多释义划词取词（默认 `Ctrl+Q`，可自定义录制）**：完整展示音标、按词性归类的多重释义以及英文词典释义，支持 22 种目标翻译语言，并自动记住默认收藏卡片组。
- **实时双向输入翻译悬浮条（`Ctrl+Alt+T`）**：边输入边翻译，`Enter` 一键上屏；支持免费极速翻译，也可接入任意兼容 OpenAI 的大模型 API（DeepSeek / OpenAI / 本地 Ollama）。
- **19 种 Anki 级内置题型（100% 离线）**：单词、句子、问答题、双向记忆、多重挖空（`{{c1::...}}`）、正反双图卡片、图片遮挡、拼写听写、判断题、单选/多选题、离线 LaTeX 数学公式、9 语言代码高亮编程题、排序题、连线匹配题、音频听力、视频学习、错题本与情景应用题。
- **自适应定时闪卡弹窗**：默认锚定右下角不遮挡屏幕中心，按卡片题型自动缩放，支持 **智能循环** 与 **仅到期** 模式、弹出自动朗读开关，并与单词本 `🔔 弹窗` 开关实时双向同步。
- **8 国语言全界面本地化**：支持英文、简体中文、芬兰语、瑞典语、德语、法语、西班牙语和日语一键切换。
- **绿色便携与隐私优先**：纯 Rust 原生双程序（`StudyPop.exe` + `StudyPopVocab.exe`），数据完全保存在本地目录，支持静默开机自启与轻量级远程更新检测。

---

## 3. 如何添加离线语言包（以芬兰语为例）

StudyPop 开箱即用支持英语离线纠错；其余 21 种语言可直接调用 Windows 官方离线语言包，免费、无需联网、无需 API Key。

<p align="center">
  <img src="screenshots/finnish-lang-pack.png" alt="添加芬兰语离线语言包" width="820" />
</p>

1. 打开 **StudyPop 设置**（双击右下角系统托盘图标或按 `Ctrl+Alt+H`），切换到 **纠错与热键**。
2. 点击右上角 **纠错语言** 下拉菜单。
3. 找到 **Suomi（芬兰语）**（或任意其他语言），点击右侧 **Add Pack（添加语言包）** 并允许 UAC 权限确认。
4. 安装完成后自动出现绿色 **`✓`**，即可在任意软件中使用离线纠错。

---

## 4. 多语种自然发音设置

<p align="center">
  <img src="screenshots/voice-settings.png" alt="多语种自然发音设置" width="820" />
</p>

- **按语种自动匹配自然发音**：在闪卡复习、右下角定时弹窗与划词查词中自动匹配清晰自然的多语种朗读。
- **独立发音人与语速调节**：在设置的 **语音与发音**（或单词本的 **发音**）中，可按语言分别选择喜欢的发音人、调节 `0.70x – 1.30x` 语速并即时试听，双端自动同步。
- **智能识别卡片语种**：结合卡片组名（如 `Finnish::Daily`、`German::Phrases`）与文本内容自动切换对应语种发音。

---

## 5. 全局快捷键一览

| 快捷键 | 功能说明 | 可自定义 |
| :--- | :--- | :---: |
| `Ctrl + Q` | 划词查词并收藏到指定学习卡片组 | ✅ 支持在设置中录制 |
| `Ctrl + Alt + T` | 唤起 / 收起实时双向输入翻译悬浮条（`Enter` 一键上屏） | — |
| `Ctrl + Alt + G` | 手动对当前选中文本执行语法与拼写纠错 | — |
| `F2` | 采纳当前悬浮卡片中的纠错建议 | — |
| `Ctrl + Alt + H` | 打开 **StudyPop 设置** 窗口 | — |

---

## 6. 下载与快速开始（怎么区分 `x86_64` 与 `arm64`？）

前往 **[Releases](https://github.com/Bluck2022/StudyPop/releases)** 页面，根据你的操作系统和 CPU 架构选择对应安装包：

| 操作系统 | CPU 架构说明 | 推荐下载文件 | 绿色便携包（可选） |
| :--- | :--- | :--- | :--- |
| **Windows 10 / 11** | **`x86_64`**（常规 Intel / AMD 64位电脑） | **`StudyPop-v3.8.0-win-x64.zip`** | `StudyPop.exe` + `StudyPopVocab.exe` |
| **macOS 12+（Apple 芯片）** | **`arm64`**（M1 / M2 / M3 / M4 系列 Mac） | **`StudyPop-v3.8.0-macos-arm64.zip`** | — |
| **macOS 12+（Intel 芯片）** | **`x86_64`**（老款 Intel 处理器 Mac） | **`StudyPop-v3.8.0-macos-x64.zip`** | — |
| **Ubuntu 桌面版 24.04+** | **`x86_64`**（即 **`amd64`**，常规 Intel / AMD 64位电脑） | **`studypop_3.8.0_amd64.deb`** | `StudyPop-v3.8.0-linux-amd64.tar.gz` |
| **Ubuntu 桌面版 24.04+** | **`arm64`**（即 **`aarch64`**，ARM 电脑 / 树莓派 / Mac 虚拟机） | **`studypop_3.8.0_arm64.deb`** | `StudyPop-v3.8.0-linux-arm64.tar.gz` |

> **小提示**：在 Ubuntu / Debian 系统中，**`amd64` 就是 `x86_64`（Intel 和 AMD 64 位电脑通用）**。如不确定自己的芯片架构，可在终端运行 `uname -m`：输出 `x86_64` 下载 **`amd64` / `x64`**，输出 `aarch64` 或 `arm64` 下载 **`arm64`**。

### Windows 快速开始
1. 解压 **`StudyPop-v3.8.0-win-x64.zip`** 到任意文件夹（确保 `StudyPop.exe` 与 `StudyPopVocab.exe` 在同一目录）。
2. 双击 **`StudyPop.exe`** 即可使用（绿色免安装）。

### macOS 快速开始
1. 解压 **`StudyPop-v3.8.0-macos-arm64.zip`**（M 系列芯片）或 **`StudyPop-v3.8.0-macos-x64.zip`**（Intel 芯片），将 **`StudyPop.app`** 拖入 `/Applications`。
2. 首次打开请右键点击 `StudyPop.app` → **打开**（或终端执行 `xattr -cr /Applications/StudyPop.app`），并在系统弹窗时授予 **辅助功能（Accessibility）** 权限，即可启用全局热键与实时离线纠错。

### Ubuntu 桌面版快速开始
1. 按 CPU 架构安装 `.deb` 安装包（普通 64 位电脑选 `amd64`，ARM 设备选 `arm64`）：
   ```bash
   sudo apt install ./studypop_3.8.0_amd64.deb   # x86_64 电脑
   # 或：
   sudo apt install ./studypop_3.8.0_arm64.deb   # arm64 / aarch64 设备
   ```
2. 在应用菜单中启动 **StudyPop**，点击顶部托盘菜单中的 **Setup Ubuntu Global Shortcuts**（或运行 `StudyPop --install-shortcuts`），即可在 Wayland 与 X11 下同时生效 `Ctrl+Q`、`Ctrl+Alt+T`、`Ctrl+Alt+G` 与 `Ctrl+Alt+H` 全局快捷键。
3. 可选：英语离线纠错开箱即用；如需其他语种离线拼写词典，可直接运行 `sudo apt install hunspell-fi hunspell-de-de hunspell-sv` 等安装。

---

## 7. 从源码编译

```powershell
git clone https://github.com/Bluck2022/StudyPop.git
cd StudyPop
cargo build --release --bins
```

---

## License

[MIT License](../LICENSE)
