<p align="center">
  <img src="picture/terminal.png" alt="tcarust 截图" width="700">
</p>

<p align="center">
  <strong>用 Rust 编写的高性能 AI 编码助手</strong>
</p>

<p align="center">
  <a href="README.md">English</a> •
  <a href="https://github.com/21pounder/terminalAgent">TypeScript 版本</a>
</p>

---

## 什么是 tcarust？

tcarust 是一个基于终端的 AI 编码助手，通过自然语言对话帮你完成软件工程任务。它可以读写代码、执行命令、分析问题——全部在命令行中完成。

## 功能特性

- **多 LLM 支持** — OpenAI、Anthropic (Claude)、Google AI、Azure OpenAI 及自定义端点
- **内置工具** — Bash 执行、文件编辑、Glob 搜索、JSON 编辑、代码知识图谱 (tree-sitter)
- **多智能体架构** — Coordinator、Coder、Reader、Reviewer 协同处理复杂任务
- **思维模型支持** — 原生支持 Claude thinking 模型的扩展推理
- **对话记忆** — 智能压缩管理长对话，不超出 token 限制
- **技能系统** — 可扩展的 `/slash` 命令（git commit、深度研究、网页抓取、PDF 分析）
- **交互式 TUI** — 丰富的终端界面，支持语法高亮和文件搜索

## 安装

```bash
git clone https://github.com/21pounder/terminal-coding-agent.git
cd terminal-coding-agent
cargo install --path cli
```

### 前置要求

- Rust 1.75+
- 任一支持的 LLM 提供商的 API Key

## 配置

在项目根目录创建 `tca.json` 或全局配置 `~/.config/tca/config.json`：

```json
{
  "protocol": "anthropic",
  "api_key": "your-api-key",
  "base_url": "https://api.anthropic.com",
  "model": "claude-sonnet-4-20250514"
}
```

支持的协议：`openai`、`anthropic`、`google_ai`、`azure_openai`

也可以使用环境变量：

```bash
export ANTHROPIC_API_KEY=your-key
export ANTHROPIC_MODEL=claude-sonnet-4-20250514
```

## 使用

```bash
tcarust
```

直接输入你的需求：

```
> 修复 src/auth.rs 中 token 没有刷新的 bug
> 给注册表单加上输入验证
> 解释路由系统是怎么工作的
```

## 项目结构

```
├── core/          # 核心库 — 智能体循环、LLM 客户端、工具系统
│   └── src/
│       ├── agent/     # 智能体核心、提示词、配置、对话管理
│       ├── agents/    # 多智能体系统（协调者、编码者、阅读者、审查者）
│       ├── llm/       # LLM 提供商客户端（OpenAI、Anthropic）
│       └── tools/     # 内置工具定义
├── cli/           # CLI 应用 — TUI、交互模式、CLI 工具
│   └── src/
│       ├── interactive/   # 终端 UI 组件
│       ├── tools/         # CLI 端工具实现（bash、edit、glob）
│       └── config/        # 配置加载器
└── examples/      # 示例配置文件
```

## 许可证

MIT OR Apache-2.0
