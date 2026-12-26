# Atlas v0.1 MVP 原子化开发计划

本计划严格遵循 [`AGENTS.md`](../AGENTS.md) 中的**小步原子化交付与人工 Review 规范**：
- 核心代码（Rust DB / SQL / Domain / Service / Exporter / Editor / 安全配置）单次交付尽量控制在 **≤ 150 行、1–3 个业务文件**（纯依赖/配置类改动可合并交付，不得因此阻碍进度）；
- 严禁前后端核心逻辑混改、Schema 迁移与复杂业务混改、依赖安装与业务代码混改；
- `SearchIndexer` 在 Milestone 1 底座即前置就绪，后续每个业务实体写操作在落地的当步即在同一 SQLite 事务内完成 `search_fts` 同步；
- 每个原子步骤（`Step X.Ya`）交付后均需通过本地质量门禁、更新进度并**暂停等待人工 Review 确认**。

---

## 1. 锁定的核心依赖

| 侧 | 核心依赖 | 用途与关键配置 |
| :--- | :--- | :--- |
| **Rust 桌面容器** | `tauri` v2 (`protocol-asset`), `tauri-plugin-dialog`, `tauri-plugin-opener`（`tauri-plugin-fs` 暂不声明：文件读写统一走 Rust 命令，出现前端直读文件的需求时再加） | 桌面窗口、本地图片安全协议、原生保存弹窗、默认浏览器打开外链 |
| **强类型 IPC** | `specta`, `tauri-specta`, `specta-typescript` | 精确锁定配套版本（已锁 `tauri-specta =2.0.0-rc.30` / `specta =2.0.0-rc.29`（特性 `uuid1`、`chrono04`）/ `specta-typescript =0.0.16`；配置大整数导出为 number（本版本 API 为 `dangerously_cast_bigints_to_number`）），支持 `cargo test` 无头导出 `src/bindings.ts` |
| **存储、并发与归档** | `rusqlite` (`bundled`, `backup`), `r2d2`, `r2d2_sqlite`, `rusqlite_migration`, `uuid` (`v7`, `serde`), `chrono` (`serde`), `sha2`, `hex`, `zip`, `thiserror`, `serde`, `serde_json`（`rusqlite 0.43` 与 `r2d2_sqlite 0.38` / `rusqlite_migration 2.9` 对齐；`zip` 关默认特性仅开 `deflate`；`sha2 0.11` 与 tauri 对齐） | 嵌入式 SQLite、连接池与统一 PRAGMA 注入、版本化迁移、UUIDv7、图片 SHA-256 去重、`.zip` 整包备份归档、结构化错误 |
| **前端框架生态** | React 19, TypeScript (`strict`), Vite, Tailwind CSS v4, `shadcn/ui` 4.x（`radix` 底层库 + `vega` 预设）, `@tanstack/react-query`, `zustand`, `react-router-dom` | UI 组件体系、异步服务端状态缓存与失效、纯 UI 状态管理、视图路由 |
| **编辑器与命令面板** | **Tiptap v3**（全家精确锁定 `3.35.3`） (`@tiptap/react`, `@tiptap/starter-kit`, **`@tiptap/markdown`**, `@tiptap/extension-image`, `@tiptap/extension-table`, `@tiptap/extension-code-block-lowlight`), `lowlight`, `cmdk`, `lucide-react` | 纯净 GFM Markdown 单一真源双向编辑、相对路径图片 `NodeView` 隔离渲染、代码块高亮、`Cmd/Ctrl + K` 命令面板 |

---

## 2. 分阶段里程碑与原子步骤清单

> 预计总工作量：16–20 有效人日（4 个 Milestone，每个 Milestone 产出可运行、可验收的闭环版本）。

### Milestone 1：工程骨架、数据底座、FTS 索引器与 IPC 链路（预计 4.5 人日）

**里程碑目标**：打通 Tauri v2 + `r2d2_sqlite` + 分级热备/安全恢复 + `SearchIndexer` + `tauri-specta` 强类型调用链，完成最小垂直冒烟。

