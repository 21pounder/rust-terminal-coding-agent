# IronAnvil

IronAnvil 是这个 Cargo workspace 中从 TypeScript Anvil v2 移植的 Rust 终端编码助手。使用 Rust 1.89 或更新版本构建。

```powershell
cargo install --path ironanvil
ironanvil --help
$env:DEEPSEEK_API_KEY = "<你的密钥>"
ironanvil
ironanvil "检查工作区并总结现有测试"
```

默认使用 DeepSeek。用 `--provider` 选择 `openai`、`anthropic`、`zhipu`、`volcengine`、`qianfan` 或 `custom`。自定义网关用 `--base-url`、`--model` 和环境变量 `IRONANVIL_API_KEY` 配置。也可以在 `~/.ironanvil/settings.json` 中配置供应商。以下设置引用环境变量中的密钥。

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

交互会话会询问文件修改和命令执行权限。单次任务可用 `--allow-writes` 放行文件修改，用可重复的 `--allow "cargo test"` 放行完全匹配的命令。文件工具的访问范围是启动目录及每个 `--add-dir` 指定的目录。获批的命令以当前用户身份运行，Windows 使用 PowerShell，其他系统使用 `sh`。

```powershell
ironanvil --allow-writes --allow "cargo test" "修复测试失败"
ironanvil sessions
ironanvil --continue
ironanvil --continue=<会话 UUID>
ironanvil import-session "C:/path/to/anvil/session/state.json"
```

会话历史和配置默认保存在 `~/.ironanvil/`。可用 `IRONANVIL_HOME` 覆盖。导入命令读取 Anvil v2 的纯文本会话，请在源会话的工作目录执行。交互中可用 `/retry` 继续等待模型回复的会话，`/compact` 压缩历史，`/model` 查看或切换当前供应商的模型，`/memory [笔记]` 查看或追加工作区记忆。

项目指令从仓库根目录逐层加载，支持 `IRONANVIL.md`、`ANVIL.md`、`AGENTS.md`、`DAO.md` 及受支持的本地覆盖文件。项目 `.anvil/skills/`、`.ironanvil/skills/` 和用户 `~/.ironanvil/skills/` 中的技能可以按需加载。使用 `--mcp-config <文件>` 显式启动配置文件 `mcpServers` 中的 stdio 服务器。服务器工具的名称为 `mcp__<服务器名>__<工具名>`。单次任务用 `--allow-mcp <工具名>` 放行特定工具。

把 Markdown 提示词模板放进对应的 `commands/` 目录，即可通过 `/模板名 参数` 调用。模板支持 `$ARGUMENTS` 和 `$1`、`$2` 等占位符。

当前命令行使用行式交互。v2 的 Ink 界面、后台作业和子代理、hooks、插件管理、HTTP MCP、LSP、Web 工具、定时任务和多模态会话尚未移植。

```powershell
cargo test -p ironanvil
```
