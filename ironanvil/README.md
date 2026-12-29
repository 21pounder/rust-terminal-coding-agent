# IronAnvil

IronAnvil 是从 TypeScript Anvil v2 移植的终端编码助手。Rust 后端负责模型请求、工具调用和会话存储，React Ink 前端通过 `useInput` 统一处理编辑、审批和任务中断。

## 快速启动

在仓库根目录使用 Rust 1.89 或更新版本构建。交互模式需要 Node.js 22+ 和 npm。首次启动会用锁文件安装依赖并缓存到 `~/.ironanvil/tui/`。

```powershell
cargo run -p ironanvil -- --help
$env:DEEPSEEK_API_KEY = "<你的密钥>"
cargo run -p ironanvil
```

输入 `/help` 查看命令。传入任务或通过管道提供输入时，由 Rust 直接执行，单次运行无需 Node.js。

```powershell
cargo run -p ironanvil -- "检查工作区并总结现有测试"
"列出项目入口文件" | cargo run -p ironanvil
```

要在其他目录使用，先从仓库根目录执行 `cargo install --path ironanvil`，然后在目标项目中运行 `ironanvil`。下文的 `ironanvil` 也可以在仓库根目录替换为 `cargo run -p ironanvil --`。

## 模型配置

默认使用 `deepseek`。可用 `--provider` 选择 `openai`、`anthropic`、`zhipu`、`volcengine`、`qianfan` 或 `custom`。配置和会话保存在 `~/.ironanvil/`，可用 `IRONANVIL_HOME` 更改目录。Windows 上默认配置文件为 `$HOME\.ironanvil\settings.json`。

### 自定义网关

在 `settings.json` 中填入网关地址、模型 ID 和密钥所在的环境变量名。以下示例使用兼容 OpenAI Chat Completions 的本地服务，请按实际服务替换地址和模型。

```json
{
  "provider": "custom",
  "providers": {
    "custom": {
      "base_url": "http://127.0.0.1:8000/v1",
      "model": "local-model",
      "api_key_env": "LOCAL_MODEL_API_KEY"
    }
  }
}
```

在启动 IronAnvil 的 PowerShell 窗口中设置密钥。

```powershell
$env:LOCAL_MODEL_API_KEY = "<网关密钥>"
ironanvil "你好"
```

上面的地址会请求 `/v1/chat/completions`。使用 Responses API 时，地址需以 `/responses` 结尾。使用 Anthropic Messages API 时，选择 `anthropic` 并在 `providers.anthropic` 中配置地址，客户端会补全 `/messages`。

### 排查 HTTP 401

1. 在启动窗口运行 `[bool]$env:LOCAL_MODEL_API_KEY`，确认示例中的变量已设置。使用其他变量名时，同步修改 `api_key_env` 和检查命令。
2. 检查是否传入了 `--api-key` 或设置了 `IRONANVIL_API_KEY`。这两项依次优先于 `api_key_env`。
3. 检查 `--base-url` 和 `IRONANVIL_BASE_URL` 是否覆盖了配置。自定义网关的实际地址必须与配置的 `base_url` 完全匹配，客户端才会自动读取该网关的专用密钥。
4. 启动新会话重试，确认网关接受该密钥和模型 ID。恢复旧会话时，IronAnvil 会优先沿用会话保存的供应商和模型，可用 `--provider` 和 `--model` 覆盖。

## 工具权限

交互会话会询问文件修改和命令执行权限。单次任务可用 `--allow-writes` 放行文件修改，用可重复的 `--allow "cargo test"` 放行完全匹配的命令。文件工具的访问范围是启动目录及每个 `--add-dir` 指定的目录。获批的命令以当前用户身份运行，Windows 使用 PowerShell，其他系统使用 `sh`。

```powershell
ironanvil --allow-writes --allow "cargo test" "修复测试失败"
```

## 会话与记忆

```powershell
ironanvil sessions
ironanvil --continue
ironanvil --continue=00000000-0000-4000-8000-000000000000  # 替换为 sessions 列出的会话 ID
ironanvil import-session "C:/path/to/anvil/session/state.json"
```

导入命令读取 Anvil v2 的纯文本会话，请在源会话的工作目录执行。交互中可用 `/retry` 继续等待模型回复的会话，`/compact` 压缩历史，`/model` 查看或切换当前供应商的模型，`/memory [笔记]` 查看或追加工作区记忆。

## 项目指令、技能与 MCP

项目指令从仓库根目录逐层加载，支持 `IRONANVIL.md`、`ANVIL.md`、`AGENTS.md`、`DAO.md` 及受支持的本地覆盖文件。项目 `.anvil/skills/`、`.ironanvil/skills/` 和用户 `~/.ironanvil/skills/` 中的技能可以按需加载。使用 `--mcp-config <文件>` 显式启动配置文件 `mcpServers` 中的 stdio 服务器。服务器工具的名称为 `mcp__<服务器名>__<工具名>`。单次任务用 `--allow-mcp <工具名>` 放行特定工具。

把 Markdown 提示词模板放进对应的 `commands/` 目录，即可通过 `/模板名 参数` 调用。模板支持 `$ARGUMENTS` 和 `$1`、`$2` 等占位符。

## 交互终端

| 按键 | 操作 |
| --- | --- |
| Enter | 提交消息。模型运行时排队，当前回合结束后依次发送 |
| Alt+Enter 或 Shift+Enter | 插入换行，取决于终端能否区分组合键。粘贴多行文本后按 Enter 发送 |
| ↑ / ↓ | 浏览历史，回到最新位置恢复草稿 |
| ← / →、Home / End | 移动光标，支持中文和组合 emoji |
| Esc | 拒绝审批、跳过提问、清空队列、中断当前任务或清空输入，按当前状态处理 |
| Y / N | 同意或拒绝审批，直接按 Enter 默认拒绝 |
| Ctrl+C | 中断任务或清空草稿，两秒内再按一次退出 |
| Ctrl+D | 空输入且空闲时退出 |

## 开发验证

在仓库根目录运行 Rust 测试和 Ink 键盘测试。

```powershell
cargo test -p ironanvil
npm ci --prefix ironanvil/tui --ignore-scripts
npm test --prefix ironanvil/tui
```