- [x] **Step 1.1a**：初始化 Tauri v2 + React 19 / TS (`strict`) + Tailwind CSS v4 基础脚手架与 `package.json` 跨平台质量门禁脚本（`typecheck` / `lint` / `check:rust` / `verify`）。
- [x] **Step 1.1b**：引入 `shadcn/ui` 基础配置、核心前端 npm 依赖、Rust `Cargo.toml` 锁定依赖清单及 `src-tauri/capabilities/default.json` 最小权限基线（纯依赖与配置，不含业务逻辑）。（已落地：shadcn 4.x `radix` 底层库 + `vega` 预设；`assetProtocol` scope 与 CSP `img-src` 安全边界同步配置；`tauri-plugin-fs` 暂不声明，详见 DEVLOG）
- [x] **Step 1.2a `[Core]`**：编写 `db/migrations/001_core_tables.sql`（`projects`、`skills`、`project_skills`、`entity_links` 四张基础表与索引）及 `rusqlite_migration` 加载器单元测试。
- [x] **Step 1.2b `[Core]`**：编写 `db/migrations/002_assets_and_fts.sql`（`pitfalls`、`pitfall_skills`、`decisions`、`harvests` 四张资产表与 `search_fts` trigram 虚拟表）及外键级联约束单元测试。
- [x] **Step 1.2c `[Core]`**：实现 `db/mod.rs` 连接池管理器（基于 `r2d2_sqlite` `with_init` 统一注入 `busy_timeout=5000ms`、`WAL`、`synchronous=NORMAL`、`foreign_keys=ON`，初始化 `$APPDATA` 目录并接入迁移）及连接属性单测。
- [x] **Step 1.3a `[Core]`**：实现 `db/backup.rs`（`daily` 当日去重热备保留 14 份、`pending_migrations > 0` 按需 `pre-migration` 强备保留 5 份、内置排空连接池并清理 `-wal/-shm` 的安全恢复逻辑）及备份恢复闭环单测。
- [x] **Step 1.4a `[Core]`**：定义 `domain/error.rs`（带 `code` 判别标签的 `AppError`）、`domain/event.rs`（`DomainEvent` 轻量派发占位）与 `services/search_indexer.rs`（接收 `&Transaction` 的通用 `upsert_fts` / `delete_fts` + 事务单测）。
- [x] **Step 1.4b `[Core]`**：定义 `domain/project.rs` 与最小 `ProjectService`（`create` / `list`，在同一写事务内同步调用 `SearchIndexer` 并派发 `DomainEvent`）+ 单元测试。
- [x] **Step 1.4c**：集成 `tauri-specta`（配置 `BigIntExportBehavior::Number` 与 `#[test] fn export_bindings()` 无头导出测试），暴露最小 Project Commands 并生成第一版 `src/bindings.ts`。
- [x] **Step 1.5a**：搭建前端三段式工作台外壳（可折叠侧边栏、路由骨架、React Query Provider、Zustand 脏状态表与 Tauri `onCloseRequested` 关窗 flush 拦截器）并跑通项目列表读写冒烟。

---

### Milestone 2：项目工作台、带别名的技术栈词典与无污染 Markdown 编辑器（预计 5 人日）

**里程碑目标**：完成「项目档案」主体、「技术栈词典（含别名合并）」及模型层纯相对路径隔离的 Tiptap v3 Markdown 概览编辑体验。

- [x] **Step 2.1a `[Core]`**：完善 `ProjectService`（详情读取、更新、置顶、删除、状态/定位/技术栈组合筛选、关联踩坑/ADR/收获计数统计，写操作事务同步 `SearchIndexer`）+ 单元测试。
- [x] **Step 2.1b**：暴露完整 Project Commands 并通过 `cargo test` 刷新 `src/bindings.ts`。
- [x] **Step 2.1c**：实现前端项目列表页（卡片网格/紧凑列表切换、多维筛选栏、新建项目弹窗）。
- [x] **Step 2.2a `[Core]`**：实现 `Skill` 领域模型与 `SkillService`（CRUD、名称与 `aliases_json` 大小写不敏感查重匹配、项目绑定解绑、实战证据反查、**事务化技能合并自动沉淀旧名至别名并同步 `SearchIndexer`**）+ 单元测试。
- [x] **Step 2.2b**：暴露 Skill Commands 并刷新 `src/bindings.ts`。
- [x] **Step 2.2c**：实现项目工作台顶部技术栈 Chips 绑定器（模糊匹配名称与别名 + 回车即建即绑 + 角色备注内联编辑）。
- [x] **Step 2.2d**：实现一级导航「技术栈词典」页面（按分类分组展示、右侧实战证据反查抽屉、重命名/别名管理与技能合并弹窗）。
- [x] **Step 2.3a `[Core]`**：实现本地图片资产服务与 Command（SHA-256 哈希去重写入 `$APPDATA/assets/`、未引用孤儿图片扫描与清理）并配置 `tauri.conf.json` 严格 CSP（`img-src` 放行 `asset:` 与 `http://asset.localhost`）及 `assetProtocol` scope（锁死 `$APPDATA/assets/**`）。
- [x] **Step 2.3b `[Core]`**：封装通用 Tiptap v3 `MarkdownEditor`（基于官方 `@tiptap/markdown` 纯 `*_md` 输入输出、表格与代码块高亮、剪贴板贴图及**模型层保持 `assets/<hash>.<ext>` 纯相对路径的自定义 `Image` NodeView**）与通用 `useAutoSave` Hook。
- [x] **Step 2.3c**：实现项目工作台顶栏与「概览 Tab」（内联标题、状态切换、外链打开、含 `local_repo_path` 的元信息编辑、500ms 防抖自动保存与三层 flush 接入）。

