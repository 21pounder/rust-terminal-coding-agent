<h1 align="center">tcarust</h1>

See [IronAnvil](ironanvil/README.md) for the Rust port of Anvil v2.

<p align="center">
  <em>Your AI coding agent, in the terminal. Fast. Powerful. Written in Rust.</em>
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
  <a href="README_CN.md">📖 中文文档</a>
</p>

<p align="center">
  <a href="https://github.com/21pounder/terminalAgent">
    <img src="https://img.shields.io/badge/Looking_for_TypeScript_version%3F-Click_here-3178C6?style=for-the-badge&logo=typescript&logoColor=white" alt="TypeScript Version">
  </a>
</p>

---

## ✨ What is tcarust?

A terminal-based AI coding agent that helps you read, write, edit code, execute commands, and reason through complex problems — all through natural language.

## 🚀 Features

- 🔌 **Multi-LLM** — OpenAI, Anthropic, Google AI, Azure OpenAI, custom endpoints
- 🛠️ **Built-in Tools** — Bash, file edit, glob search, JSON edit, code knowledge graph (tree-sitter)
- 🤖 **Multi-Agent** — Coordinator, Coder, Reader, Reviewer for complex tasks
- 🧠 **Thinking Models** — Native Claude extended thinking support
- 💾 **Smart Memory** — Intelligent conversation compression within token limits
- ⚡ **Skill System** — `/slash` commands: git commit, deep research, web scraping, PDF analysis
- 🖥️ **Interactive TUI** — Syntax highlighting, file search, rich terminal UI

## 📦 Installation

```bash
git clone https://github.com/21pounder/terminal-coding-agent.git
cd terminal-coding-agent
cargo install --path cli
```

> **Requires:** Rust 1.75+ and an API key from any supported LLM provider

## ⚙️ Configuration

Create `tca.json` in your project root or `~/.config/tca/config.json`:

```json
{
  "protocol": "anthropic",
  "api_key": "your-api-key",
  "base_url": "https://api.anthropic.com",
  "model": "claude-sonnet-4-20250514"
}
```

Or use environment variables:

```bash
export ANTHROPIC_API_KEY=your-key
```

Supported: `openai` · `anthropic` · `google_ai` · `azure_openai`

## 🎯 Usage

```bash
tcarust
```

```
> Fix the token refresh bug in src/auth.rs
> Add input validation to the signup form
> Explain how the routing system works
```

## 📁 Project Structure

```
core/           # Core library — agent loop, LLM clients, tool system
├── agent/      #   Agent core, prompt, config, conversation management
├── agents/     #   Multi-agent (coordinator, coder, reader, reviewer)
├── llm/        #   LLM clients (OpenAI, Anthropic)
└── tools/      #   Built-in tool definitions

cli/            # CLI — TUI, interactive mode, tool implementations
├── interactive/#   Terminal UI components
├── tools/      #   bash, edit, glob, json_edit
└── config/     #   Configuration loader
```

## 📄 License

MIT OR Apache-2.0
