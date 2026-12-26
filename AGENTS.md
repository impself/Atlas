# AGENTS.md — Atlas 工程协作与原子化开发规范

本文件定义了 AI 编程助手在 **Atlas**（本地优先个人发展与项目资产管理工具）仓库中必须严格遵守的架构边界、开发纪律与代码交付标准。

**最高原则：小步原子化交付、严格控制单次 Diff 体积、核心代码必须方便人类逐行 Review。任何破坏可审查性的“大而全”改动均视为不合格。**

---

## 1. 项目概览与技术栈

- **产品定位**：Local-first 跨平台桌面应用，本地 SQLite 数据库（配合内容寻址 `$APPDATA/assets/` 图片目录）为唯一数据源（Single Source of Truth）。
- **后端 / 桌面层**：Tauri v2 (`protocol-asset`) + Rust (`rusqlite` bundled/backup + `r2d2_sqlite` + `rusqlite_migration` + `specta` / `tauri-specta` / `specta-typescript` + `uuid` v7 + `chrono` + `sha2` + `zip`)。
- **前端层**：React 19 + TypeScript (strict) + Vite + Tailwind CSS v4 + `shadcn/ui` + `@tanstack/react-query` + `zustand` + **Tiptap v3 (`@tiptap/markdown`)** + `cmdk`。
- **当前阶段**：v0.1 MVP（项目档案、渐进式结构化踩坑库、轻量 MADR 决策、STAR 收获与一键提炼、带别名的技术栈词典、Token 级全局瞬搜、Markdown 导出、分级热备与安全恢复）。

---

## 2. 目录结构与硬性架构边界

```text
docs/                             # 项目规格与单一开发演进日志
├── PRD.md                        # 产品需求文档
├── PLAN.md                       # 里程碑与原子步骤追踪清单
├── DEVLOG.md                     # 单一增量开发演进记录（禁止每步拆散生成碎片 md）
└── LEARNING.md                   # 单一持续积累的伴学笔记（Rust / Tauri / 工程机制）；每步教学内容同步沉淀于此（禁止拆成碎片 md）

src/                              # React 19 + TypeScript 前端
├── app/                          # 应用壳层（路由、QueryClient、三段式布局、关窗 flush 守卫）
├── bindings.ts                   # [自动生成] tauri-specta 导出文件，严禁手动修改
├── components/
│   ├── ui/                       # shadcn/ui 基础组件
│   ├── editor/                   # [核心] Tiptap v3 纯 MD 编辑器与相对路径图片 NodeView
│   └── command-palette/          # Cmd/Ctrl + K 全局搜索与命令面板
├── features/                     # 按业务域划分（projects / pitfalls / skills / settings）
├── lib/                          # 通用前端基础设施（ipc 封装、queryKeys、cn 工具）
└── stores/                       # Zustand（仅存放纯 UI 状态与未落盘脏状态表）

src-tauri/                        # Rust 本地后端与 Tauri 安全配置
├── tauri.conf.json               # [核心] CSP 与 assetProtocol 安全边界配置
├── capabilities/                 # [核心] Tauri v2 最小权限声明（default.json）
└── src/
    ├── main.rs / lib.rs          # Tauri 入口、State 注入、Command 注册与 bindings 导出测试
    ├── db/                       # [核心] r2d2_sqlite 连接池、PRAGMA 初始化、迁移、分级热备与安全恢复
    │   └── migrations/           # [核心] 版本化增量 SQL 迁移脚本
    ├── domain/                   # [核心] 强类型领域模型与结构化 AppError（含 specta::Type）
    ├── services/                 # [核心] 业务逻辑、事务管理、SearchIndexer FTS 同步、DomainEvent 派发
    ├── exporter/                 # [核心] Markdown 档案、简历 STAR 渲染器与 .zip 全量归档
    └── commands/                 # 极薄 IPC 适配层：仅做参数反序列化与透传至 services
```

