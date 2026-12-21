# 安全说明 · FlowLens Codex

## 定位

本地桌面应用，**不提供服务端口、不做遥测、不外发数据**。所有状态存在本机数据目录，后端只通过 stdio 与本机 `codex app-server` 子进程通信。

## 数据落地位置

| 路径 | 内容 |
|---|---|
| `~/.flowlens-codex/flowlens-codex.db` | 任务、运行、事件、交接包、记忆、角色、审批、审计（SQLite，WAL） |
| `~/.flowlens-codex/logs/` | `codex app-server` 的 stdout / stderr 捕获，以及验证命令输出 |
| `~/.flowlens-codex/worktrees/` | 每次运行自动创建的 git worktree（分支 `codex/<slug>-a<N>`） |

可用环境变量 `FLC_DATA_DIR` 把数据目录指到别处（测试用）。

## 凭据口径

- **本仓库不含任何令牌、API key、连接串**。
- 模型与凭据沿用你本机 `~/.codex/config.toml` 的配置（或环境里的 `DEEPSEEK_API_KEY` 等）；FlowLens Codex 不保存、不转发、不打印这些值。
- 前端界面的 `localStorage` 只存界面偏好，不存凭据。
- 引擎参数 `FLC_CODEX_ARGS` 只用于透传 `codex` 的 `-c key=value` 参数，不要在其中放 token。

## 权限模型

- 每个角色定义沙箱模式与审批策略，启动线程时传给 `codex app-server`。
- 沙箱或审批策略要求人工确认的命令会挂起在**审批收件箱**，不自动放行；`flc-cli run-auto` 是显式的自动化开关（仅测试/脚本用）。
- 所有人工操作（验收、打回、审批、取消、中断）写 `audit_log`，可追溯。

## 代码执行边界

- 运行都在独立 worktree 内进行，不直接改你的主工作区；合并/推送由你在外部决定。
- 验证命令（`verify_cmd`）是你在建任务时显式填写的 shell 命令，由引擎在运行结束后执行并记录退出码。

## 报告问题

发现安全问题请直接开 issue（不要发到公开渠道前先脱敏日志里的本地路径）。