---

### Milestone 3：核心差异化资产模块——渐进式踩坑库、轻量 MADR 与 STAR 提炼（预计 5 人日）

**里程碑目标**：落地低摩擦「渐进式踩坑库（项目内+全局）」「含备选方案的轻量 MADR」「强类型 STAR 收获与一键草稿提炼」。

- [x] **Step 3.1a `[Core]`**：实现 `Pitfall` 领域模型与 `PitfallService`（支持仅标题极速创建 `open` 单、多对多技能绑定、跨项目多维筛选、切为 `solved` 自动维护 `resolved_at`、写事务同步 `SearchIndexer`）+ 单元测试。
- [x] **Step 3.1b**：暴露 Pitfall Commands 并刷新 `src/bindings.ts`。
- [x] **Step 3.1c**：实现项目内「踩坑库 Tab」左侧列表与单框极速新建入口（严重度徽章、列表内一键状态切换、状态过滤）。
- [x] **Step 3.1d**：实现右侧渐进式踩坑编辑抽屉（现象/根因/解法三段 Markdown 编辑与贴图支持、`open` 状态下空根因/解法轻量折叠、`reference_url` 跳转、自动保存）。
- [x] **Step 3.1e**：实现一级导航「全局踩坑库」页面（跨项目按技术栈/状态/严重度/所属项目组合过滤 + 右侧抽屉预览编辑 + 一键跳回所属项目）。
- [x] **Step 3.2a `[Core]`**：实现 `Decision`（轻量 MADR：含 `alternatives_md` 与可空自引用 `superseded_by_id`）领域模型、`DecisionService`（CRUD + 写事务同步 `SearchIndexer`）与单元测试。
- [x] **Step 3.2b**：暴露 Decision Commands、刷新 `src/bindings.ts`，并实现项目内「架构决策 Tab」（时间倒序卡片流、`superseded` 关联跳转、右侧四段式编辑抽屉）。
- [x] **Step 3.3a `[Core]`**：实现 `Harvest`（强类型 STAR 四列 + 里程碑/通用复盘）领域模型、`HarvestService`（CRUD + 写事务同步 `SearchIndexer`）与单元测试。
- [x] **Step 3.3b**：暴露 Harvest Commands、刷新 `src/bindings.ts`，并实现项目内「收获与里程碑 Tab」（四栏紧凑 STAR 编辑器 + 从踩坑/ADR 抽屉**一键提炼生成 STAR 收获草稿**闭环）。

---

### Milestone 4：Token 级全局瞬搜、导出/整包归档体系与发布打磨（预计 4.5 人日）

**里程碑目标**：完成零漏召回 Token 级混合检索引擎、高价值 Markdown/简历导出、`.zip` 整包归档恢复与桌面端打磨，交付 v0.1。

