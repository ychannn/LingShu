# 灵书 LingShu

灵书是一个本地优先的智能文件管理助手。它面向桌面文件杂乱、检索和归类低效的问题，允许用户指定工作区，扫描并学习文件内容，提供文件搜索、分类建议、命名建议和基础问答能力。

当前版本是 MVP 骨架：已经具备 Tauri 桌面应用、React 界面、Rust 后端、SQLite 本地存储、工作区扫描、文件索引、基础搜索、文件详情和规则版 AI 建议占位。

## 技术栈

- Tauri 2
- React 19
- TypeScript
- Rust
- SQLite（通过 `rusqlite`）
- Vite

## 当前功能

- 选择本地工作区并扫描文件。
- 记录文件路径、名称、扩展名、大小、修改时间和首次发现时间。
- 对文本类文件抽取内容片段并保存到 SQLite。
- 支持按文件名、路径、内容片段、摘要和分类进行基础搜索。
- 展示文件详情、摘要、分类建议和推荐命名。
- 直接调用系统默认应用打开原文件。
- 提供规则版摘要/分类/命名建议，占位后续 Qwen 模型接入。

## 运行环境

### 必需

- Windows 10/11
- Node.js 20+（推荐 Node.js 22.12+，Vite 7 对 Node 版本有要求）
- npm
- Rust stable
- Microsoft Visual Studio 2022 Build Tools
  - 需要安装 `Desktop development with C++` 或 `Microsoft.VisualStudio.Workload.VCTools`
- Microsoft Edge WebView2 Runtime

### 当前本机约定

本项目开发环境将 Rust 工具链、Cargo 缓存和 Ollama 模型目录放在 D 盘，避免占用 C 盘：

```powershell
$env:RUSTUP_HOME = "D:\dev\rust\rustup"
$env:CARGO_HOME = "D:\dev\rust\cargo"
$env:OLLAMA_MODELS = "D:\dev\ollama\models"
```

用户级环境变量也应保持一致。当前本机已验证：

- Rust 工具链目录：`D:\dev\rust\rustup`
- Cargo 缓存目录：`D:\dev\rust\cargo`
- Ollama 模型目录：`D:\dev\ollama\models`
- Visual Studio Build Tools 安装目录：`D:\dev\vs-build-tools`

如果你在新终端里构建，建议先确认：

```powershell
rustc --version
cargo --version
node -v
npm -v
ollama --version
```

## 安装依赖

```powershell
npm install
```

## 开发运行

```powershell
npm run tauri dev
```

## 构建

前端构建：

```powershell
npm run build
```

Rust 后端检查：

```powershell
cd src-tauri
cargo check
```

仅构建桌面应用本体：

```powershell
npm run tauri build -- --no-bundle
```

构建成功后，可执行文件位于：

```text
src-tauri/target/release/lingshu.exe
```

完整安装包构建：

```powershell
npm run tauri build
```

注意：Windows MSI 打包依赖 WiX。Tauri 默认可能把 WiX 工具缓存到用户目录，后续需要再统一调整缓存位置。

### 当前构建状态

已验证通过：

- `npm run build`
- `cargo check`
- `npm run tauri build -- --no-bundle`

已生成应用本体：

```text
D:\projects\LingShu\src-tauri\target\release\lingshu.exe
```

完整 MSI 打包目前暂不作为 MVP 必需项，后续会统一处理 WiX 缓存和安装包输出目录。

## 模型计划

第一版先只接一个本地小模型，推荐 Qwen：

```powershell
ollama pull qwen2.5:1.5b-instruct
```

当前代码仍使用规则版 AI 占位，不依赖 Ollama 即可运行。后续会把摘要、分类、命名建议和问答切换到 Qwen provider。

如果希望模型下载到 D 盘，请先设置：

```powershell
[Environment]::SetEnvironmentVariable("OLLAMA_MODELS", "D:\dev\ollama\models", "User")
```

设置后重启 Ollama，再执行模型下载：

```powershell
ollama pull qwen2.5:1.5b-instruct
ollama list
```

## 数据存储

- 原文件不复制、不移动、不改名。
- 灵书默认只读用户文件。
- SQLite 数据库保存在应用数据目录中。
- 数据库存储文件元数据、内容片段、AI 建议、学习任务和后续问答历史。

## 后续计划

- 文件新增/修改监听与自动学习队列。
- 接入 Qwen/Ollama provider。
- 问答历史回溯。
- 更完善的全文检索和模糊搜索。
- PDF、Office、图片 OCR 等文件解析插件。
- 安装包和图标完善。