### 不可违背的架构红线
1. **单向依赖**：`Frontend -> bindings.ts -> commands/ -> services/ -> db/`。严禁 `commands/` 直接写 SQL，严禁前端引入 `tauri-plugin-sql` 或拼接任何 SQL。
2. **核心区域标记**：凡涉及 `src-tauri/src/db/`、`migrations/`、`domain/`、`services/`、`exporter/`、`src/components/editor/`、`src-tauri/tauri.conf.json` 及 `src-tauri/capabilities/` 的改动，均属于**核心代码（Core Code）**，适用最严格的审查体积限制。
3. **自动生成文件隔离**：`src/bindings.ts`、`Cargo.lock`、`pnpm-lock.yaml` 或新引入的 `shadcn/ui` 基础组件，**不得与核心 Rust 业务逻辑（`db/domain/services/exporter`）混在同一步提交**，防止大体积生成文件干扰核心代码逐行 Review（极薄 `commands/` 暴露与 `cargo test` 刷新 `bindings.ts` 可合并为一个适配小步）。

---

## 3. 小步原子化开发与人工 Review 协议（强制执行）

### 3.1 单次交付体积预算（Diff Budget）
每次交付仅允许完成**一个最小可验证原子任务**，同步勾选 `docs/PLAN.md` 并在 `docs/DEVLOG.md` 追加简明演进记录（严禁每步在 `docs/` 下新建独立碎片 md 文件），尽量遵守以下上限（不含自动生成文件）：

| 代码类别 | 单次净增删行数上限 | 修改文件数上限 | 拆分要求 |
| :--- | :--- | :--- | :--- |
| **核心代码（Rust DB / SQL / Domain / Service / Exporter / Editor / 安全配置）** | **≤ 150 行**（理想 60–120 行） | **1–3 个业务文件** | 每次只做单一职责（如仅建表迁移、仅写 1 个实体 Service、仅写混合检索路由）。 |
| **普通前端业务 / IPC 适配与 UI 组件** | **≤ 220 行** | **1–4 个业务文件** | 每次只做 1 个独立组件或 1 个视图交互，避免同时改多个页面。 |
| **单元测试 / 集成测试** | 可随对应核心代码一并交付（总增量仍需保持精炼） | 1–2 个测试文件 | 核心逻辑变更必须同步附带对应单测。 |

> **拆分规则（尽量满足）**：如果在编码前预估改动超过上述上限，**尽量主动拆分为多个更小的子步骤**；但拆分不得妨碍项目进展——纯依赖/配置类等不含业务逻辑的改动，或强耦合、拆开后无法独立验证的改动，允许合并为一步交付，在预告中说明理由，并在 Review 导读卡中按文件分段列出以便逐块 Review。

### 3.2 严格禁止混合的改动类型
在单次原子交付中，**严禁**将以下任意两类工作混在一起：
- **禁止**「前后端核心混改」：先交付后端 Rust Service + 单测并通过 Review，再在后续步骤暴露 Command / 对接前端 UI。
- **禁止**「重构 + 新功能混改」：如发现旧代码需重构，先单独提一个纯重构小步，或记录待办，禁止在功能改动中夹带无关重构或格式化无关文件。
- **禁止**「Schema 迁移 + 复杂业务 + UI 混改」：数据库表结构与迁移脚本必须独立成步，优先 Review。
- **禁止**「脚手架/依赖安装 + 业务逻辑混改」：新增 crate 或 npm 依赖需提前说明理由并单独变更配置文件。

### 3.3 核心代码开发标准流程（Plan -> Code -> Verify -> Stop）

每推进一个原子步骤，必须按以下四步执行，**不得跨步连续修改**：

1. **微方案预告（仅核心代码变更或开启新模块时执行）**
   动手改代码前，用 5–10 行说明：
   - 本步唯一目标
   - 涉及文件路径与关键函数/表签名
   - 预估改动行数与不在本步范围内的事项（Out of Scope）
   - 若涉及架构取舍或新增依赖，先等待人类确认再写代码。
2. **原子实现**
   严格按预告范围编码，不碰无关代码、不顺手修改未授权文件。
