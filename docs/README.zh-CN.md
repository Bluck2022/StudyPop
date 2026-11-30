<div align="center">

<img src="assets/harper_win_icon.png" alt="StudyPop Icon" width="96" height="96" />

# StudyPop

**纯 Rust 打造的 Windows 轻量级多语种离线纠错、实时输入翻译、自然神经语音朗读与本地间隔重复单词本套件**

![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20(x64)-0078D4?style=flat-square&logo=windows)
![Language](https://img.shields.io/badge/Built%20with-Pure%20Rust-DEA584?style=flat-square&logo=rust)
![Offline](https://img.shields.io/badge/Proofreading-100%25%20Offline-10B981?style=flat-square)
![Version](https://img.shields.io/badge/Release-v3.5.0-10B981?style=flat-square)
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

无需订阅 · 无需登录 · 无需配置 API 即可离线多语种纠错 · Edge 自然神经语音朗读 · 本地独立闪卡复习

</div>

---

## 目录

1. [如何添加离线语言包（以芬兰语为例）](#1-如何添加离线语言包以芬兰语为例)
2. [多语种 Edge 自然神经语音与自选发音人（v3.0.0 新增）](#2-多语种-edge-自然神经语音与自选发音人v210-新增)
3. [软件界面一览](#3-软件界面一览)
4. [核心功能介绍](#4-核心功能介绍)
5. [全局快捷键一览](#5-全局快捷键一览)
6. [下载与快速开始](#6-下载与快速开始)
7. [从源码编译](#7-从源码编译)

---

## 1. 如何添加离线语言包（以芬兰语为例）

StudyPop 内置 **Harper 英语语法与拼写引擎**（开箱即用，零延迟），其余 21 种语言（**芬兰语、瑞典语、德语、挪威语、丹麦语、法语、西班牙语、意大利语、葡萄牙语、荷兰语、中文、日语、韩语、波兰语、俄语等**）默认采用 **Windows 系统原生 `ISpellChecker` 离线语言包** 实现 **100% 本地离线拼写与词形纠错**——完全免费、无需联网、无需填写任何大模型 API Key。

> **小提示**：语言下拉列表中常用北欧与欧洲语言已优先排序：**英语 English → 芬兰语 Suomi → 瑞典语 Svenska → 德语 Deutsch → 挪威语 Norsk → ...**

### 方式一：软件内一键添加（推荐，以「芬兰语 Suomi」为例）

<p align="center">
  <img src="screenshots/finnish-lang-pack.png" alt="添加芬兰语离线语言包" width="820" />
</p>

1. 打开 **StudyPop 设置** 窗口（双击桌面右下角系统托盘中的 StudyPop 图标，或按快捷键 `Ctrl+Alt+H`）。
2. 在底部卡片 **「多语种智能纠错与全局热键」** 右上角，点击 **「纠错语言」** 下拉菜单。
3. 在列表顶部找到 **「英语 English ✓」** 下方的 **「芬兰语 Suomi」**，点击右侧绿色的 **「添加语言包」** 按钮：
   - 若某语言右侧已显示绿色 **`✓`**，说明系统已就绪，直接点击切换即可使用。
   - 若右侧显示 **「添加语言包」**，点击后 Windows 会弹出管理员权限确认框（UAC），点击 **「是」**。
4. 后台将自动调用 Windows 官方组件（`Language.Basic~~~fi-FI~0.0.1.0`）静默下载并安装芬兰语基础语言包（通常 15–60 秒）。
5. 安装完成后自动提示，**「芬兰语 Suomi」** 右侧变为绿色 **`✓`**，选中它（或保持 **「自动识别」**）即可在任意软件中享受离线芬兰语纠错！

### 方式二：通过 Windows 系统设置手动添加（当企业策略限制命令行安装时）

1. 打开 **Windows 设置**（`Win + I`）→ **时间和语言** → **语言和区域**。
2. 点击 **「添加语言」**，搜索并选择 **「Suomi（芬兰语）」**。
3. 下一步中 **仅需勾选「基本输入（Basic typing）」即可**（无需语音或设为系统显示语言），点击 **「安装」**。
4. 安装完毕后回到 **StudyPop 设置** 重新点开 **「纠错语言」**，即可看到 **「芬兰语 Suomi ✓」** 已自动生效。

### 方式三（可选）：接入自定义大模型 API 做深度语境润色

在设置顶部点击 **「翻译 / 大模型 API」**，填入兼容 OpenAI 的接口地址与模型（支持 **DeepSeek / OpenAI / 本地 Ollama**）。

---

## 2. 多语种 Edge 自然神经语音与自选发音人（v3.0.0 新增）

<p align="center">
  <img src="screenshots/voice-settings.png" alt="多语种自然发音设置" width="820" />
</p>

- **告别机械音，默认自动优选 Edge `Online (Natural)` 自然神经语音**：自动从 Microsoft Edge 内置的 330+ 声音中为不同语言匹配最自然的真人级发音，例如英语 **Aria / Emma / Andrew**、芬兰语 **Noora / Harri**、瑞典语 **Sofie**、德语 **Katja**、法语 **Denise**、西班牙语 **Elvira**、日语 **Nanami**、中文 **Xiaoxiao** 等。
- **按不同语言独立自选发音人 + 一键试听**：在 `StudyPop` 顶栏点击 **「🎙 发音」** 或在 `StudyPop 设置` 中点击 **「🎙 发音声音」**，可分别为 11 种常用语言自由选择发音人、调节 `0.70x ~ 1.30x` 语速，并点击 **「▶ 试听」** 即时听效果，双端实时共享同步。
- **自动识别卡片所属语种**：结合卡片组名（如 `芬兰语::日常高频`、`瑞典语`、`德语`）与文本特征自动切换对应语种发音，桌面右下角原生闪卡弹窗也同步升级为多语种自然语音缓存播放。

---

## 3. 软件界面一览

<p align="center">
  <img src="screenshots/harperwin-settings.png" alt="StudyPop 设置主界面" width="820" />
</p>

<p align="center">
  <img src="screenshots/popup-study-decks.png" alt="多选弹出学习卡片组" width="820" />
</p>

<p align="center">
  <img src="screenshots/harperstudy-review.png" alt="StudyPop 闪卡复习界面" width="820" />
</p>

<p align="center">
  <img src="screenshots/harperstudy-decks.png" alt="StudyPop 管理多级卡片组" width="820" />
</p>

---

## 4. 核心功能介绍

- **全系列 19 种 Anki 级内置题型（v3.0.0 重磅新增 · 100% 离线）**：单词、句子、问答题、双向记忆（自动生成正/反双卡）、多重挖空（`{{c1::...}}`/`{{c2::...}}` 自动拆卡）、**统一正反双图卡片**（支持拖拽与 `Ctrl+V` 粘贴正/背面图片，一键翻面、对照正面原图、全屏放大与可选闪视倒计时）、**图片遮挡**（鼠标拖拽画框 + 单块偷看/空格全开）、输入答案（逐字红绿比对）、判断题、**单选与多选题**、**内置离线 LaTeX 数学公式渲染**（分数/根号/求和/积分/矩阵 + 实时预览）、**9 语言代码语法高亮编程题**、**排序题**与**连线匹配题**、**听力音频与视频学习**（本地 `media/` 存储 + HTTP 206 Range 流式拖拽播放、倍速与循环）、**错题本**（截图 + 曾犯错因高亮）及**情景应用题**。
- **自适应富媒体定时弹窗（v3.0.0 新增）**：文字/单词卡默认右下角紧凑小窗（`480×540`），遇到图片/遮挡/视频/公式/代码/交互题自动切换宽视图居中展示（`720×650`），支持右上角 **「⤢ 放大」**（`880×740`），并可在设置中自由选择 **智能自适应 / 始终右下角 / 始终居中**。
- **8 国语言全界面一致本地化（v3.0.0 新增）**：切换界面语言后，设置页、所有二级弹窗（LLM API / 白名单词典 / 发音设置）、实时输入翻译悬浮条（`Ctrl+Alt+T`）、单词本全部标签页与 19 种题型编辑器、卡片组管理、定时弹窗与复习间隔单位全部完整同步切换。
- **多语种实时智能纠错（Stitch 深色圆角卡片）**：实时打字与 `Ctrl+Alt+G` 均在光标附近弹出深色圆角纠错卡片（原句红波浪标错、错误类型徽章、完整修正预览、`✓ 采纳纠错 (F2)`、`+ 加词到单词本` 与 `🔊 自然朗读`）；完整支持英语 + 21 种 Windows 离线语言包及欧洲变音字母（`ä/ö/å/ü/ß/é`）。
- **实时输入翻译悬浮条（`Ctrl+Alt+T`）**：深色圆角悬浮输入栏，边打字边实时翻译，`Enter` 一键上屏。
- **全局划词收藏（默认 `Ctrl+Q`，可自定义录制）**：选中任意生词或句子即时查词收藏到指定卡片组，并自动记住新的默认卡片组。
- **定时闪卡复习引擎**：自由设定间隔（`≥ 1` 分钟起不设上限，默认 1 分钟）与张数（`≥ 1` 张不设上限），支持 **🔁 智能循环** 与 **📅 仅到期** 双模式、多选学习卡片组树，与单词本 `🔔 弹窗` 开关实时双向同步。
- **轻量、隐私与开机启动**：纯 Rust 原生低内存常驻，100% 本地 `vocab.json` + `media/` 存储，支持静默开机启动。

---

## 5. 全局快捷键一览

| 快捷键 | 功能说明 | 可自定义 |
| :--- | :--- | :---: |
| `Ctrl + Q` | 划词查词并收藏到指定学习卡片组 | ✅ 支持在设置中录制 |
| `Ctrl + Alt + T` | 唤起 / 收起实时输入翻译悬浮条（`Enter` 一键上屏） | — |
| `Ctrl + Alt + G` | 手动对当前选中文本执行语法与拼写纠错 | — |
| `F2` | 采纳当前悬浮气泡中的纠错建议 | — |
| `Ctrl + Alt + H` | 打开 **StudyPop 设置** 窗口 | — |

---

## 6. 下载与快速开始

1. 前往 **[Releases](https://github.com/Bluck2022/StudyPop/releases)** 页面下载 **`StudyPop-v3.0.0-win-x64.zip`** 并解压（或分别下载 `StudyPop.exe` 与 `StudyPopVocab.exe` 放至同一文件夹）。
2. 双击运行 **`StudyPop.exe`** 即可使用（绿色免安装，Windows 10/11 64 位）。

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
