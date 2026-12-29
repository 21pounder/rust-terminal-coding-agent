<h1 align="center">tcarust</h1>

<p align="center">
  <em>终端里的 AI 编码助手。快速。强大。Rust 编写。</em>
</p>

<p align="center">
  <img src="picture/terminal.png" alt="tcarust" width="700">
</p>

<p align="center">
  <a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white" alt="Rust"></a>
  <a href="https://www.anthropic.com"><img src="https://img.shields.io/badge/Anthropic-191919?style=for-the-badge&logo=anthropic&logoColor=white" alt="Anthropic"></a>
  <a href="https://dify.ai"><img src="https://img.shields.io/badge/Dify-1677FF?style=for-the-badge&logo=data:image/svg+xml;base64,PHN2ZyB3aWR0aD0iMjQiIGhlaWdodD0iMjQiIHZpZXdCb3g9IjAgMCAyNCAyNCIgZmlsbD0ibm9uZSIgeG1sbnM9Imh0dHA6Ly93d3cudzMub3JnLzIwMDAvc3ZnIj48cGF0aCBkPSJNMTIgMkw0IDdWMTdMMTIgMjJMMjAgMTdWN0wxMiAyWiIgZmlsbD0id2hpdGUiLz48L3N2Zz4=&logoColor=white" alt="Dify"></a>
  <a href="https://openai.com"><img src="https://img.shields.io/badge/OpenAI-412991?style=for-the-badge&logo=openai&logoColor=white" alt="OpenAI"></a>
</p>

<p align="center">
  <a href="README.md">📖 English</a>
</p>

<p align="center">
  <a href="https://github.com/21pounder/terminalAgent">
    <img src="https://img.shields.io/badge/TypeScript_版本-点击跳转-3178C6?style=for-the-badge&logo=typescript&logoColor=white" alt="TypeScript Version">
  </a>
</p>

---

## 选择终端助手

| 助手 | 从仓库根目录启动 | 配置文件 |
| --- | --- | --- |
| [IronAnvil](ironanvil/README.md) · Anvil v2 的 Rust 移植版，使用 React Ink 处理键盘输入 | `cargo run -p ironanvil` | `~/.ironanvil/settings.json` |
| [tcarust](cli/) · 支持多智能体协作和代码知识图谱 | `cargo run -p tca-cli` | `tca.json` |

### 快速启动 IronAnvil

使用 Rust 1.89+ 构建。交互模式还需要 Node.js 22+ 和 npm，首次启动会自动安装 Ink 依赖。以下 PowerShell 示例使用默认的 DeepSeek 服务。

```powershell
$env:DEEPSEEK_API_KEY = "<你的密钥>"
cargo run -p ironanvil
```

进入界面后输入 `/help` 查看命令。直接传入任务即可单次运行，例如 `cargo run -p ironanvil -- "总结这个项目的测试"`。更多用法见 [自定义网关、快捷键与会话管理](ironanvil/README.md)。

## ✨ 什么是 tcarust？

基于终端的 AI 编码助手，通过自然语言对话帮你读写代码、执行命令、分析和解决复杂问题。

## 🚀 功能特性

- 🔌 **多 LLM 支持** — OpenAI、Anthropic、Google AI、Azure OpenAI、自定义端点
- 🛠️ **内置工具** — Bash 执行、文件编辑、Glob 搜索、JSON 编辑、代码知识图谱 (tree-sitter)
- 🤖 **多智能体** — Coordinator、Coder、Reader、Reviewer 协同处理复杂任务
- 🧠 **思维模型** — 原生支持 Claude thinking 扩展推理
- 💾 **智能记忆** — 对话智能压缩，不超出 token 限制
- ⚡ **技能系统** — `/slash` 命令：git commit、深度研究、网页抓取、PDF 分析
- 🖥️ **交互式 TUI** — 语法高亮、文件搜索、丰富终端界面

## 📦 安装

```bash
git clone https://github.com/21pounder/rust-terminal-coding-agent.git
cd rust-terminal-coding-agent
cargo install --path cli
```

> **前置要求：** Rust 1.75+ 及任一 LLM 提供商的 API Key

## ⚙️ 配置

在项目根目录创建 `tca.json` 或全局 `~/.config/tca/config.json`：

```json
{
  "protocol": "anthropic",
  "api_key": "your-api-key",
  "base_url": "https://api.anthropic.com",
  "model": "claude-sonnet-4-20250514"
}
```

也可以用环境变量：

```bash
export ANTHROPIC_API_KEY=your-key
```

支持：`openai` · `anthropic` · `google_ai` · `azure_openai`

## 🎯 使用

```bash
tcarust
```

```
> 修复 src/auth.rs 中 token 没有刷新的 bug
> 给注册表单加上输入验证
> 解释路由系统是怎么工作的
```

## 📁 项目结构

```
ironanvil/      # IronAnvil
├── src/        # Rust 后端、模型客户端、工具和会话
└── tui/        # React Ink 界面和键盘事件处理

core/src/       # 核心库 — 智能体循环、LLM 客户端、工具系统
├── agent/      #   智能体核心、提示词、配置、对话管理
├── agents/     #   多智能体（协调者、编码者、阅读者、审查者）
├── llm/        #   LLM 客户端（OpenAI、Anthropic）
└── tools/      #   内置工具定义

cli/src/        # CLI — TUI、交互模式、工具实现
├── interactive/#   终端 UI 组件
├── tools/      #   bash、edit、glob、json_edit
└── config/     #   配置加载器
```

## 📄 许可证

MIT OR Apache-2.0
