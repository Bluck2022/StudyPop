<div align="center">

<img src="docs/assets/harper_win_icon.png" alt="HarperWin Icon" width="96" height="96" />

# HarperWin & HarperStudy

**纯 Rust 打造的 Windows 轻量级多语种离线纠错、实时输入翻译与本地间隔重复单词本套件**

![Platform](https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011%20(x64)-0078D4?style=flat-square&logo=windows)
![Language](https://img.shields.io/badge/Built%20with-Pure%20Rust-DEA584?style=flat-square&logo=rust)
![Offline](https://img.shields.io/badge/Proofreading-100%25%20Offline-10B981?style=flat-square)
![License](https://img.shields.io/badge/License-MIT-3B82F6?style=flat-square)

无需订阅 · 无需登录 · 无需配置 API 即可离线多语种纠错 · 本地独立闪卡复习

</div>

---

## 目录

1. [如何添加离线语言包（以芬兰语为例）](#1-如何添加离线语言包以芬兰语为例)
2. [软件界面一览](#2-软件界面一览)
3. [核心功能介绍](#3-核心功能介绍)
4. [全局快捷键一览](#4-全局快捷键一览)
5. [下载与快速开始](#5-下载与快速开始)
6. [从源码编译](#6-从源码编译)

---

## 1. 如何添加离线语言包（以芬兰语为例）

HarperWin 内置 **Harper 英语语法与拼写引擎**（开箱即用，零延迟），其余 21 种语言（**芬兰语、瑞典语、德语、挪威语、丹麦语、法语、西班牙语、意大利语、葡萄牙语、荷兰语、中文、日语、韩语、波兰语、俄语等**）默认采用 **Windows 系统原生 `ISpellChecker` 离线语言包** 实现 **100% 本地离线拼写与词形纠错**——完全免费、无需联网、无需填写任何大模型 API Key。

> **小提示**：在语言下拉列表中，最常用的北欧与欧洲语言已优先排序：**英语 English → 芬兰语 Suomi → 瑞典语 Svenska → 德语 Deutsch → 挪威语 Norsk → ...**

### 方式一：软件内一键添加（推荐，以「芬兰语 Suomi」为例）

<p align="center">
  <img src="docs/screenshots/finnish-lang-pack.png" alt="添加芬兰语离线语言包" width="820" />
</p>

1. 打开 **HarperWin 设置** 窗口（双击桌面右下角系统托盘中的 HarperWin 图标，或按下快捷键 `Ctrl+Alt+H`）。
2. 在底部卡片 **「多语种智能纠错与全局热键」** 右上角，点击 **「纠错语言」** 下拉菜单。
3. 在列表顶部找到 **「英语 English ✓」** 下方的 **「芬兰语 Suomi」**，点击它右侧绿色的 **「添加语言包」** 按钮：
   - 若某语言右侧已显示绿色 **`✓`**，说明系统已就绪，直接点击切换即可使用。
   - 若右侧显示 **「添加语言包」**，点击后 Windows 会弹出管理员权限确认框（UAC），点击 **「是」**。
4. 后台将自动调用 Windows 官方组件（`Language.Basic~~~fi-FI~0.0.1.0`）静默下载并安装芬兰语基础语言包（按钮变为 **「安装中…」**，通常耗时约 15–60 秒）。
5. 安装完成后，软件会自动弹出完成提示，**「芬兰语 Suomi」** 右侧变为绿色 **`✓`**，即可直接选中 **「芬兰语 Suomi」**（或保持 **「自动识别」**），在任意编辑器、浏览器、聊天软件中享受离线芬兰语实时拼写纠错！

### 方式二：通过 Windows 系统设置手动添加（当网络/企业策略限制自动安装时）

如果公司电脑限制了命令行安装权限，也可以直接在 Windows 系统中手动添加：

1. 打开 **Windows 设置**（`Win + I`）→ **时间和语言（Time & language）** → **语言和区域（Language & region）**。
2. 点击 **「添加语言（Add a language）」**，搜索并选择 **「Suomi（芬兰语）」**。
3. 点击下一步，**仅需勾选「基本输入（Basic typing）」即可**（无需勾选语音或设为系统显示语言，体积小、安装快），点击 **「安装」**。
4. 安装完毕后，回到 **HarperWin 设置** 重新点开 **「纠错语言」** 下拉框，即可看到 **「芬兰语 Suomi ✓」** 已自动点亮生效。

### 方式三（可选）：接入自定义大模型 API 做深度语境语法润色

如果除了离线拼写检查外，还希望对芬兰语、德语、英语等长难句进行深度语法改写，可在设置顶部点击 **「翻译 / 大模型 API」**，填入兼容 OpenAI 接口的 Base URL / Key / 模型（支持 **DeepSeek / OpenAI / 本地 Ollama** 等）。

---

## 2. 软件界面一览

### HarperWin 设置主界面
简洁深色模式（支持一键切换明暗主题）、多语言界面（首次启动自动跟随 Windows 系统语言，支持中/英/芬/瑞/德/法/西/日 8 国语言切换）、开机启动开关、定时闪卡配置与多语种纠错一站式管理：

<p align="center">
  <img src="docs/screenshots/harperwin-settings.png" alt="HarperWin 设置主界面" width="820" />
</p>

### 定时右下角弹窗：多选「弹出学习卡片组」
支持像 Anki 一样的多级嵌套子卡片组（`父组::子组`），可在 **「弹出学习卡片组」** 栏点击 **「📂 选择卡片组 ▾」** 同时勾选多个单元（勾选父组自动包含全部子单元），实时统计所选范围的待复习数量：

<p align="center">
  <img src="docs/screenshots/popup-study-decks.png" alt="多选弹出学习卡片组" width="820" />
</p>

### HarperStudy 独立单词本与间隔重复复习
内置 12 周复习热力图、SM-2 风格本地间隔重复调度、闪卡翻转、拼写与完形填空回忆、朗读发音以及 Markdown / CSV 导出：

<p align="center">
  <img src="docs/screenshots/harperstudy-review.png" alt="HarperStudy 闪卡复习界面" width="820" />
</p>

### 多级卡片组管理与一键「🔔 弹窗」同步开关
在 `HarperStudy` 的 **「📂 管理卡片组」** 中可自由新建/重命名/删除嵌套子组，并可为任意卡片组一键切换 **`🔔 弹窗` / `🔕 不弹`**，与 `HarperWin` 定时弹窗实时双向同步：

<p align="center">
  <img src="docs/screenshots/harperstudy-decks.png" alt="HarperStudy 管理多级卡片组" width="820" />
</p>

---

## 3. 核心功能介绍

- **多语种实时智能纠错（全系统通用）**
  - 支持 **悬浮气泡提示（推荐，按 `F2` 一键采纳）**、**全自动实时替换** 与 **仅手动快捷键（`Ctrl+Alt+G`）** 三种模式。
  - 英语内置 Harper 语法/拼写引擎（支持 American / British / Canadian / Australian 方言及自定义白名单词典）；其余 21 种语言通过 Windows 原生语言包离线运行，零额外延迟。
- **实时输入翻译悬浮条（`Ctrl+Alt+T`）**
  - 深色圆角悬浮输入栏，支持中译多国语言，边打字边实时翻译，按 `Enter` 一键上屏替换到当前任意聊天框或文档。
- **全局划词查词与一键收藏（默认 `Alt+Q`，支持自定义录制热键）**
  - 在任意软件中选中生词或例句按 `Alt+Q` 立即弹出查词卡片，支持选择目标卡片组收藏并自动记住为新的默认卡片组。
- **定时桌面右下角闪卡复习引擎**
  - 自定义弹出间隔（`0.1 ~ 1440` 分钟）与单次张数（`1 ~ 100` 张），支持多选指定学习卡片组弹出，碎片时间无感刷词。
- **HarperStudy 本地独立单词本**
  - 100% 本地存储（`vocab.json` / `config.json`），支持多级嵌套卡片组（`::`）、闪卡复习、拼写与完形回忆、12 周学习热力图、Markdown / CSV 导出。
- **轻量、无打扰、隐私优先**
  - 纯 Rust 原生编译，极低内存常驻系统托盘，支持 **开机启动**（静默驻留托盘）；独立隔离浏览器窗口，无扩展干扰、无账号登录弹窗。

---

## 4. 全局快捷键一览

| 快捷键 | 功能说明 | 可自定义 |
| :--- | :--- | :---: |
| `Alt + Q` | 划词查词并收藏到指定学习卡片组 | ✅ 支持在设置中录制 |
| `Ctrl + Alt + T` | 唤起 / 收起实时输入翻译悬浮条（`Enter` 一键上屏） | — |
| `Ctrl + Alt + G` | 手动对当前选中文本执行语法与拼写纠错 | — |
| `F2` | 采纳当前悬浮气泡中的纠错建议 | — |
| `Ctrl + Alt + H` | 打开 **HarperWin 设置** 窗口 | — |

---

## 5. 下载与快速开始

1. 前往本仓库右侧的 **[Releases](../../releases)** 页面，下载最新版本压缩包（如 `HarperWin-v2.0.0-win-x64.zip`）或直接下载 `HarperWin.exe` 与 `HarperStudy.exe`。
2. 将 `HarperWin.exe` 与 `HarperStudy.exe` 放在同一文件夹下。
3. 双击运行 **`HarperWin.exe`** 即可打开设置并常驻右下角托盘（无需安装，绿色便携）。

> **系统要求**：Windows 10 / Windows 11（64 位），系统自带 Microsoft Edge 或 Google Chrome 即可渲染设置与单词本界面。

---

## 6. 从源码编译

本项目使用纯 Rust（`x86_64-pc-windows-gnu` 或 `x86_64-pc-windows-msvc`）构建，无外部 Node/Electron 运行时依赖：

```powershell
# 克隆源码
git clone https://github.com/Bluck2022/HarperWin.git
cd HarperWin

# 编译发布版双程序（HarperWin.exe + HarperStudy.exe）
cargo build --release --bins
```

编译产物位于 `target\release\HarperWin.exe` 与 `target\release\HarperStudy.exe`。

---

## License

[MIT License](LICENSE)
