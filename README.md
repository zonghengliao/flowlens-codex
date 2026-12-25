# FlowLens Codex · Codex 智能体工程指挥部

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

> 给 Codex 补上它自己没有的那一层：**记忆、任务编排、项目管理、角色编制、审批、审计**。
> Tauri 2 桌面应用（Rust + SQLite 后端，原生 ES 模块前端），把 `codex app-server` 当执行引擎，本体不 fork Codex、也不重写 agent。

**和 [FlowLens](https://github.com/zonghengliao/flowlens) 的关系**：FlowLens 只读监控 Hermes kanban 的看板；FlowLens Codex 是独立产品，面向 Codex，具备写入能力（建项目 / 派任务 / 审批 / 验收），两个仓库互不依赖。

---

## 解决什么问题

| 痛点 | Codex 现状 | FlowLens Codex 怎么补 |
|---|---|---|
| **记忆**：每次都要重复描述上下文 | `memories` 默认关、依赖 OpenAI 后端、只做全局线程摘要 | 分层记忆（项目 / 角色 / 任务）+ **候选 → 人工确认 → 生效**；每次运行自带 Context Pack，并把 token 预算与注入的记忆记录在案 |
| **任务编排**：没有 kanban | thread/goal 只管一条线程 | 任务看板（父子依赖树、状态机、WIP 上限 1、失败可重派）+ 自动派发 |
| **项目管理** | 多个仓库散着 | 项目实体（git 仓库路径、构建/测试命令）+ 任务 ↔ 运行 ↔ 交接包 ↔ 提交的关联 |
| **角色管理** | 所有会话都是同一个默认 Codex | 内建角色（架构师 / 开发 / 测试 / 审查 / 产品），角色卡直接映射线程参数（指令、沙箱、审批策略） |
| **验收靠人问** | 自报完成 | 每个任务带验收标准 + 验证命令；运行结束产出**交接包**（中文摘要 + 改动文件 + 验证结果），进 `review` 由人验收（通过 → `done`，打回必须写原因） |
| **工作区互相踩** | worktree / 分支手工建 | 每次运行自动建独立 git worktree + 独立分支（`codex/<slug>-a<N>`） |
| **审批没有收件箱** | 每次命令行手配 | 审批收件箱：允许一次 / 本会话允许 / 拒绝，真实回传到 `codex app-server` |
| **成本不可见** | 只有账户级 | 每次运行记录 tokens in / out / cached，按任务、按运行可查 |
| **过程黑盒** | TUI 只适合单会话 | 实时事件流（线程、思考帧、工具调用、验证、运行结束）+ 审计日志 |

## 界面

柔光 Soft UI · 双主题（亮 = 低饱和雾灰 + 新拟态浮雕；暗 = 「石墨 · 流光」深炭底 + 冷调辉光 + 同构浮雕），顶栏右上角一键切换，写入 `localStorage` 并随系统深浅色初始化。九个页面：

- **指挥中心** — 大时钟 + WIP 状态、当前项目完工进度、任务分布环形图、近 7 天活动柱状图、四个统计卡、**执行洞察卡**（验证通过率、平均运行时长、自修轮次、累计 tokens、自动放行审批数）、当前运行面板（实时滚动输出、已运行时长、token 用量）、最近动态
- **需求对话** — 左侧对话列表，右侧聊天；只读代码上下文，让模型把需求整理成**任务提案**（标题 / 说明 / 验收标准 / 角色 / 验证命令），点「创建任务」才写入看板（可直接进就绪）。对话记录存库，可删
- **项目管理** — 四个统计卡 + 项目卡片（渐变封面线稿 / 仓库路径 / 完工进度条 / 任务·审批·记忆统计 / 构建与验证命令 / 项目规约），新建、编辑、切换、删除（软删，有任务在跑时拒绝）
- **任务看板** — 七列并排（待办 / 运行中 / 待验收 / 已完成 / 阻塞 / 已取消 / 已归档），按父子关系排序；顶部可按标题/简报搜索、按角色筛选（已取消的任务可「移回待办」，已完成/已取消的任务可「归档」进已归档列（可「取消归档」还原，归档不改原始状态），阻塞/失败的任务可重新派发；验证不通过时引擎会把失败输出回灌同一会话自动自修最多 3 轮）
- **审批收件箱** — 待处理审批一键处置
- **A2A 双向协作** — 本机回环 A2A-lite 入口（默认关、必须配 token）：外部 agent 可提交任务并查询；本应用也可把任务委派给协作伙伴并同步对端状态；任务抽屉「协作」页签、消息留痕与审计。设置页可管理语义召回与协作伙伴。
- **数据备份与迁移** — 自动/手动 SQLite 快照（保留份数可配 5–100，默认 20）；一键导出脱敏数据包（剔除所有 token/密钥）；导入数据包校验完整性并走重启换库，自动留安全快照。
- **委派自动同步** — 对外委派的任务每 60 秒自动拉取对端状态（可关），状态变化写事件、桌面通知并触发 Webhook。
- **耗时与用量明细** — 指挥中心「执行洞察 → 耗时与用量明细」：按项目/角色的运行次数、平均耗时、tokens、费用，失败原因排行，近 7 天趋势。
- **记忆库** — 候选与生效中的记忆卡片，人工采纳后才生效
- **角色团队** — 内建角色职责、沙箱与审批策略
- **活动审计** — 事件与审计日志
- **设置** — 数据目录（可改、支持 `~/`、留空恢复默认，改动重启生效）、当前落盘位置（数据库/配置/worktrees/日志/程序路径，可一键在访达打开）、codex 可执行文件与模型参数（保存即对下一次派发/对话生效）

右侧任务抽屉：概览 / 运行 / 事件 / 交接包 / 审批五页签，交接包可一键「存为记忆候选」；任务可编辑（标题/简报/验收/验证命令/角色，运行中需先中断）、复制为新任务、软删除（连同子任务，运行中拒绝）。

设置页提供「立即备份数据库」：`VACUUM INTO` 生成一致快照到数据目录 `backups/flowlens-codex-<时间戳>.db`（启动时若距上次备份超过 20 小时也会自动备一份），自动只保留最近 10 份，并在设置页列出最近备份。

**审批自动放行**：设置页可配命令前缀白名单（每行一条，如 `cargo test`、`pnpm build`）。任务运行中请求审批的命令命中规则时引擎直接接受并记事件与审计，不弹审批横幅；只对「命令执行」类生效，含删除目录 / 提权 / 管道执行等危险片段的规则拒绝保存。

**任务导出**：任务抽屉「导出 .md」把任务（简报、验收、运行记录、交接包、最近事件）导成 Markdown 到数据目录 `exports/`。

**验收通过时的分支合并**：验收通过会自动把任务分支 `--no-ff` 合回项目默认分支。若与默认分支冲突，界面会列出冲突文件并给出「强制通过（不合入分支）」选项——分支保留、任务照常进已完成，稍后可手动合并；也可在仓库解决冲突后再点验收通过。

**任务模板**：看板右上角「模板」把重复任务存成模板（模板名 / 标题 / 角色 / 简报 / 验收标准 / 验证命令），下次点「用此新建」自动带出全部字段；任务抽屉「存为模板」可直接用已有任务沉淀模板。同名模板会覆盖更新。

**记忆库搜索**：记忆页可按标题/内容关键字过滤。

**快捷键**：`⌘/Ctrl+N` 新建任务，`⌘/Ctrl+K` 跳到看板并聚焦搜索框，`Esc` 关弹窗。

## 架构

```
┌──────────────────── FlowLens Codex (Tauri 2) ────────────────────┐
│  前端  app/src/  (原生 ES 模块 + CSS，无框架)                     │
│    main.js 界面与事件流 · fmt.js 纯函数 · styles.css 视觉          │
│        │  invoke (Tauri 命令)  ▲ flc-event 事件推送               │
│  后端  app/src-tauri/src/                                        │
│    lib.rs     31 个 Tauri 命令 + 事件桥                           │
│    engine.rs  调度器 / Context Pack / 记忆 / 审批 / 验收 / 交接包  │
│    db.rs      SQLite 15 张表（WAL，默认数据目录见下）             │
│    codex.rs   codex app-server 子进程 JSON-RPC v2 客户端          │
└──────────────────────────────────┬───────────────────────────────┘
                                   │ stdio JSON-RPC
                         codex app-server（执行引擎）
```

- **运行模型**：一个 run 一个 `codex app-server` 进程；`thread/start` 注入角色指令与 Context Pack，`turn/start` 执行，流式事件落 `task_events` 并推给前端；审批请求挂起后由界面回传。
- **数据目录**：默认 `~/Library/Application Support/FlowLens Codex/data`（Windows/Linux 走系统应用数据目录），不依赖 `~/.hermes`；可在「设置」页改（存到同级的 `config.json`，重启生效），`FLC_DATA_DIR` 仍可覆盖（优先级最高）——里面有 `flowlens-codex.db`、`logs/`、`worktrees/`。数据目录与 `.app` 都可整体搬到别处。
- **并发**：`WIP_LIMIT = 1`（默认单项目同时只跑一个任务）。
- **模型参数与 codex 路径**：优先级 `FLC_CODEX_ARGS` > 设置页 `codex_args` > 内置默认（DeepSeek Flash：`-c model_provider=deepseek -c model=deepseek-flash`）；codex 可执行文件走 设置页 `codex_bin` > `FLC_CODEX_BIN` > PATH 里的 `codex`。**模型凭据只留在 `~/.codex/config.toml` / 环境变量，不写进本仓库。**

## 构建

```bash
cd app
pnpm install             # 首次需要放行 esbuild 构建脚本（pnpm-workspace.yaml 已随仓库提供）
pnpm build               # 前端产物 → dist/
pnpm tauri build --bundles app   # 打 .app（产物在 src-tauri/target/release/bundle/macos/）
```

- 需要 Node 20+、pnpm、Rust 1.94+、`codex-cli`（实测 0.178.0）已在 PATH。
- macOS 27 构建注意：release 必须 `strip = "none"`，链接器走 `src-tauri/scripts/linkwrap.py`（绕开 ld-27200 的 Mach-O 字符串表对齐 bug）。

## 无界面 CLI（`flc-cli`）

与桌面端同一引擎、同一数据库，用于冒烟与脚本编排：

```bash
cargo build --bin flc-cli --manifest-path app/src-tauri/Cargo.toml
alias flc=app/src-tauri/target/debug/flc-cli

flc bootstrap
flc project-add --name demo --repo /path/to/git/repo --test "make test"
flc task-add --project <prj> --title "…" --spec "…" --acceptance "a|b" \
             --verify "grep -q hello hello.txt" --status ready
flc run-auto --id <tsk> --timeout 600     # 派发 + 等待 + 自动批准挂起审批
flc task --id <tsk>                       # 详情：runs / handoffs / events / context_packs
flc review --id <tsk> --pass --note "验收通过"
flc review --id <tsk> --note "打回原因"    # 打回必须写原因
flc task-update --id <tsk> --title "…" --spec "…" --verify "…" --acceptance "a|b"
flc task-delete --id <tsk>                # 软删（含子任务），运行中拒绝
flc backup-db                             # 备份数据库到 <data>/backups/
flc backups                               # 列出最近的备份
flc export-task --id <tsk>                # 导出任务为 Markdown 到 <data>/exports/
flc auto-approve-rules                    # 查看审批自动放行规则
flc auto-approve-rules --rules "cargo test\npnpm build"   # 设置规则（\n 分行）
flc template-list                         # 任务模板列表
flc template-add --name "回归自检" --title "跑回归" --acceptance "单测全绿|报告写出" --verify "cargo test --lib"
flc template-from-task --task <tsk> --name "回归自检"   # 把已有任务存为模板
flc template-delete --id <tpl>            # 删除模板
flc insights                              # 执行洞察数据（JSON）
flc reopen --id <tsk>                     # 已取消任务移回待办
flc task-archive --id <tsk>               # 归档已完成/已取消任务（进「已归档」泳道）
flc task-unarchive --id <tsk>             # 取消归档
flc memories --project <prj>              # 记忆（--status candidate|active）
flc embed-reindex                         # 预计算记忆语义向量（需先开 embedding_enabled）
flc a2a-serve                             # A2A-lite 回环服务（需设置页开启并提供 token）
flc a2a-peers                             # 列出协作伙伴
flc a2a-peer-save --name "B 团队" --url http://127.0.0.1:8792 --token ***
flc a2a-delegate --id <tsk> --peer-id <peer>   # 把任务委派给外部 agent
flc a2a-sync --id <tsk>                   # 同步对端任务状态
```

## 测试

```bash
cd app && node --test               # 前端纯函数单测
cargo test --lib --offline            # 需要在 app/src-tauri 下执行；Rust 单测（串行执行）
cargo check --offline --all-targets
```

当前实测基线（2026-12-21）：前端 **11 通过 / 0 失败**；Rust `cargo test --lib` **6 通过 / 0 失败**；`cargo check --all-targets` 0 错 0 警；`pnpm build` 通过。

### 界面自检（真实后端 + headless Chrome）

```bash
cd app
node e2e/uicheck.mjs --data /tmp/flc-ui/data --out /tmp/flc-ui/shots --seed --repo <一个 git 仓库路径>
```

也可直接运行 `node e2e/uicheck.mjs`：脚本会在系统临时目录自建夹具仓库并自动播种，数据与截图都不写入项目仓库。

把 `dist/` 用本地 HTTP 伺服起来，注入 `window.__TAURI__` 替身，替身的每个 `invoke` 都在 Node 里起一次 `flc-cli`（同一个引擎、同一个 SQLite），所以界面数据 100% 来自真实后端；命令名、入参、返回结构对不上会当场报错。脚本会走完九个页面 + 对话提案创建任务 + 任务抽屉四个页签 + 项目编辑弹窗 + 新建任务弹窗 + 亮暗双主题切换与刷新持久化，逐张截图并做布局体检（横向溢出 / 零尺寸带字节点 / 文字溢出不省略）、收集控制台报错。

最近一次结果（2026-12-21）：**9 个页面 + 对话创建任务 + 双主题全部通过，25 张截图（含暗色 5 张），控制台 0 报错，布局异常 0**。

## 端到端冒烟（已实测跑通）

在临时 git 仓库 + `deepseek-flash` 上：

> 建项目 → 建任务 → `run-auto` 派发 → 引擎建 worktree（分支 `codex/hellotxt-hello-a1`）→ `codex app-server` 执行 → 模型在 worktree 写出 `hello.txt` → 验证命令 `grep -q hello hello.txt` 退出码 0 → 自动生成中文交接包 → 任务转 `review` → `review --pass` → `done`。

数值：成功那次运行 attempt 2 `succeeded`，tokens in 64,818 / out 540 / cached 48,384；attempt 1 因模型名写错失败（记录在案）。

## 文档

- [`00-产品与架构设计.md`](00-产品与架构设计.md) — 问题清单、产品定义、架构、数据模型、里程碑（705 行）
- [`01-演进路线.md`](01-演进路线.md) — 2026-12-22 整合版路线：现状基线、阶段 A–D（信任 / 知识 / 自主 / 规模）与每批验收
- [`SECURITY.md`](SECURITY.md) — 数据落地位置与凭据口径

## 许可

MIT

- **阶段 I（0.4.0）**：每日预算熔断（全局/单项目 tokens 与费用上限，80% 预警、用尽暂停派发并通知）、委派结果回流（对端完成后一键采纳为本地交接包）、全局搜索（⌘K 搜任务/项目/记忆/事件）与跨项目总览、自动生成全局周报（Markdown 导出，可每 7 天自动）；设置页可改并发上限与单项目上限。
- **阶段 J 1+3（0.5.0）**：Codex 交互式提问（运行中 Agent 的提问进入审批页，可选选项/填空回答后继续执行，不再被拒绝）、周报接入 AI 复盘建议与下周待办、定时计划支持每周/每月周期、周报生成后可推送通知。