3. **本地质量门禁验证**
   交付前必须运行对应检查命令并确认全部通过（详见第 5 节）。
4. **结构化 Review 交接并暂停（STOP）**
   完成后输出统一交付与 Review 导读卡（含原子目标、改动清单、重点盯防区、验证证据、建议 Commit Message 与下一步预告；**若本步涉及 Rust 代码或 `Cargo.toml` 变更，必须同步附带 3.5 节规定的「Rust 实战伴学精讲」**），随后**立即停止并等待人类 Review 确认**；**未经用户明确指令，严禁自动执行 `git commit` 或 `git push`**。

### 3.4 原子拆分示范（Good vs Bad）

- **❌ Bad（禁止）**：“实现踩坑库功能”——一次修改 12 个文件、900 行，同时包含 SQL 建表、Rust CRUD、FTS 索引、Tauri Command、前端列表与抽屉表单。
- **✅ Good（强制按此粒度拆分，且 `SearchIndexer` 已在 M1 底座就绪）**：
  - `Step 3.1a [Core]`：实现 `Pitfall` 领域模型与 `PitfallService`（CRUD + 多对多技能绑定 + 同一写事务同步 `SearchIndexer` + 单测）（~130 行，2 文件）。
  - `Step 3.1b`：暴露 Pitfall Tauri Commands 并通过 `cargo test` 刷新 `src/bindings.ts`（~55 行，2 业务文件 + 自动生成文件）。
  - `Step 3.1c`：实现前端项目内踩坑列表与单框极速新建入口（~140 行，2 文件）。
  - `Step 3.1d`：实现右侧渐进式踩坑编辑抽屉、贴图与自动保存（~160 行，2 文件）。
  - `Step 3.1e`：实现一级导航「全局踩坑库」多维筛选与回跳视图（~150 行，2 文件）。

### 3.5 Rust 实战伴学与零基础友好 Review 协议（强制执行）

审阅者当前尚未学过 Rust。为确保审阅者在开发全周期内**既能循序渐进掌握 Rust 核心编程范式，又能真正看懂每一行后端 Diff 完成高质量人工 Review**，凡涉及 `src-tauri/`（Rust 源码、`Cargo.toml`、构建脚本与单测）的原子步骤，必须严格执行以下伴学规范：

1. **100% 绑定当步真实代码，拒绝脱离代码的空泛教科书说教**：
   每次涉及 Rust 改动时，在交付回复中附带精炼的 **「🦀 Rust 实战伴学导读」**，直接链接本步改动的文件与行号逐段拆解。
2. **跨语言直观映射（以 TypeScript / 常见语言为桥梁）**：
   遇到新语法时先给直观心智模型（例如：将 `Result<T, E>` + `?` 对照为“编译期强制检查的显式错误返回，取代隐式 `throw/try-catch`”；将 `&T` / `&mut T` 借用对照为“编译期零开销的读写锁：要么多个只读引用，要么唯一可变引用”；将 `trait` + `#[derive]` 对照为“`interface` + 编译期代码自动生成”）。
3. **一次讲透 1–2 个核心机制与防坑原理**：
   随项目推进按需拆解模块树（`mod` / `pub`）、所有权与移动（Move vs Clone）、模式匹配（`match` / `if let`）、宏（`foo!()` 与 `#[attr]`）、RAII 资源自动释放（如 SQLite `Transaction` 离开作用域未 `commit` 自动回滚）及并发安全（`Send` / `Sync` / 连接池），讲清**“为什么 Rust 编译器强制这样写、帮我们消除了哪类运行时 Bug”**。
4. **代码内适度教学注释**：
   在首次出现的地道 Rust 惯用法（Idioms）或所有权/事务边界处，保留简明扼要的中文意图注释（不写冗余废话），确保日后回看源码依然一目了然。