- [x] **Step 4.1a `[Core]`**：实现 `SearchService`（**Token 级混合检索**：`>=3` 字符 Token 双引号转义走 FTS5 trigram `MATCH`，`<3` 字符 Token 转义 `%/_/\` 后同表 `LIKE ... ESCAPE '\'` 交集过滤 + 标题权重排序 + 全量 FTS 索引重建）及边界单元测试（覆盖 `"锁"`、`"Go"`、`"Go 内存"`、`"Rust 锁"`、`"100%"`、`error: "foo"`）。
- [x] **Step 4.1b**：暴露 Search Commands、刷新 `src/bindings.ts`，并实现前端 `Cmd/Ctrl + K` 全局命令面板（跨 5 类实体分组高亮检索、回车精准定位目标项目 Tab 并呼出对应抽屉、快捷动作命令）。
- [x] **Step 4.2a `[Core]`**：实现 `exporter/markdown.rs`（完整项目档案 MD 渲染器 + 简历 STAR 素材渲染器 + 文档内引用 `assets/` 相对路径提取器）及快照单元测试。
- [x] **Step 4.2b `[Core]`**：实现 `exporter/archive.rs` 与导出/备份 Commands（单项目 MD 或连同引用图片导出目录、全量 `atlas.db + assets/` 的 `.zip` 归档打包与安全导入恢复、可读全量 JSON 导出）。
- [x] **Step 4.2c**：实现项目工作台「导出弹窗」（完整档案 / 简历 STAR 模式切换、实时 Markdown 预览、一键复制剪贴板、调用原生弹窗保存文件/目录）。
- [x] **Step 4.3a**：实现「数据备份与设置」页（数据目录打开、`daily` / `pre-migration` 分级快照列表与**一键安全恢复**、`.zip` 全量归档导入导出、全量 JSON 导出、一键重建 FTS 索引、一键清理孤儿图片、明暗主题切换）。
- [ ] **Step 4.4a**：补齐全局键盘快捷键（`Cmd/Ctrl + \`、`Cmd/Ctrl + N`、`Esc`）、生产构建（`pnpm tauri build`）验证与真实项目数据 Dogfooding 全链路验收。（代码、快捷键与 debug 桌面包已就绪；真实项目数据人工 Dogfooding 与发布安装包待用户验收）

---

## 3. 关键技术风险与工程预案

| 风险项 | 触发场景 | 已固化的工程预案 |
| :--- | :--- | :--- |
| **中英短词与组合词检索漏召回** | 用户搜 `"锁"`、`"Go"` 或含短词的多词组合 `"Go 内存"`、`"Rust 锁"`，或输入含 `"` / `%` / `_` 的报错栈。 | `SearchService` 按空白符拆 Token 逐词路由：`>=3` 字符走双引号安全转义 FTS5 `MATCH`，`<3` 字符走同表 `search_fts` 转义 `LIKE ... ESCAPE '\'`，多词交集过滤，零漏召回、零语法异常。 |
| **富文本双格式漂移与外部不可写** | 若同时存私有 JSON 与 MD，前端序列化差异或未来外部 MCP 写入会导致两侧不一致。 | 采用 **Tiptap v3 + 官方 `@tiptap/markdown`**，数据库仅以纯净 GFM Markdown（`*_md`）为唯一权威真源（SSOT）。 |
| **本地图片绝对 URL 污染数据库或 CSP 裂图** | `convertFileSrc` 生成的 `http://asset.localhost/...` 被存进 MD，或 Windows/macOS CSP 拦截协议。 | 自定义 Tiptap `Image` NodeView 使模型层 `attrs.src` 始终保持 `assets/<hash>.<ext>` 纯相对路径，仅渲染层动态转换；`Cargo.toml` 开 `protocol-asset`，`tauri.conf.json` 严格配置 CSP `img-src` 与 `$APPDATA/assets/**` scope。 |
| **高频自动保存锁冲突或强退关窗丢字** | 500ms 自动保存与搜索/热备并发撞锁，或用户改完立刻按 `Alt+F4` / `Cmd+Q` 强关窗口。 | `r2d2_sqlite` 连接统一设置 `busy_timeout = 5000ms` + `WAL` + `synchronous = NORMAL`；前端除切换/卸载 flush 外，顶层拦截 Tauri `onCloseRequested` 等待脏数据全部落盘后再销毁窗口。 |
| **WAL 模式下裸覆盖主库导致数据库损坏** | 用户手动拷贝备份 `.db` 覆盖 `atlas.db`，残留旧 `-wal/-shm` 导致页校验崩溃。 | 严禁裸覆盖验收；内置后端安全恢复命令（关闭连接池 → 清理 `-wal/-shm` → 原子替换 → 重连），并提供含 `assets/` 的 `.zip` 整包归档导入导出。 |

---

## 4. v0.1 验收标准（Definition of Done）

1. **真实自用验证（Dogfooding）**：完整录入至少 2 个真实历史项目（含技术栈及别名合并测试、≥5 条渐进式踩坑、≥2 条 MADR、≥2 张由踩坑一键提炼并润色的 STAR 卡片及粘贴截图），全流程零报错、零卡顿，编辑后立即关闭窗口重启零丢字。
2. **混合检索召回验证**：全局踩坑库多维组合筛选准确；`Cmd/Ctrl + K` 分别测试 1–2 字中文（`"锁"`）、英文缩写（`"Go"`）、短词组合（`"Go 内存"`、`"Rust 锁"`）、技术栈别名及含特殊符号的报错日志片段，均在 `< 50ms` 内精准命中并直达目标抽屉。
3. **导出质量验证**：导出的「完整档案 MD（含图片目录）」在外部 Markdown 阅读器中排版完整、相对路径图片正常显示；导出的「简历 STAR 素材」结构干净可直接用于简历撰写。
4. **数据安全与恢复验证**：`$APPDATA/backups/` 下正确按配额生成 `daily` 与按需 `pre-migration` 快照；在新增/删改数据后，通过设置页执行**「从快照一键安全恢复」**及**「从 `.zip` 归档恢复」**，数据库与本地截图均 100% 完整还原且无任何 WAL 损坏告警。
5. **工程质量门禁全绿**：`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`（含 `export_bindings` 校验）、`pnpm typecheck`、`pnpm lint` 全部零警告通过。
