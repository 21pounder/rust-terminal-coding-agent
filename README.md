<p align="center">
  <img src="picture/terminal.png" alt="tcarust screenshot" width="700">
</p>

<p align="center">
  <strong>A high-performance AI coding agent written in Rust</strong>
</p>

<p align="center">
  <a href="README_CN.md">中文文档</a> •
  <a href="https://github.com/21pounder/terminalAgent">TypeScript Version</a>
</p>

---

## What is tcarust?

tcarust is a terminal-based AI coding agent that helps you with software engineering tasks directly from your command line. It can read, write, and edit code, execute commands, and reason through complex problems — all through natural language conversation.

## Features

- **Multi-LLM Support** — OpenAI, Anthropic (Claude), Google AI, Azure OpenAI, and custom endpoints
- **Built-in Tools** — Bash execution, file editing, glob search, JSON editing, code knowledge graph (tree-sitter)
- **Multi-Agent Architecture** — Coordinator, Coder, Reader, and Reviewer agents for complex tasks
- **Thinking Model Support** — Native support for Claude thinking models with extended reasoning
- **Conversation Memory** — Intelligent compression to manage long conversations within token limits
- **Skill System** — Extensible `/slash` commands for custom workflows (git commit, deep research, web scraping, PDF analysis)
- **Interactive TUI** — Rich terminal interface with syntax highlighting and file search

## Installation

### From Source

```bash
git clone https://github.com/21pounder/terminal-coding-agent.git
cd terminal-coding-agent
cargo install --path cli
```

### Prerequisites

- Rust 1.75+
- An API key from a supported LLM provider

## Configuration

Create a `tca.json` in your project root or `~/.config/tca/config.json`:

```json
{
  "protocol": "anthropic",
  "api_key": "your-api-key",
  "base_url": "https://api.anthropic.com",
  "model": "claude-sonnet-4-20250514"
}
```

Supported protocols: `openai`, `anthropic`, `google_ai`, `azure_openai`

You can also use environment variables:

```bash
export ANTHROPIC_API_KEY=your-key
export ANTHROPIC_MODEL=claude-sonnet-4-20250514
```

## Usage

```bash
tcarust
```

Then just type what you need:

```
> Fix the bug in src/auth.rs where tokens aren't refreshed
> Add input validation to the signup form
> Explain how the routing system works
```

## Project Structure

```
├── core/          # Core library — agent loop, LLM clients, tool system
│   └── src/
│       ├── agent/     # Agent core, prompt, config, conversation management
│       ├── agents/    # Multi-agent system (coordinator, coder, reader, reviewer)
│       ├── llm/       # LLM provider clients (OpenAI, Anthropic)
│       └── tools/     # Built-in tool definitions
├── cli/           # CLI application — TUI, interactive mode, CLI tools
│   └── src/
│       ├── interactive/   # Terminal UI components
│       ├── tools/         # CLI-side tool implementations (bash, edit, glob)
│       └── config/        # Configuration loader
└── examples/      # Example configuration files
```

## License

MIT OR Apache-2.0