5. **伴学内容同步沉淀到 `docs/LEARNING.md`**：
   每次交付回复中的「🦀 Rust 实战伴学导读」须在交付时同步整理进 `docs/LEARNING.md`（按机制主题归档、标题注明来源步骤、链接真实代码行号），确保日后回看不必翻聊天记录；该文件单一积累，严禁为此在 `docs/` 下新建碎片 md。

---

## 4. 核心工程不变量（Engineering Invariants）

所有代码实现必须无条件遵守以下约束，人工 Review 时将以此为基线逐项核对：

### 4.1 数据库、连接池与备份恢复（SQLite）
- **主键与时间格式**：全部业务实体主键统一使用 **UUIDv7**（`TEXT`），禁止使用 `INTEGER AUTOINCREMENT`；全部持久化时间戳统一采用 **UTC RFC3339（ISO-8601 `TEXT`）**。
- **连接池初始化 PRAGMA**：采用 `r2d2_sqlite` 管理连接，必须在 `with_init` 钩子中确保**每一个打开的连接**立即设置：`busy_timeout = 5000ms`、`PRAGMA journal_mode = WAL;`、`PRAGMA synchronous = NORMAL;` 与 `PRAGMA foreign_keys = ON;`（严禁将 PRAGMA 写进迁移 SQL 脚本内）。
- **迁移不可变性**：已合入的 `migrations/` 脚本**严禁回头修改**；任何表结构变更必须新增下一个版本号的增量迁移。
- **分级热备与按需迁移强备**：启动自动热备（`daily`，当日去重，保留最近 14 份）与迁移前快照（`pre-migration`，独立保留最近 5 份）分槽管理；**仅当数据库已存在旧版表且 `migrations.pending_migrations() > 0` 时**才触发 `pre-migration` 热备，防止无迁移重启挤占快照配额。
- **WAL 安全恢复红线**：**严禁引导或执行对 WAL 主库的裸文件直接覆盖**；恢复快照或导入 `.zip` 归档必须通过后端安全恢复流程完成（关闭/排空连接池 → 清理残留 `-wal` 与 `-shm` 文件 → 原子替换 `.db` 并同步 `assets/` → 重新初始化连接池）。
- **事务一致性**：任何实体写操作（Create / Update / Delete）与其对应的 `search_fts` 更新及多对多关联变更（包括技能合并与别名迁移），**必须在同一个 SQLite 事务内完成**。

### 4.2 检索、单一 Markdown 真源与本地图片安全
- **Token 级混合检索路由**：`SearchService` 必须先按空白符切分输入为查询词（Tokens）：
  - 对 `token.chars().count() >= 3` 的子词：将内部 `"` 转义为 `""` 并用双引号包裹，走 `search_fts` FTS5 `trigram` `MATCH`；
  - 对 `token.chars().count() < 3` 的短子词：转义 `\`、`%`、`_` 后，直接在归一化窄表 `search_fts` 上执行 `LIKE '%...%' ESCAPE '\'`；
  - 多 Token 在同一查询内取交集过滤并按标题命中权重排序，确保 `"Go 内存"`、`"Rust 锁"`、`"100%"` 等组合词与特殊符号零漏召回、零语法报错；同时提供全量重建 FTS 索引的方法。
- **纯净 Markdown 单一真源（SSOT）**：富文本统一采用 **Tiptap v3 + 官方 `@tiptap/markdown`**，数据库仅持久化干净的 GFM Markdown（`*_md`），**不冗余存储编辑器私有 ProseMirror JSON**，从根源消除双格式漂移，确保前端回显、后端导出、FTS 索引与未来本地 MCP Server 读写 100% 同源。
- **本地图片相对路径隔离与 CSP 安全**：
  - 剪贴板图片按 SHA-256 哈希去重存入 `$APPDATA/assets/<hash>.<ext>`；数据库与 Tiptap 编辑器文档模型层（`node.attrs.src`）**始终只存相对路径 `assets/<hash>.<ext>`**，仅在自定义 `Image` NodeView 渲染 `<img />` 时通过 `convertFileSrc(join(appDataDir, src))` 动态转换为展示 URL，严禁将 `asset://` 或 `http://asset.localhost` 绝对路径写入数据库；
  - `Cargo.toml` 中 `tauri` 必须启用 `protocol-asset` 特性；`tauri.conf.json` 必须启用严格 CSP（显式声明 `img-src 'self' asset: http://asset.localhost blob: data:`，**严禁设置 `"csp": null`**），且 `assetProtocol.scope` 严格限定为 `["$APPDATA/assets/**"]`（**严禁放行 `"**"`**）。
- **未来 AI 插件钩子**：`services/` 层所有写操作统一调用内部事件派发器（`DomainEvent`，v0.1 为轻量内存分发或 No-op），不将核心业务强耦合到外部插件。

### 4.3 Rust、TypeScript 与三层防丢自动保存纪律
- **Rust 错误处理**：生产路径**禁止**使用 `.unwrap()`、`.expect()` 或 `panic!()`；统一返回领域 `Result<T, AppError>`，`AppError` 需标注 `#[derive(Serialize, specta::Type)]` 并采用带 `code` 判别标签的结构化枚举供前端穷举处理。
- **`tauri-specta` 类型安全**：精确锁定 `specta`、`tauri-specta`、`specta-typescript` 配套版本，配置大整数导出为 number（锁定版本中的 API 为 `Builder::dangerously_cast_bigints_to_number`，即旧文档所称的 `BigIntExportBehavior::Number`；超过 2^53 的整数会丢精度，传输类型应避免 `i64` / `u64`），并提供 `#[test] fn export_bindings()` 单元测试以便通过 `cargo test` 无头生成与校验 `src/bindings.ts`；TypeScript 严禁使用 `any` 或 `@ts-ignore`，禁止前端重复手写后端 DTO 接口。
- **数据流职责**：前端异步数据统一走 `@tanstack/react-query`（配合清晰稳定的 `queryKey` 工厂与精确失效），Zustand 仅存纯 UI 状态（侧边栏折叠、当前抽屉 ID、筛选条件、未落盘脏状态注册表）。
- **三层防丢自动保存**：编辑区统一使用防抖（500ms）自动保存，并同时覆盖三类边界强制 flush 未保存脏数据：
  1. 切换当前编辑实体 `entityId` 时；
  2. 编辑组件 `unmount` 卸载时；
  3. **Tauri 窗口触发 `onCloseRequested`（如 `Alt+F4` / `Cmd+Q` / 点击关闭按钮）时**，必须 `preventDefault()` 等待全部挂起的保存 IPC 落盘完成后再销毁窗口。

---

## 5. 验证与质量门禁命令

提交或交接任何原子步骤前，按改动范围运行对应命令（统一收敛在跨平台 `package.json` scripts 与 `cargo` 中，不使用平台受限的 `Makefile`），严禁跳过验证直接宣称完成：

```bash
# Rust 后端（改动 src-tauri/ 时必跑）
cd src-tauri && cargo fmt --check
cd src-tauri && cargo clippy --all-targets -- -D warnings
cd src-tauri && cargo test

# 前端（改动 src/ 时必跑）
pnpm typecheck          # tsc --noEmit
pnpm lint               # eslint
pnpm test               # 前端单测/组件测试（配置后必跑）

# 全量验证（里程碑收口或跨层集成验证时必跑）
pnpm verify
```

---

## 6. 明确禁止的行为（Anti-Patterns）

1. **禁止未经请求的大范围改动**：不得擅自升级锁定的依赖版本、修改无关文件缩进、重构超出本步目标的模块。
2. **禁止静默吞错或写假实现**：遇到阻塞或环境问题必须如实报告，禁止用空 `catch {}`、`todo!()` 或 mock 假数据蒙混过关。
3. **禁止跳过人工确认直接提交/推送 Git**：除非用户明确发出 `git commit` / `git push` 指令，否则仅保留干净的工作区改动并提供建议 Commit Message。
4. **禁止将多个 Milestone 或多个原子步骤打包在单次输出中**。
