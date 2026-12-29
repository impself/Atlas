# Atlas 开发演进日志（DEVLOG）

本文件作为 Atlas 唯一的轻量增量开发演进日志，按原子步骤记录关键架构决策、落地里程碑与风险验证结论，避免在 `docs/` 下生成大量碎片化过程文件。

---

## 2026-12-25 — Step 0.1 & Step 0.2：第一性原理文档审计、开源对标与基线对齐

- **完成事项**：
  1. 对初始文档完成第一性原理审计，并拆解 GitHub 6 套标杆开源项目（`mountain-loop/yaak`、`codexu/note-gen`、`TriliumNext/Notes`、`specta-rs/tauri-specta`、`ueberdosis/tiptap` v3 / `outline`、`thomvaill/log4brains` / `jquiaios/worklog` / `godart-corentin/Devjournal`）源码。
  2. 归位 `docs/PRD.md` 与 `docs/PLAN.md`，清理根目录重复旧文件及空 `Makefile`，消除了 `AGENTS.md` 内部 Git 规则冲突与 `PLAN.md` 列表粘连损坏。
- **关键架构拍板沉淀**：
  - **单一真源（SSOT）**：升级采用 **Tiptap v3 + 官方 `@tiptap/markdown`**，全库富文本统一以干净的 GFM Markdown（`*_md`）为唯一持久化真源，砍掉冗余 `*_json` 列；自定义 `Image` NodeView 使模型层仅存 `assets/<hash>.<ext>` 相对路径。
  - **检索零漏召回**：将 `SearchIndexer` 前置到 Milestone 1 底座以保障单事务 FTS 同步；`SearchService` 升级为 **Token 级混合检索**（`>=3` 字符走 FTS5 `trigram`，`<3` 字符同表转义 `LIKE` 交集过滤），修复 `"Go 内存"`、`"Rust 锁"` 等短词组合漏召回缺陷。
  - **数据安全闭环**：`r2d2_sqlite` 统一注入 `busy_timeout=5000ms` + `WAL` + `synchronous=NORMAL` + `foreign_keys=ON`；实施 `daily`（14 份）与按需 `pre-migration`（5 份）分槽热备，提供自动清理 `-wal/-shm` 的内置安全恢复与含 `assets/` 的 `.zip` 全量归档；增加 Tauri `onCloseRequested` 关窗脏数据强制 flush。
  - **领域模型增强**：踩坑库支持低摩擦渐进式补全与一键提炼 STAR 草稿；ADR 补齐 `alternatives_md` 与 `superseded_by_id`；技能词典移除单父 `parent_id`（交由 `entity_links` 支撑多父 DAG）并引入 `aliases_json` 防复发合并。

---

## 2026-12-26 — Step 1.1a：Tauri v2 + React 19 + Tailwind v4 基础脚手架与门禁落地

- **完成事项**：
  1. 初始化前端 React 19 + TypeScript (`strict` + `noUncheckedIndexedAccess`) + Vite 6 + Tailwind CSS v4 (`@tailwindcss/vite`) + ESLint 9 Flat Config（启用 `no-explicit-any: error`）。
  2. 初始化 `src-tauri/` 最小 Tauri v2 桌面骨架（零 `.unwrap()` / `.expect()` 生产入口、默认严格 CSP、`capabilities/default.json` 最小权限与标准桌面图标），并在 `package.json` 落地跨平台 `pnpm verify` 全链路门禁。
- **环境适配与防坑沉淀**：
  - **Cargo MSRV 感知解析**：本机工具链为 `rustc 1.96.1`（`x86_64-pc-windows-gnu`），在 `src-tauri/Cargo.toml` 启用 `edition = "2024"` + `rust-version = "1.96"` 激活 Cargo `resolver = "3"`，自动规避上游传递依赖（如 `cargo-platform@0.3.5`）的 `rustc 1.97` 漂移。
  - **Windows MinGW PE 导出表上限**：桌面端 `[lib]` `crate-type` 严格设为 `["rlib"]`，剔除移动端专用的 `cdylib` / `staticlib`，消除 MinGW `ld.exe` 构建 `.dll` 时导出符号超 65,535 序号上限的链接失败。

---

## 2026-12-26 — Step 1.1b：锁定依赖、安全边界基线与 shadcn/ui 配置

- **完成事项**：
  1. `src-tauri/Cargo.toml` 写入全部锁定的 Rust 依赖（纯依赖声明，零业务代码）；`Cargo.lock` 由 378 纯新增至 463 个包，已有版本未变。
  2. 安全边界基线：`tauri.conf.json` 启用 `assetProtocol`（scope 锁死 `$APPDATA/assets/**`）并在 CSP `img-src` 放行 `asset:` 与 `http://asset.localhost`；`capabilities/default.json` 落地最小权限（`dialog:allow-open` / `dialog:allow-save`、`opener:allow-open-url` + `opener:allow-default-urls`）；`lib.rs` 注册 dialog / opener 插件。
  3. 前端依赖全部落地（Tiptap 全家精确锁定 `3.35.3`）；`shadcn init`（CLI 4.24.1）以 `radix` 底层库 + `vega` 预设生成 `components.json`、`src/lib/utils.ts` 并改写 `src/index.css`。
- **关键决策与防坑沉淀**：
  - **specta 配套版本**：`tauri-specta 2.0.0-rc.30` 仍为预发布版，清单硬性要求 `specta =2.0.0-rc.29` 与 `specta-typescript 0.0.16`，三者一律用 `=` 精确锁定；其 `Uuid` / `DateTime` 导出特性的真实名称为 `uuid1` / `chrono04`（不是口语所写的 `uuid` / `chrono`）。
  - **rusqlite 版本对齐**：`rusqlite` 最新为 0.44，但 `r2d2_sqlite 0.38` 与 `rusqlite_migration 2.9` 均依赖 0.43，故锁 `0.43`，全图仅一份 rusqlite / libsqlite3-sys。
  - **MSRV 实测**：动手前用隔离空 crate 验证整套依赖在 `rustc 1.96.1 / x86_64-pc-windows-gnu` 可解析可编译（Cargo resolver 3 自动将 `cargo-platform` 压到 0.3.3 以避开 1.97 漂移），内置 SQLite 由 MinGW gcc 15.2 编译通过。
  - **最小化构建面**：`zip 9` 关闭默认特性仅开 `deflate`（避开 zstd / bzip2 / lzma / xz / aes）；`sha2` 对齐 `tauri-codegen` 所用的 0.11，全图仅一份。
  - **tauri-plugin-fs 暂不引入**：它已被 `tauri-plugin-dialog` 间接编译进图，但 PRD 的文件读写全部走 Rust 命令，声明并授权只会扩大前端权限面；出现前端直读文件的需求时再补。
  - **shadcn 4.x 选型**：底层库在 Radix / Base UI / React Aria 中选 **Radix**（资料最全、行为可预期；Base UI 为官方新推荐的默认项）；预设 `vega`（Lucide + Inter，贴近 PRD 参考的 Linear / Raycast）；基础样式来自 `shadcn/tailwind.css`，字体经 `@fontsource-variable/inter` 本地打包，无任何外链，兼容严格 CSP。
- **流程调整**：AGENTS.md 3.1 的 Diff Budget 由硬性熔断改为「尽量满足、不阻碍进度」，本步据此将原计划的 4 个子步骤合并为一步交付（纯依赖与配置、零业务逻辑）。
- **验证**：`pnpm verify` 全绿（`tsc --noEmit`、`eslint .`、`vite build`、`cargo fmt --check`、`clippy --all-targets -D warnings`、`cargo test` 1 passed）；`tauri dev` 启动冒烟通过——进程稳定运行、日志零 error / warn，WebView2 成功向开发服务器拉取页面与资源，且运行时权限解析成功（若插件未注册或权限标识符有误，`Builder::build()` 会直接返回错误并退出进程）。
- **遗留提醒**：`src-tauri/icons/` 尚未纳入版本库，而 `tauri.conf.json` 引用了其中的图标，换机器克隆后编译会失败，需补 `git add`。
- **伴学沉淀**：本步的教学内容已整理至 [LEARNING.md](./LEARNING.md) §1（依赖与构建）、§2（Rust 语言机制）、§3（Tauri 安全模型）、§4（工程方法）。

---

## 2026-12-26 — Step 1.2a：基础表迁移 001 与迁移加载器

- **完成事项**：
  1. `db/migrations/001_core_tables.sql`：`projects`、`skills`、`project_skills`、`entity_links` 四张表与 4 个索引（列表筛选 2 个、关联反查 1 个、实体反向 1 个）。
  2. `db/migrations.rs`：`all()` 作为全部迁移的单一入口（`include_str!` 编译期嵌入 SQL）；`lib.rs` 以 `pub mod db;` 挂载模块树。
  3. 8 个单测：版本号与幂等、表与索引清单、`projects` 列契约、级联删除、外键开关、唯一约束与 JSON 校验、时间戳格式、迁移列表合法性。
- **表结构取舍**（迁移不可变，难改的约束一次定清）：
  - 时间戳列带数据库默认值 `strftime('%Y-%m-%dT%H:%M:%fZ', 'now')`，产出 UTC RFC3339；`updated_at` 由 Rust 写操作显式更新，不加触发器（日后可用新迁移补，成本低）。
  - 枚举类字段（status / kind / category / proficiency）不加 `CHECK`：修改需重建整表，Rust 枚举已在类型层拦截非法值。
  - 仅 `aliases_json` 加 `CHECK (json_valid(...))`：此类约束事后补要重建表。
  - 未使用 `STRICT` 表：旧版 SQLite 工具会直接打不开含 `STRICT` 表的数据库。
- **被测试推翻的假设**：原以为「SQLite 默认不启用外键」，测试却显示未显式开启外键的内存库同样拒绝了脏数据。查 `libsqlite3-sys 0.40.0/build.rs:171` 确认内置编译选项 `SQLITE_DEFAULT_FOREIGN_KEYS=1`。处理：外键默认已开，但连接池 `with_init` 仍按 AGENTS.md 显式设置 `foreign_keys = ON`，不依赖编译期默认；测试改为直接切换开关验证机制本身。同一脚本第 177 行确认 `SQLITE_ENABLE_FTS5` 已启用，Step 1.2b 的 trigram 全文索引可直接使用。
- **验证**：`pnpm check:rust` 全绿（`cargo fmt --check`、`clippy --all-targets -D warnings`、`cargo test` 9 passed）。
- **伴学沉淀**：见 [LEARNING.md](./LEARNING.md) §2.5–2.8（模块树、`include_str!`、`#[cfg(test)]`、`matches!`）、§4.4（让测试推翻假设）、§5（SQLite 与 rusqlite）。

---

## 2026-12-26 — Step 1.2b：资产表迁移 002 与全文索引表

- **完成事项**：
  1. `db/migrations/002_assets_and_fts.sql`：`pitfalls`（可空 `project_id`）、`pitfall_skills`、`decisions`（自引用 `superseded_by_id`）、`harvests` 四张资产表与 5 个索引；`search_fts` 为 FTS5 trigram 虚拟表（`entity_type` / `entity_id` / `project_id` 三列 `UNINDEXED`，`title` / `body` 可检索）。
  2. 迁移列表登记 002；版本常量 `LATEST` 更新为 2，「001 清单」测试改为 `to_version(1)`，使清单断言不受后续迁移影响。
  3. 新增 7 个单测：项目删除级联、踩坑与技能双向级联、替代决策被删仅置空链接、仅踩坑可无项目、trigram MATCH 行为、短词 LIKE + ESCAPE、002 表清单。
- **外键行为取舍**（事后不可改，只能重建表）：删除项目级联删除其全部踩坑 / 决策 / 收获（项目是资产的容器）；`superseded_by_id` 为 `ON DELETE SET NULL`，替代者被删时旧决策保留。
- **全文检索实测结论**（Step 4.1a 的 `SearchService` 直接依赖）：
  - trigram `MATCH '"内存泄"'`、`'"RUST"'`、`'"100%"'` 均命中，ASCII 不区分大小写；
  - 不足 3 个字符的 `MATCH` 返回空集而非报错，短词必须走 `LIKE '%..%' ESCAPE '\'`；
  - `%`、`_` 在 LIKE 中是通配符，按字面匹配必须转义。
- **Review 要点**：002 的列集合与各外键的 `ON DELETE` 行为；`search_fts` 是虚拟表，无法后续加列。
- **验证**：`pnpm check:rust` 全绿（`cargo test` 16 passed）。
- **伴学沉淀**：见 [LEARNING.md](./LEARNING.md) §5.6（全文索引：FTS5 与 trigram 分词）。

---

## 2026-12-26 — Step 1.2c：连接池管理器与每连接 PRAGMA

- **完成事项**：
  1. `db/mod.rs` 新增 `Db`：`open(data_dir)` 创建目录、打开 `atlas.db`、以 `r2d2_sqlite` 的 `with_init` 钩子给每个连接注入 `busy_timeout=5000` / `journal_mode=WAL` / `synchronous=NORMAL` / `foreign_keys=ON`，并迁移到最新版本。
  2. 新增数据库层错误 `DbError`（thiserror 枚举，变体 Io / Sqlite / Pool / Migration）。
  3. 4 个单测：目录与文件创建、全新库迁移到最新版本、每个池连接的 4 项 PRAGMA 实测值、`Db: Send + Sync` 并可跨线程使用。
- **分层决定**：PLAN 把 `AppError` 排在 1.4a，而连接池现在就需要结构化错误，因此先定义 `DbError`，到 1.4a 用 `#[from]` 归并进 `AppError`，不引入 `Box<dyn Error>` 之类的临时类型。
- **实现细节**：PRAGMA 用 `conn.pragma_update` 逐条设置而非 `execute_batch`，避免批量执行遇到返回结果行的 PRAGMA 时的行为差异；`Db` 未挂入 Tauri State，留到 1.4c 暴露 Command 时处理。
- **Review 要点**：`init_connection` 的四条 PRAGMA 与 AGENTS.md 4.1 逐项对应；`foreign_keys` 必须在 `with_init` 这个最早时机设置。
- **验证**：`pnpm check:rust` 全绿（`cargo test` 20 passed）。
- **伴学沉淀**：见 [LEARNING.md](./LEARNING.md) §2.9（`Send` / `Sync`）、§2.10（thiserror）、§5.7（连接池与四个 PRAGMA）。

---

## 2026-12-26 — Step 1.3a：分级热备与安全恢复

- **完成事项**：
  1. `db/backup.rs`：`Backups` 提供 `daily`（文件名精确到日，当日已存在则跳过）、`pre_migration`（精确到秒）、`list`（新的在前）、`prune`、`restore`；快照经 SQLite 在线备份接口（`rusqlite::backup`）生成。
  2. `Db::open` 启动编排：打开连接池 → 库内已有旧版结构且 `pending_migrations > 0` 时做迁移前强备 → 迁移到最新 → 当日热备。
  3. 新增 `DbError::CorruptSnapshot`、`Db::backups()`、`Db::startup_warnings()`。
  4. 5 个单测：全新库启动只产生 daily、两槽位配额 14 / 5 与新旧排序、强备仅在旧库待升级时产生且重启不重复、恢复覆盖主库并清理 `-wal` / `-shm`、损坏快照被拒绝且主库原样保留。
- **错误处理策略**：迁移前强备失败则不迁移、返回错误（没有安全网不动用户数据）；当日热备失败不阻止使用，记入 `startup_warnings()` 供设置页展示，不静默吞错。
- **恢复流程**（AGENTS.md 4.1）：校验快照 `PRAGMA integrity_check` → 拷贝到同目录 `.restoring` 临时文件 → 删除残留 `-wal` / `-shm` → 同目录 `rename` 原子覆盖。调用方须先关闭连接池；主库仍被占用时 Windows 上的改名会失败，旧文件不受损。
- **Review 要点**：`restore` 的步骤顺序；校验快照时用读写方式打开（只读打开缺少 `-shm` 的 WAL 库行为不确定，故未用只读标志）。
- **验证**：`pnpm check:rust` 全绿（`cargo test` 25 passed）。
- **伴学沉淀**：见 [LEARNING.md](./LEARNING.md) §2.11（RAII 与 Drop）、§4.5（失败策略分级）、§5.8（热备与安全恢复）。

---

## 2026-12-26 — Step 1.4a：领域错误、事件总线与全文索引器

- **完成事项**：
  1. `domain/error.rs`：`AppError` 为 `#[serde(tag = "code", content = "message")]` 的判别标签枚举（validation / not_found / conflict / db / internal），同时派生 `Serialize` 与 `specta::Type`；手写 `From<DbError>` 与 `From<rusqlite::Error>`，让 `?` 自动归并底层错误。
  2. `domain/event.rs`：`DomainEvent`（ProjectCreated / Updated / Deleted）与进程内 `EventBus`；派发前先复制订阅者列表，不持锁执行订阅者，支持订阅者内部重入发布。
  3. `services/search_indexer.rs`：`EntityType`、`SearchDoc` 与无状态的 `SearchIndexer::upsert` / `delete`，二者都接收 `&Transaction`。
  4. 10 个单测：错误 JSON 形态与 `code` 标签、底层错误自动转换、`AppError` 可被 specta 导出（编译期断言）、事件总线多订阅者 / 空订阅 / 重入、索引替换与精确删除、索引随调用方事务回滚。
- **范围决定**：PRD 所说的"归一化"在 v0.1 仅依赖 trigram 自身的大小写折叠，不额外剥离 Markdown 语法——链接地址可被检索反而有用，剥离会丢信息。
- **为 1.4c 留下的结论**：tauri-specta rc.30 默认 `ErrorHandlingMode::Throw`，失败的调用直接 reject 且 TS 类型里看不到错误类型；要让前端按 `code` 穷举处理，应改用 `ErrorHandlingMode::Result`（结果变为 `{ status: "ok"; data } | { status: "error"; error }`）。
- **Review 要点**：`AppError` 的 serde 标签写法；`EventBus::publish` 的"先复制再调用"；`SearchIndexer` 不持有连接、只借用事务。
- **验证**：`pnpm check:rust` 全绿（`cargo test` 35 passed）。
- **伴学沉淀**：见 [LEARNING.md](./LEARNING.md) §2.12（生命周期）、§2.13（serde 标签枚举）、§2.14（互斥锁与重入）、§5.9（索引与事务同生共死）、§6.1（分层与依赖方向）。

---

## 2026-12-26 — Step 1.4b：项目领域模型与最小 ProjectService

- **完成事项**：
  1. `domain/project.rs`：`Project` 读写模型、`ProjectStatus` / `ProjectKind`（`as_str` 与 `from_db` 双向映射，未知值返回 `None`）、`CreateProjectInput`（仅名称必填）；`domain::now_utc_rfc3339()` 作为时间戳的唯一出口。
  2. `services/project_service.rs`：`ProjectService::create` / `list`。`create` 在单个事务内写 `projects` 行并调用 `SearchIndexer::upsert`，提交后才派发 `ProjectCreated`；`list` 置顶优先、其余按 `updated_at` 倒序。
  3. 6 个单测：枚举与数据库字符串往返、未知值被拒绝、创建后落库 / 入索引 / 派发事件、空名称被拒且不留痕、置顶排序、索引写入失败时业务行随事务回滚。
- **实现取舍**：行映射按列名而非下标读取；数据库里出现枚举不认识的值时报 `FromSqlConversionFailure` 而不是猜默认值；ID 用 `Uuid::now_v7()`。
- **过程中遇到的两个非代码问题**：
  - 一次瞬时构建错误 `E0462 found staticlib windows`，完整重跑后消失且不再复现；推测是 Windows 实时扫描占用 115 MB 的 `windows` rlib，导致 rustc 短暂读不到元数据。若复发，先 `cargo clean -p atlas`。
  - 一个测试的清理阶段因只读连接未关闭而删不掉临时目录，已补 `drop(reader)`。
- **Review 要点**：`create` 的事务边界与"提交后才派发事件"的顺序；`row_to_project` 的列名映射。
- **验证**：`pnpm check:rust` 全绿（`cargo test` 41 passed）。
- **伴学沉淀**：见 [LEARNING.md](./LEARNING.md) §2.15（`Option` 的安全拆包）、§5.10（行映射与未知枚举值）、§6.2（Service 写操作三段式）。

---

## 2026-12-26 — Step 1.4c：tauri-specta 集成、Project Commands 与首版 bindings.ts

- **完成事项**：
  1. `lib.rs`：`AppState::init` 打开数据库并组装 service；`ipc_builder()` 是强类型 IPC 的唯一配置入口（运行时与导出测试共用）；`setup` 钩子里取应用数据目录并 `manage` 状态；`#[test] fn export_bindings()` 生成 `src/bindings.ts`。
  2. `commands/project.rs`：`create_project` / `list_projects`，各自只取 `State` 并转调 service，不含 SQL。
  3. `src/bindings.ts` 首版：`commands.createProject` / `commands.listProjects`；`AppError` 导出为五个 `{ code; message }` 的可判别联合，Rust 侧文档注释一并带入。
- **决定**：
  - **`ErrorHandlingMode::Result`**：调用返回 `{ status: "ok"; data } | { status: "error"; error }`，错误类型出现在 TS 里，前端才能按 `code` 穷举处理；默认的 `Throw` 模式下错误类型不可见。
  - **`disable_serde_phases()`**：领域类型没有分阶段的 serde 属性，关闭后不再生成 `_Serialize` / `_Deserialize` 双别名。
  - **`dangerously_cast_bigints_to_number()`**：AGENTS.md 4.3 所写的 `BigIntExportBehavior::Number` 在锁定版本中已不存在，此为等价 API。上游标注不推荐（超过 2^53 的整数丢精度），故约定传输类型避免 `i64` / `u64`；已同步更正 AGENTS.md 与 PLAN 的措辞。
  - **不手写 `From<AppError> for InvokeError`**：Tauri 已为所有 `Serialize` 类型提供通用转换，手写会触发 E0119 冲突。
- **运行时注意**：生成的 `typedError` 会把 `Error` 实例（框架级失败：权限被拒、参数类型错误）原样抛出，只有领域错误才包成 `{ status: "error" }`，前端封装需同时处理两种。
- **环境问题与根因**：先后出现 `E0786` / `E0462` / `E0460` 等元数据错误，每次涉及的 crate 不同，一度怀疑杀毒软件占用文件；最终由 `memory allocation of 2097152 bytes failed` 定位为**内存不足**——物理内存 15.7 GB 仅剩 0.6 GB，提交余量 1.4 GB，并行编译两个可执行目标时 rustc 分配失败。缓解：门禁命令加 `CARGO_BUILD_JOBS=1`（未改项目文件）。建议把并行度固化到项目配置，或在跑门禁前释放内存。
- **Review 要点**：`ipc_builder()` 的三个配置项；`commands/` 内没有 SQL 与业务规则；`setup` 中的初始化顺序。
- **验证**：`CARGO_BUILD_JOBS=1 pnpm check:rust` 全绿（42 passed，含 `export_bindings`）；`pnpm typecheck`、`pnpm lint` 通过。
- **伴学沉淀**：见 [LEARNING.md](./LEARNING.md) §2.17（`State<'_, T>`）、§3.4（强类型 IPC 与 bindings.ts）、§4.6（排查环境问题）、§6.3（commands 层）。

---

## 2026-12-26 — 接手审查与后端重构（Step 1.5r-a）：备份恢复防误建空库与卫生清理

- **完成事项**：
  1. `db/backup.rs`：新增 `open_existing`（校验 `is_file()` 并使用不含 `SQLITE_OPEN_CREATE` 的 `OpenFlags` 打开），同时用于 `verify_integrity` 与 `snapshot` 源库，修复误传不存在快照路径时 SQLite 自动建空库并通过 `integrity_check` 覆盖主库的隐患；提取 `append_suffix` 复用路径后缀拼接（消除 `with_extension("db.restoring")` 假设与重复代码）；`restore` 失败时尽力清理 `.restoring` 临时文件并更正误导性注释；补回归单测。
  2. `db/mod.rs`：清理 `DbError` 上已过期的“Step 1.4a 后归并”注释。
  3. `lib.rs`：移除脚手架残留占位测试 `smoke_check`。
- **遗留待办（留待下一原子步或人工拍板）**：
  - 前端原子修复与文档收口（已于 Step 1.5r-b 完成）。
- **伴学沉淀**：见 [LEARNING.md](./LEARNING.md) §5.8（`Connection::open` 默认带 `SQLITE_OPEN_CREATE` 的隐患）。

---

## 2026-12-26 — Step 1.5a & Step 1.5r-b：工作台外壳归档、审查问题清零与 M1 收口

- **Step 1.5a 归档**（补齐 `PLAN.md` 勾选与演进记录）：三段式工作台外壳（`src/app/layout.tsx` / `router.tsx` / `query-client.ts` / `close-guard.ts`）、`src/lib/ipc.ts` 与 `query-keys.ts`、`src/stores/ui.ts` 与 `dirty.ts`、`src/features/projects/` 最小读写冒烟及 `shadcn/ui` 基础组件（`badge` / `button` / `input`）。
- **Step 1.5r-b 修复事项**：
  1. `index.html` 与 `src/index.css`：移除 `<body>` 硬编码 `bg-neutral-950 text-neutral-100`，交由 `@layer base` 的主题变量统一控制明暗底色；统一 `src/index.css` 缩进为 2 空格并补尾换行。
  2. `src/app/close-guard.ts` 与 `src/stores/dirty.ts`：关窗 flush 改用 `try/finally` 将 `flushing` 锁覆盖至错误弹窗结束并支持有上限（5 轮）复查保存期间新增/更新的脏条目；`flushAllDirty` 支持接收快照条目切片；统一复用 `toIpcError`。
  3. `src/features/projects/project-list-page.tsx`：合并 `import type` 并复用 `toIpcError`（移除本地重复 `describeError`）。
  4. `src/app/layout.tsx`、`src/app/router.tsx`、`src-tauri/src/commands/project.rs`：侧栏提示改为跨平台 `Cmd/Ctrl + \`；补路由通配符 `*` 重定向至 `/projects`；合并 `project::` 导入。
  5. `src-tauri/src/db/backup.rs`：`snapshot()` 改写同目录 `.tmp`、显式 `drop` 句柄后再原子 `rename`，杜绝中断产生半成品快照让 `daily` 永久跳过。
  6. 工具链与文档：新增 `.editorconfig`（零新增依赖）；`package.json` 的 `verify` 去除重复的 `tsc --noEmit`；更新 `AGENTS.md` 目录树补齐 `src/app/` 与 `src/lib/`；校准 `LEARNING.md` 陈旧行号并补充原子快照说明；修正本文件“置项”错别字。
- **工程取舍**：未向仓库写入 `src-tauri/.cargo/config.toml` 的 `jobs = 1`（避免拖慢高内存机器与 CI，低内存机器继续用 `CARGO_BUILD_JOBS=1` 环境变量）；前端采用零依赖 `.editorconfig` 而非新增 Prettier。
- **M1 收口提交**：`src-tauri/icons/` 与 Milestone 1 全部代码一并纳入版本库并推送远端。

---

## 2026-12-26 — Milestone 2 / 3 / 4 全量落地（Atlas v0.1 功能闭环）

- **后端（Rust / Tauri v2）**：
  1. `db/mod.rs`：新增 `DbHandle`（`Arc<RwLock<Option<Db>>>`），日常读写持读锁借出池化连接，进程内安全恢复持写锁彻底排空并关闭连接池后再清理 `-wal/-shm`、原子替换 `.db` 并重连。
  2. `domain/` 与 `services/`：完成 `ProjectService`（详情/更新/删除级联清 FTS 与 `entity_links`/组合筛选/批量计数）、`SkillService`（CRUD、别名查重匹配、`create_and_bind`、实战证据反查、事务化技能合并自动沉淀旧名至别名并迁移 `project_skills`/`pitfall_skills`/`entity_links`）、`AssetService`（魔数校验防 SVG 伪装、SHA-256 去重原子写盘、零依赖 `extract_asset_refs`、孤儿图片扫描清理）、`PitfallService`（渐进式创建、`resolved_at` 自动维护、多维筛选、一键提炼 STAR 草稿）、`DecisionService`（轻量 MADR、禁自引用替代、一键提炼 STAR 草稿）、`HarvestService`（强类型 STAR 四列与通用复盘）、`SearchService`（Token 级混合检索：`>=3` 字符走 FTS5 `trigram` 子查询交集，`<3` 字符转义 `LIKE ... ESCAPE '\'` 过滤，含全量重建）、`BackupService`（快照列表、手工保护快照、进程内 WAL 安全恢复）。
  3. `exporter/`：`markdown.rs`（YAML Frontmatter 完整档案与简历 STAR 渲染器）、`archive.rs`（单文件/含图片目录 MD 导出、在线备份 `.zip` 归档打包、严格防 zip-slip 与炸弹上限的 `.zip` 导入与 `assets/` 原子交换、全量 JSON 导出）。
  4. `commands/` 与 `lib.rs`：暴露全部 9 组共 45 个极薄 Tauri Commands（零 SQL、零业务规则），重新生成全量 `src/bindings.ts`。
- **前端（React 19 / TS strict / Tiptap v3）**：
  1. 基础层：Radix 轻量 UI 原语（`dialog`/`sheet`/`tabs`/`textarea`/`label`/`separator`/`confirm-dialog`）、`useAutoSave`（按 `dirtyKey` 分桶的 `Map` 防抖 + 切实体/卸载/关窗三层 flush）、`RelativeImage` NodeView（模型层锁死 `assets/<hash>.<ext>`，渲染层动态 `convertFileSrc`）、`MarkdownEditor`（`@tiptap/markdown` SSOT + lowlight 高亮 + 表格 + 粘贴截图）、主题切换（浅色/深色/跟随系统，首帧无闪）。
  2. 业务视图：项目列表（网格/列表、筛选、置顶、新建弹窗）、项目工作台（头栏外链/本地目录、技术栈绑定条、4 Tab）、渐进式踩坑抽屉与全局踩坑库、轻量 MADR 卡片与四段抽屉、STAR 收获编辑与一键提炼闭环、技术栈词典（证据反查与合并弹窗）、`Cmd/Ctrl + K` 全局命令面板、Markdown 导出弹窗、数据备份与设置页。
- **关键防坑**：
  - `ProjectService::delete` 显式清理 `search_fts WHERE project_id = ?1` 与 `entity_links`，补足 SQLite 外键级联不会清理 FTS5 虚拟表的缺口。
  - `specta` rc.29 将 Rust `f64` 导出为 `number | null`，前端字节统计与清理结果统一用 `?? 0` 安全处理。
  - 各编辑抽屉采用 `hydratedIdRef` 防止自动保存刷新缓存时重置用户正在输入的草稿，并实现 ESLint `react-hooks/exhaustive-deps` 零警告。
  - `zip 9` 的 `entry.name()` 返回 `Result<Cow<str>, ZipError>`；`rusqlite 0.43` 的 `stmt.column_names()` 直接返回迭代器。
- **遗留说明**：Vite 单包体积约 1.38 MB（含 Tiptap/ProseMirror/lowlight 常见语言），本地桌面应用无网络加载瓶颈，后续按需再拆 chunk；真实项目数据人工 Dogfooding 与正式安装包（`pnpm tauri build`）待用户验收。

## 2026-12-26 — D0：项目管理与个人知识库需求

- [产品需求](./PRD.md) 与 [开发计划](./PLAN.md) 以当前四个项目页签和两种导出为基础，按项目管理与面试准备、独立知识库、项目与知识互联的顺序验收。
- 保留 35 项既有完成记录及待验收的 Step 4.4a。下一项 A0.1 检查自动保存期间关窗、切换记录和重启后的正文。此次只修订文档。

## 2026-12-26 — A0.1：Windows 桌面自动保存验证

- **环境**：在 `e3655f7` 的应用代码上执行 `pnpm tauri build --debug --no-bundle --config '{"identifier":"com.atlas.autosave-a01-e3655f7"}'`，使用独立数据目录。通过 WebView2 输入和切换项目，由 Windows 发送原生关窗请求。执行 `node .atlas-a01.local/verify-close.mjs`，对照实际 SQLite 正文和重启后的编辑器内容。构建与测试执行均返回 0。
- **防抖期间关窗**：开始输入后约 13ms 发出关闭请求，当时显示“待保存”。进程正常退出，数据库和重启后的正文均为 `A01-immediate`。
- **写入期间关窗**：在隔离数据库用临时触发器延长真实写事务，显示“保存中”时请求关窗。发出关闭请求 120ms 后，进程仍在，库中还是上一版本；约 2.4 秒后进程正常退出，数据库和重启界面均显示 `A01-inflight`。本次观测未确认前端关闭处理是否等待了同一个保存任务。
- **切换项目后退出**：连续编辑项目 A，直接通过侧栏切换到项目 B 并连续编辑后关窗。两个项目 ID 保持不变，数据库和重启界面分别保留 `A01-A-last` 与 `A01-B-last`。
- **写入锁补充检查**：持有 SQLite 写入锁时界面提示 `database is locked`；释放写入锁后请求关闭，重启读回 `A01-saving`。写入锁一直存在时的关窗与重试留在 A0.2 验证。
- **审阅位置**：[保存任务](../src/hooks/use-auto-save.ts#L51) 开始写入时从待处理队列取出任务；再次请求写入时，队列为空即可清除登记。现有 [关闭处理](../src/app/close-guard.ts#L48) 无法通过该登记取得正在执行的 Promise。以上桌面场景均保留了正文；下一项 A0.2 处理等待顺序与失败重试。

## 2026-12-26 — A0.2：保存顺序、关窗等待与失败重试

- [自动保存](../src/hooks/use-auto-save.ts) 按记录编号维护正在写入的任务，同一记录的后续操作等待前一次写入结束。写入成功时只清除该次登记；失败时保留尚未保存的最新内容。[关闭窗口](../src/app/close-guard.ts) 在失败时保留窗口，并提示处理原因后再次关闭即可重试。
- **检查命令**：`pnpm typecheck`、`pnpm lint`、`pnpm tauri build --debug --no-bundle --config '{"identifier":"com.atlas.autosave-a02-e3655f7"}'`、`node .atlas-a02.local/verify-close.mjs` 和 `git diff --check` 均返回 0。原始输出保存在 `.atlas-a02.local/run-8.log`。
- **顺序与关窗**：在独立库延长第一笔真实写入，期间继续输入并请求关窗。120ms 后进程仍在，数据库仍是上一版本；两笔事务按 `A02-inflight-first`、`A02-inflight-last` 顺序完成。进程正常退出，重启读回第二笔正文。
- **失败与恢复**：外部连接持有真实 SQLite 写入锁，自动保存与关窗保存均失败。Windows 原生提示显示 `database is locked`，应用仍运行，数据库旧正文保持不变。关闭提示并释放写入锁，再次关窗保存成功，重启读回 `A02-retry`。
- **回归验证**：输入后约 14ms 关闭，重启内容完整；直接切换两个项目并退出，重启后各项目保留自己的末次编辑。

## 2026-12-27 — A0.3：提炼与导出读取最新内容

- 保存登记记录草稿影响的项目。导出先等待当前项目和关联草稿写入，只在预览成功后允许复制、保存文件或导出含图目录。踩坑提炼也会等待目标项目的简介。切换导出模式时仅允许操作该模式生成的预览。
- 隔离的 Windows 桌面验证：A0.2 构建中，项目编辑后立即打开导出，预览缺少新简介和新概览；A0.3 构建中两者均出现在预览。实际剪贴板、原生弹窗保存的 Markdown 文件及含图目录中的 Markdown 均与预览逐字符一致，导出的图片与输入图片逐字节一致。
- 持有 SQLite 写入锁时，预览显示错误，复制与文件导出按钮禁用。释放锁并重新打开弹窗后可读到刚才输入的内容。踩坑和决策均在显示“待保存”时直接提炼，真实数据库中的两个 STAR 草稿以及简历预览均包含最新输入。
- `pnpm lint`、`pnpm tauri build --debug --no-bundle --config '{"identifier":"com.atlas.a03-e3655f7"}'`（含 TypeScript 检查）、`node .atlas-a03.local/verify-export.mjs --baseline` 和 `node .atlas-a03.local/verify-export.mjs` 均返回 0。记录保存在 `.atlas-a03.local/baseline-final.log` 和 `.atlas-a03.local/run-7.log`。

## 2026-12-27 — A0.4：手动快照独立保存

- 手动备份先等待全部编辑写入；失败时不创建快照，并提示原因。新增 `backups/manual/`，独立于每日和迁移前的快照。设置页区分手动快照，三个位置均可恢复。
- Windows 调试版验证：命令面板在 SQLite 写入锁未解除时提示失败，目录没有新增快照。释放锁并重试后，命令面板和设置页分别生成独立快照，实际数据库文件含各自最新简介。从设置恢复第一份快照，主库恢复第一份简介。已有自动快照未变化。
- `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`（59 项通过）、`pnpm lint`、带独立应用标识的 `pnpm tauri build --debug --no-bundle`、`node .atlas-a04.local/verify-backup.mjs` 均通过。Rust 测试覆盖 14/5 配额、六份手动备份及旧快照恢复。原始操作输出见 `.atlas-a04.local/baseline.log` 和 `.atlas-a04.local/run.log`。

## 2026-12-27 — A0.5：快照引用的图片保护

- 扫描和清理共用图片引用检查。检查当前库和所有保留快照，对快照使用只读连接；旧版库只检查已有的表。任何快照读取失败都会在删除图片前返回错误，并提示文件路径。
- 新增真实 SQLite 与 PNG 文件测试。基线将三张图都判定为可清理；修订后仅删除未被引用的一张，手动快照和版本 1 快照引用的两张图均保留。恢复手动快照后正文引用一致，并从应用图片目录读回原始 PNG 字节。
- `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` 通过，`cargo test` 60 项通过。结果见 `.atlas-a05.local/baseline.log` 与 `.atlas-a05.local/cargo-test.log`。本步验证覆盖实际图片保存、快照和恢复服务；剪贴板粘贴的桌面验证仍随 A0.9 执行。

## 2026-12-27 — A0.6：踩坑详情按记录编号读取

- 列表只负责筛选和展示，编辑抽屉通过现有 `get_pitfall` 按编号独立读取。打开或关闭搜索结果时保留当前列表筛选。
- Windows 调试版验证：基线在「已解决」筛选下创建了一条未解决记录，数据库有记录但未打开详情。当前版本在项目内及全局列表均可直接打开新记录；在「未解决」筛选下将记录改为已解决后，列表不再显示该记录，同时仍可在详情继续编辑并保存。全局搜索也成功打开被当前筛选隐藏的独立记录。
- `pnpm lint`、带独立应用标识的 `pnpm tauri build --debug --no-bundle` 和 `node .atlas-a06.local/verify-pitfalls.mjs` 通过；结果见 `.atlas-a06.local/baseline.log`、`.atlas-a06.local/run.log`。

## 2026-12-27 — A0.7：在当前页面新建

- `Ctrl/Cmd + N` 调用当前页面的既有新建入口。在项目概览中转到同一项目的踩坑输入框；打开抽屉或弹窗时保留当前编辑。项目踩坑的新记录仍写入原项目。
- Windows 调试版验证：原版会从项目概览退出到项目列表。新版覆盖项目新建弹窗、项目内和全局踩坑、决策、收获、技术输入焦点，并通过 SQLite 确认新踩坑所属项目。验证了 `Ctrl + \` 折叠与展开、`Ctrl + K` 打开目标记录、`Esc` 关闭并清除详情定位参数。
- `pnpm lint`、带独立应用标识的 `pnpm tauri build --debug --no-bundle` 及快捷键操作通过。证据见 `.atlas-a07.local/baseline.log` 和 `.atlas-a07.local/run.log`。未验证 macOS 实际键盘。

## 2026-12-27 — A0.8：搜索排序与万条记录测量

- SQLite 对所有匹配记录按准确标题、标题命中词数量和各记录更新时间排序，再限制返回数量。页面按各类首条命中的顺序展示分组。基线在 240 条正文匹配记录后漏掉准确标题；修订后准确标题返回，时间更新的同名记录排在前面，重建索引前后结果一致。
- Windows、Intel Core i7-14650HX、调试构建、10,000 条隔离测试记录。后端各 10 次，`Rust 锁`、`锁`、`Rust` 的中位数分别为 53.27、34.35、45.33ms；最大值分别为 67.84、37.39、49.98ms。组合查询在该样本上超过 50ms。正式构建仍需复测。
- 同一规模的 WebView2 从接收输入到首条结果显示，各 5 次，中位数分别为 176.60、155.60、179.50ms，包含输入等待时间。三组查询均显示预期首条记录。
- `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、常规 `cargo test`（61 项通过）、单独执行万条查询测量、`pnpm lint`、桌面调试构建和操作均通过。基线、查询测量及桌面结果见 `.atlas-a08.local/baseline.log`、`.atlas-a08.local/benchmark-final.log` 和 `.atlas-a08.local/desktop-search.log`。

## 2026-12-27 — A0.9：两个真实项目的桌面验收

- 资料来自 Atlas 开发与验证记录，以及本机 Yuanjian 仓库的 `docs/PROGRESS.md`、首次导入验收和 S1 审阅记录。通过实际桌面界面在独立库录入 Atlas、Yuanjian、5 条踩坑、2 条技术选择，并从 Atlas 的两条踩坑提炼 STAR 后补充已核实结果。
- 通过 Windows 剪贴板粘贴真实桌面截图，关系与图片哈希一致。合并技术后用 SQLite 核对旧名进入别名列表、Atlas 技术绑定仍在；全局按项目与已解决状态组合筛选出 3 条记录。两份 Markdown 文件与各自预览一致。
- 用设置页恢复手动快照，随后从该桌面应用调用实际 ZIP 导入命令，恢复两份项目资料及原始图片字节。重启核对 2 个项目、5 条踩坑、2 条决策、2 张 STAR 和编辑器内的截图。原生 ZIP 选档交互未计作通过。
- ZIP 导入前的保护快照保存于手动目录，迁移前目录计数保持不变。全量 Rust 测试覆盖该规则以及数据库和资源恢复。 `pnpm verify`（61 项 Rust 测试通过）及 Windows 调试验收通过，见 `.atlas-a09.local/verify.log` 和 `.atlas-a09.local/final.log`。

## 2026-12-27 — A0.10：Windows 正式构建

- `pnpm verify` 和 `pnpm tauri build` 通过。生成 `src-tauri/target/release/bundle/msi/Atlas_0.1.0_x64_en-US.msi`（9.70 MiB）和 `src-tauri/target/release/bundle/nsis/Atlas_0.1.0_x64-setup.exe`（6.78 MiB），文件摘要见 `.atlas-a10.local/installer-sha256.log`。本次未安装或发布。
- 同一份代码以独立应用标识构建正式可执行文件，验证 Windows 启动、10,000 条记录检索和正常退出。采用独立数据目录，未写入现有工作数据库。
- 正式 Rust 构建万条记录测量：`Rust 锁` 后端中位数 17.47ms、最大值 20.61ms；`锁` 13.78ms、19.03ms；`Rust` 16.78ms、20.20ms。从输入到界面结果的三个中位数为 131.10、119.90、122.40ms，包含输入等待时间。原始记录见 `.atlas-a10.local/release-build.log`、`.atlas-a10.local/benchmark-release.log` 和 `.atlas-a10.local/release-smoke.log`。

## 2026-12-27 — A1.1：项目面试资料的数据库字段

- 新增迁移 `003_project_profile.sql`，为四项可选资料添加带空文本默认值的 Markdown 字段。保留迁移 001 和 002。
- 测试先运行到版本 2，再保存项目、概览、技术及角色备注，最后升级到版本 3；验证原数据及关联保持不变，新字段均为空。格式检查与 Clippy 通过；`cargo test` 62 项通过。原始记录见 `.atlas-a11.local/cargo-test.log`。

## 2026-12-28 — 阶段 A 完成（A1.2b–A6.6，除 A2.5 Mermaid 依赖待确认）

- **迁移（`004`–`007`）**：`projects.architecture_md`、`pitfalls.(investigation_md, verification_md, is_interview_focus)`、`harvests.(evidence_md, resume_line, is_interview_focus)`、`interview_questions` 表与索引；升级测试覆盖 v3→v7 数据保留与项目删除级联清理面试题。
- **后端与导出**：扩展 `ProjectService` / `PitfallService` / `DecisionService` / `HarvestService`，新增 `InterviewService` 与 `commands/interview.rs`；踩坑/决策提炼在同一事务内写入 `entity_links(relation_type = 'derived_from')`，`star_result_md` 留空由用户依据证据填写，删除来源后自动隐藏失效入口；`SearchService` 与 `SearchIndexer` 接入 `interview_question`；`asset_service` 兼容扫描 v1–v7 各版本新增 Markdown 列；`exporter/markdown.rs` 增加 `ExportMode::Interview`（严格按 PRD A6 顺序过滤重点条目与当前项目题目），`archive.rs` JSON/ZIP 完整覆盖面试题与来源关系。
- **前端**：概览新增职责/30 秒/3 分钟/简历描述编辑与独立复制；`decisions` 页签更名为「技术方案与架构」并在上方挂载 `architecture_md`；踩坑详情重排五段正文并支持面试重点切换与筛选；`harvests` 更名为「项目亮点」支持证据、单条简历描述复制、重点标记与来源回跳；新增第五个页签「面试准备」（聚合材料 + 题库筛选 CRUD + 固定顺序本轮复习）；全局搜索支持面试题直达；导出弹窗新增「面试材料」。
- **验证**：`pnpm verify` 全绿（`eslint` 0 错误 0 警告、`tsc --noEmit`、`vite build`、`cargo fmt --check`、`clippy -D warnings`、`cargo test` 65 passed / 1 ignored）；`A2.5` Mermaid 预览因需新增第三方依赖 `mermaid` 按规范留待人工确认后单独安装。

## 2026-12-28 — 阶段 B 完成（B1–B4：独立个人知识库）

- **迁移（`008`–`010`）**：新增 `kb_folders`（`ON DELETE RESTRICT` 防删非空目录）、`kb_notes`（根目录 `folder_id` 可空，独立 `last_accessed_at` 与 `updated_at`）、`kb_note_skills`（联合主键防重复绑定）；升级测试验证 v7→v10 数据保留、重复关联拦截、非空目录拒删及删除项目不影响独立笔记。
- **后端**：新增 `domain/kb.rs`、`services/kb_service.rs` 与 14 个 `commands/kb.rs` 命令；支持防环目录移动、笔记 CRUD、访问/收藏不改编辑时间、技术名称与别名写入 `search_fts`（验证 `pg 连接池` 组合搜）、单篇与目录 `.md` 导入（相对图片 SHA-256 去重、缺图保留原引用、重名自动改名 `标题 (2)`、源文件不变）及单篇/目录导出（含图片相对路径、目标重名拒覆盖）；`SkillService` 反查/更新/合并/删除联动笔记；`AssetService` 扫描保护笔记图片；`archive.rs` JSON/ZIP 全量覆盖知识库并在恢复测试验证收藏、目录、技术关联与图片保护。
- **编辑器增强（B2）**：新增 `code-block-view.tsx`（代码块语言选择与一键复制，保留 `mermaid` 原文标识）；`relative-image.tsx` 支持点击弹窗放大预览；`markdown-editor.tsx` 增加可选长文目录（H1–H3，跳过代码围栏）与可视化/源码编辑切换。
- **前端工作台**：新增 `src/features/kb/{api.ts, templates.ts, kb-folder-tree.tsx, knowledge-base-page.tsx}`（三栏布局、HTML5 拖放移动文件夹与笔记、4 套 PRD 模板、搜索与技术筛选、收藏/最近访问/最近编辑、原生文件/目录导入反馈清单与导出反馈）；侧栏新增一级导航「知识库 `/kb`」，`CommandPalette` 支持 `note` 跳转，`skills-page.tsx` 支持笔记反查跳转。
- **验证**：`pnpm check:rust` 全绿（`cargo fmt --check`、`clippy -D warnings`、`cargo test` 67 passed / 1 ignored）；`pnpm typecheck`、`pnpm lint`（0 错误 0 警告）、`pnpm build` 通过（`dist/assets/index-CBfgsEHi.js 1,439.81 kB`）。

## 2026-12-28 — 阶段 C 完成（C1–C3：项目与知识互联）

- **零新迁移复用 `entity_links`**：约定 `references_note`（`project | decision | interview_question | note -> note`）与 `derived_from`（`pitfall -> note`）；复用各实体删除事务中既有的 `entity_links` 级联清理，零冗余数据。
- **后端**：新增 `domain/link.rs`、`services/link_service.rs` 与 6 个 `commands/link.rs` 命令（引用去重、解除保留原文、正向/反向查询、踩坑同事务整理为独立笔记含图片与技术标签、项目关联知识按 ID 去重）；更新 `pitfall_service::index_pitfall` 统一拼入已绑定技术名称与别名，并在 `SkillService::{update, delete, merge}` 同步重索引踩坑与笔记（C3.2）；`exporter/markdown.rs` 与 `archive.rs` 新增面试材料第 ⑦ 节「关联知识清单」（只含标题与目录路径、不含正文、空清单不输出，C3.5）。
- **前端**：新增 `src/features/links/{api.ts, linked-notes-panel.tsx, note-backlinks-panel.tsx}`，接入项目概览、ADR 抽屉、面试题抽屉与知识笔记底部双向引用面板（支持带回来源路径跳转 `/kb?note=...&from=...`）；踩坑抽屉新增「整理为笔记」弹窗及已整理笔记返回入口。
- **验证**：
  - `pnpm check:rust` 全绿（`cargo fmt --check`、`clippy -D warnings`、`cargo test` 68 passed / 1 ignored）；`link_service` 全链路测试覆盖 C1/C2/C3.1/C3.2/C3.5 与删除级联清理。
  - `pnpm typecheck`、`pnpm lint`（0 错误 0 警告）、`pnpm build` 通过（`dist/assets/index-CviihK-1.js 1,451.94 kB`）。
  - 工程不变量扫描：非生成 TS/TSX 中零 `@ts-ignore` / `eslint-disable` / `any`，生产 Rust（`#[cfg(test)]` 之前）零 `.unwrap()` / `.expect()` / `panic!()` / `todo!()`。
  - 独立桌面构建：`pnpm tauri build --debug --no-bundle` 成功生成 `src-tauri/target/debug/atlas.exe`；启动冒烟 `ALIVE=True TITLE='Atlas'`（因 Windows `SHGetKnownFolderPath` 不读 `$env:APPDATA`，本次启动实际将本机 `com.atlas.desktop` 中的既有数据库安全生成迁移前强备 `backups/pre-migration/atlas-20261228-051810.db` 并自动升级至 v10、产出 `backups/daily/atlas-20261228.db`）。
- **待用户拍板**：`A2.5`（Mermaid SVG 渲染预览）需新增第三方依赖 `mermaid`，按规范保留未勾选（当前完整保留 ` ```mermaid ` 代码块原文与导出）。

## 2026-12-28 — 前端质感与微交互升级（Animate UI + Motion + React Bits 光斑）

- **依赖引入（经用户明确许可）**：新增 `motion@15.0.3` 与 `@animate-ui/react@2.5.2`（均原生兼容 React 19、`radix-ui` 1.10 与严格无外链 CSP）；`reactbits.dev` Registry 端点因网络中断不可达，按 React Bits `SpotlightCard` 标准 CSS 变量方案在本地封装零重渲染版本。
- **设计令牌与浏览器细节**：更新 [index.css](../src/index.css)（双层冷灰蓝中性层次、石墨蓝聚焦环、`::selection`、`caret-color`、亮/暗双主题细长滚动条、`atlas-spotlight` 与 `prefers-reduced-motion` 保护）；[main.tsx](../src/main.tsx) 顶层包裹 `<MotionConfig reducedMotion="user">`。
- **UI 原语升级**：[tabs.tsx](../src/components/ui/tabs.tsx)、[dialog.tsx](../src/components/ui/dialog.tsx)、[sheet.tsx](../src/components/ui/sheet.tsx) 切换至 `@animate-ui/react/primitives/radix-ui/*`（保留完整 Radix 无障碍键盘行为，`Tabs` 内置平滑滑动指示器，`Sheet` 启用 `data-side="right"` 抽屉滑入滑出，移除与 Motion 冲突的 Tailwind `animate-in/out` 类）；新增 [spotlight-card.tsx](../src/components/ui/spotlight-card.tsx) 与 [skeleton.tsx](../src/components/ui/skeleton.tsx)。
- **工作台微交互**：[layout.tsx](../src/app/layout.tsx) 侧栏一级导航、[project-list-page.tsx](../src/features/projects/project-list-page.tsx) 视图切换与 [export-dialog.tsx](../src/features/projects/export-dialog.tsx) 三模式切换接入 `motion` `layoutId` 滑块；项目列表/踩坑库/技术词典计数接入 `@animate-ui/react` `SlidingNumber`（`tabular-nums`）；项目网格、技术卡片与知识库模板卡片复用 `SpotlightItem` / `trackSpotlightPointer`；[pitfall-drawer.tsx](../src/features/pitfalls/pitfall-drawer.tsx) 渐进折叠区接入 `AutoHeight`；[save-indicator.tsx](../src/components/save-indicator.tsx) 接入 `AnimatePresence` 柔和淡入淡出。
- **验证**：`pnpm typecheck`、`pnpm lint`（0 错误 0 警告）、`pnpm build` 通过（`dist/assets/index-BW-TYWl5.js 1,630.28 kB`）；`impeccable detect` 仅报出既有 Markdown `blockquote` 样式的 1 条 `warning`（`border-left: 3px solid var(--border)`，非卡片装饰，予以保留）。

## 2026-12-28 — A2.5：共用编辑器 Mermaid 图表安全 SVG 预览

- **依赖引入（经用户明确许可）**：安装 `mermaid@13.0.0`，通过动态 `import("mermaid")` 按需懒加载，不增加首屏体积。
- **实现**：新增 [mermaid-preview.tsx](../src/components/editor/mermaid-preview.tsx)（`securityLevel: "strict"`、`suppressErrorRendering: true`，配合 `DOMParser` SVG 根校验与 `<script>`/`on*`/`javascript:` 清洗，支持 `MutationObserver` 自动跟随明暗主题重绘与语法错误优雅回退）；更新 [code-block-view.tsx](../src/components/editor/code-block-view.tsx) 支持「预览图表 / 隐藏预览」切换，数据库与导出始终保留原始 ` ```mermaid ` 代码块真源。

## 2026-12-28 — 新建项目：从本地文件夹只读解析导入

- **后端**：新增 [project_import.rs](../src-tauri/src/domain/project_import.rs) 与 [project_import_service.rs](../src-tauri/src/services/project_import_service.rs)，在 [commands/project.rs](../src-tauri/src/commands/project.rs) 暴露 `scan_project_folder` 与 `import_project_from_folder`（零新第三方依赖）。
  - 自动只读提取 `README.md` 标题/简介/概览、`arch.md`/`ARCHITECTURE.md` 架构正文、`.git/config` 远程地址、`git log` 起止日期、关键文档索引（`detected_docs`），以及最多 2 层常见构建清单（`go.mod` / `Cargo.toml` / `package.json` / `pyproject.toml` / `requirements.txt` / `Dockerfile` / `.github/workflows`）识别的技术栈候选与来源路径。
  - 硬性跳过 `.env`、`.env.*`、`.pem`、`.key` 与 `node_modules`/`target`/`.git`/`openCode` 等目录；确认导入时复用 `ProjectService` 与 `SkillService::create_and_bind_to_project`（按名称/别名去重并回填合理分类），并明确列出需用户补充/后续可供 AI 自动分析的字段清单。
- **前端**：新增 [import-folder-dialog.tsx](../src/features/projects/import-folder-dialog.tsx)，在 [project-list-page.tsx](../src/features/projects/project-list-page.tsx) 顶部操作栏及「完整新建」弹窗接入「导入文件夹」入口，支持预览编辑、勾选技术栈与开关正文预填，创建后直达项目工作台。
- **验证**：`pnpm check:rust`（`cargo fmt --check`、`clippy -D warnings`、`cargo test` 含夹具与 `D:\desktop\jobs\projects\yuanjian` 真实仓库只读解析单测全部通过）、`pnpm typecheck`、`pnpm lint`（0 错误 0 警告）、`pnpm build` 通过（`dist/assets/index-C2Smm9t7.js 1,643.26 kB`）。

## 2026-12-28 — AI 辅助分析层接入（OpenAI 兼容 + 5 大高价值场景）

- **依赖引入**：`src-tauri/Cargo.toml` 新增 `ureq = { version = "3.6", default-features = false, features = ["native-tls", "json", "gzip", "win-system-proxy"] }`（Windows 走系统 SChannel TLS 与系统代理，避开 aws-lc-rs 编译复杂度；前端严格 CSP 不直接外发请求）。
- **后端**：新增 [ai.rs](../src-tauri/src/domain/ai.rs)、[ai_service.rs](../src-tauri/src/services/ai_service.rs)、[commands/ai.rs](../src-tauri/src/commands/ai.rs)（`async fn` + `spawn_blocking` 脱离 UI 线程）。
  - **密钥安全隔离**：API Key 仅存 `$APPDATA/ai-config.json`（不入 `atlas.db` 或 `.zip` 归档），支持 `ATLAS_AI_API_KEY` / `OPENAI_API_KEY` 环境变量；返回前端仅含脱敏掩码。
  - **反幻觉约束**：统一系统 Prompt 强制仅基于客观材料作答、严禁编造数字/成果，缺失信息标 `[待补充]`，所有结果均为待人工确认草稿。
  - **5 大能力**：① 项目深度分析（含可选读取本地仓库文档，跳过 `.env`/密钥）；② 踩坑复盘与追问提炼；③ 亮点单条简历描述多角度润色；④ 面试回答点评与深挖追问；⑤ 知识库长文摘要、自测题与已有技术词典标签推荐。
- **前端**：新增 `src/features/ai/{api.ts, ai-settings-card.tsx, ai-project-dialog.tsx, ai-assist-triggers.tsx}`，接入设置页（含 DeepSeek / OpenAI / Ollama 本地 / SiliconFlow 快捷预设与连通性测试）、项目概览页、踩坑抽屉（可一键加入项目面试题库）、亮点抽屉、面试题抽屉与知识库笔记（可一键绑定推荐标签与追加摘要）。
- **验证**：`pnpm check:rust` 退出码 `0`（`cargo fmt --check`、`clippy -D warnings`、`cargo test` **72 passed; 0 failed; 1 ignored**，含 `ai_service` 脱敏/保秘/JSON 围栏剥离测试与 `yuanjian` 只读扫描测试）。

## 2026-12-28 — 原生融入「提示词管理」（`/prompts`）与 `prompt-vault` 数据无损搬迁

- **迁移（`011`–`012`，`LATEST = 12`）**：新增 [011_prompt_categories.sql](../src-tauri/src/db/migrations/011_prompt_categories.sql) 与 [012_prompts.sql](../src-tauri/src/db/migrations/012_prompts.sql)（主键 UUIDv7、UTC RFC3339、`tags_json` 带 `json_valid` 校验、`category_id` 使用 `ON DELETE SET NULL` 确保删除分类时保留提示词并归入未分类）。
- **后端**：新增 [prompt.rs](../src-tauri/src/domain/prompt.rs)、[prompt_service.rs](../src-tauri/src/services/prompt_service.rs)、[commands/prompt.rs](../src-tauri/src/commands/prompt.rs)；支持多级分类防环移动与子分类上移、提示词 CRUD、收藏/置顶与原子使用计数（不改 `updated_at`）、克隆副本、标签统计、只读幂等导入 `promptvault.db`；接入 `SearchIndexer`/`SearchService`（`EntityType::Prompt`）与 `archive.rs` 全量 JSON 导出；[ai_service.rs](../src-tauri/src/services/ai_service.rs) 新增 `optimize_prompt`（保留 `{{变量}}` 占位符）。
- **前端**：侧栏在「知识库」与「全局踩坑库」之间新增一级导航「提示词管理」（`/prompts`，支持 `Ctrl/Cmd + N`）；新增 `src/features/prompts/{api.ts, variables.ts, prompt-category-tree.tsx, prompts-page.tsx}`（智能视图、多级分类拖放、多标签 chips、纯文本编辑器接入 `useAutoSave` + `useCloseGuard`、`{{变量}}` 自动识别与填参实时预览复制、AI 优化对比替换、原生 `promptvault.db` 幂等导入按钮）；`CommandPalette` 支持 `prompt` 瞬搜直达。
- **真实数据搬迁**：先由新版 `atlas.exe` 自动安全升级本机 `atlas.db` 至 `user_version = 12` 并生成手动保护快照 `backups/manual/atlas-pre-prompt-import-20261228-073555.db`，再只读搬迁 `D:\desktop\xd\prompt-tools\data\promptvault.db`：**8 个多级分类、61 条提示词、12 条收藏、4 条未分类、61 条 `search_fts` 索引**，`PRAGMA integrity_check = ok`，原数据库 `SRC_UNTOUCHED = True`。
- **验证**：`pnpm check:rust` 退出码 `0`（`cargo fmt --check`、`clippy -D warnings`、`cargo test` **75 passed; 0 failed; 1 ignored**）；`pnpm typecheck`、`pnpm lint`（0 错误 0 警告）、`pnpm build` 通过（`dist/assets/index-qREB8PAq.js 1,691.17 kB`）；`atlas.exe` 调试包启动冒烟 `ALIVE=True TITLE='Atlas'`。

## 2026-12-28 — 全量缺陷审计修复与搜索索引 v2 重构（R1–R11）

- **P1 丢数据 / 关窗死锁 / 导入校验（5/5）**：
  1. `useDirtyStore` 新增 `errors`、`discard`、`discardProject`、`discardAll` 与 `registerPreFlush`；`useAutoSave` 新增 `cancel`、非 `not_found` 退避自动重试与跨记录错误状态持久化；`useCloseGuard` 对 `not_found` 提供确认丢弃出口（`capabilities/default.json` 最小补充 `dialog:allow-confirm`）；7 类编辑器删除成功后调用 `autoSave.cancel()`（删除项目同步 `discardProject`），`AppShell` 顶栏新增保存失败全局提示与重试条。
  2. `useUpdatePitfall`、`useUpdateProject`、`useUpdateDecision`、`useUpdateHarvest`、`useUpdateInterviewQuestion`、`useUpdateSkill` 全部在 `onSuccess` 同步回写 `setQueryData` / `setQueriesData` 消除快速关开静默回滚；删除踩坑同步清理详情缓存并失效 `harvests.all` / `links.all`；补齐 `project-hub-page`、`project-decisions-tab`、`project-harvests-tab`、`skills-page` 渲染期水合守卫。
  3. 恢复快照与导入 `.zip` 前统一调用 `prepareForDatabaseReplace` 先落盘或经用户确认放弃失败草稿，完成后重置查询缓存。
  4. 新增 `db::backup::verify_atlas_db_file`（校验 `integrity_check`、`1 <= user_version <= LATEST_VERSION`、旧版临时库试跑迁移与 17 张表/列契约）；`Db::open` 直接读取 `PRAGMA user_version` 提前拦截高版本库（实测 `rusqlite_migration::current_version` 对高版本返回 `Outside` 而非 `Inside`）。
  5. `archive.rs` 改为先暂存新图片再切库再换图（换图失败自动回滚数据库），旧图片目录迁至 `backups/assets-before-import-<ts>/` 留存并写入返回提示。
- **搜索索引 v2 与性能重构（迁移 `013`，`LATEST_VERSION = 13`）**：
  - 原型 v2 实测（20,000 笔记 + 2,000 踩坑，release）：自动保存 `upsert` **42 ms → 1.18 ms**（35.6×），批量重建 **593 s → 9.9 s**（59.9×），宽命中长词 `Rust` **132 ms → 3.41 ms**（38.7×），宽命中 1 字 `锁` **124 ms → 2.41 ms**（51.5×），混合词 `Rust 锁` **5.69 ms**，无命中 `zzqqxx` **79 ms → 0.038 ms**（`atlas.db` 体积 320.3 MB）。
  - 落地 [013_search_index_v2.sql](../src-tauri/src/db/migrations/013_search_index_v2.sql)（`search_docs` + 外接 `search_fts` + 无内容 `search_grams`）、重写 `SearchIndexer`（含 `begin_bulk_rebuild` / `finish_bulk_rebuild`）与 `SearchService`（Rust 侧集合交集/评分/覆盖索引提前终止、Unicode 小写变长安全摘要 `build_snippet`）；`AppState::init` 升级后自动调用 `ensure_populated()` 补建索引；`kb_service::index_all_notes` 批量查询消除 2N+1；项目与踩坑列表补稳定次级排序键 `id ASC`。
- **P2 / P3 与复核确认项全量修复**：
  - 99 个 Tauri Commands（含原 92 个同步命令）全部改为 `async` + `commands::run_blocking` 脱离 UI 主线程；新增 `save_image_asset_raw` 原始二进制上传通道（绕开 JSON 数字数组膨胀）；托盘退出新增 `ack_quit_request` 存活 ACK 与 3 秒超时兜底。
  - `db/mod.rs` 迁移前强备移至池化切 WAL 之前并增加启动临时文件回收与缺失 `assets` 兜底恢复；`db/backup.rs` 改名前重命名 `-wal`/`-shm` 并在失败时回滚。
  - `kb_service.rs` 导出改为子树查询 + 同级暂存目录原子切换 + 清洗重名消歧 + 复用 `domain::sanitize_file_stem`（保留名与 64 字符限长）+ `list_notes` 省略正文负载 + 重新导入 `assets/` 引用保留/复制或报缺图。
  - `exporter/markdown.rs` 转义 YAML 控制字符并对日期加引号；`ai_service.rs`（保留原未提交改动基础）配置原子写与损坏拒覆、`http_status_as_error(false)` + 2 MiB 限长 + 保留 `error.message`、修正 `max_tokens` 截断提示。
  - 后端完整性：`skill_service` 合并防自环与缺失技能/冲突可读报错、`pitfall_service` / `kb_service` 缺失技能校验、`decision_service` 禁清空日期 + `domain::validate_iso_date` 日期与区间校验、踩坑/决策提炼 STAR 幂等去重、`asset_service` 快照扫描补 `LIKE '%assets/%'`、`commands/backup.rs` `open_local_path` 服务端目录白名单、`prompt_service` 多跳分类环检测与 `tag`/`query` SQL 下推、`project_import_service` 单事务原子导入与 `local_repo_path` 去重。
  - 前端体验与一致性：拖拽移动前 flush 防旧闭包串写；编辑器 `transformPastedHTML` 过滤外部/base64 图片、异步插图防串文档、120ms 防抖序列化配合 `registerPreFlush` 与仅源码模式同步 `sourceDraft`；`relative-image` 切图清空并拒绝远程 URL；导出当前笔记先重新读取最新笔记并修正非目录视图文案；命令面板防双击与失败提示；提炼 STAR 禁用锁、列表置顶/状态/解绑 `onError`、提示词新建防双击与删除分类联动清理、搜索输入 `useDebouncedValue`、其余 5 个 AI 触发按钮接入 `onBeforeRun` 保存。
- **验证**：`pnpm verify` 退出码 `0`（`eslint .`、`tsc --noEmit`、`vite build`、`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test` **84 passed; 0 failed; 1 ignored**）；生产 `SearchService` release 实测 10,000 条记录：`Rust 锁` p50 **1.92 ms**（max 2.65 ms）、`锁` p50 **0.69 ms**（max 0.89 ms）、`Rust` p50 **1.32 ms**（max 1.49 ms）。

## 2026-12-28 — 界面打磨 UI.1：项目档案首页下拉控件与文案

- **改动**：
  - 新增 [select.tsx](../src/components/ui/select.tsx)：封装 `@animate-ui/react` 的 Radix Select 原语，触发器 `h-9 text-sm` 与输入框、按钮等高，菜单从触发器位置弹出，最大高度 24rem，零新增依赖。
  - [project-list-page.tsx](../src/features/projects/project-list-page.tsx)：4 个筛选下拉与新建弹窗 2 个下拉换成新组件；用 `ALL = "all"` 表示「不限」（组件不接受空值），新增 `clearFilters`；空状态改为标题加主动作；置顶按钮改为悬停或聚焦时出现，标题前的图钉只作状态指示。
  - 文案：`完整新建` 改 `新建项目`，占位符改 `项目名称，回车创建`，简介占位改 `这个项目是做什么的`，表头改 `最近更新`，技术栈分隔符改顿号，计数改 `踩坑 n · 决策 n · 收获 n`，删除 `暂无简介`。
- **验证**：`pnpm typecheck`、`pnpm lint`、`pnpm build` 退出码均为 `0`；`impeccable detect` 对两个文件返回 `[]`；在浏览器中用模拟数据实测 1360×860 布局，下拉展开与勾选、空状态、新建弹窗、深色模式均正常。
- **未验证**：真实桌面窗口未目视核对（桌面自动化与浏览器扩展当前不可用，改用浏览器加模拟数据）；构建体积含工作区既有未提交改动，无法单独归因本步。

## 2026-12-28 — 界面打磨 UI.2：侧栏与壳层提示组件

- **改动**：
  - 新增 [tooltip.tsx](../src/components/ui/tooltip.tsx)：封装 `@animate-ui/react` 的 Radix Tooltip 原语，悬停或键盘聚焦时出现，零新增依赖；[main.tsx](../src/main.tsx) 挂全局 Provider，延迟 300ms。
  - [layout.tsx](../src/app/layout.tsx)：折叠按钮、搜索按钮、导航项、设置入口和被截断的项目名改用提示组件，去掉 5 处原生 `title`；文字已经看得见时不提示。
  - 提示触发器直接包在按钮或链接上：包一层没有尺寸的元素会让定位失效，函数式 `className` 会被 `asChild` 破坏，所以导航高亮改为按当前路径计算。
  - 快捷键按平台显示：Windows 与 Linux 显示 `Ctrl K`、`Ctrl \`，macOS 显示 `⌘K`。
  - 文案：`搜索 / 命令…` 改 `搜索`，`置顶 / 进行中` 改 `项目`，`数据备份与设置` 改 `设置`，`折叠 / 展开（Cmd/Ctrl + \）` 改 `折叠侧边栏` 与 `展开侧边栏`；保存失败提示条去掉记录编号和括号，改为 `有 n 处修改没有保存成功`，悬停看原因。
- **验证**：`pnpm typecheck`、`pnpm lint`、`pnpm build` 退出码均为 `0`；`impeccable detect` 对三个文件返回 `[]`；浏览器内用模拟数据实测 10 个场景，提示内容与位置全部正确，未截断的项目名和展开状态的导航项不提示。
- **未验证**：真实桌面窗口未目视核对；构建体积含其他未提交改动，无法单独归因；`layout.tsx` 同时含另一个会话新增的「阅读馆」导航项与任务抽屉，不属于本步。

## 2026-12-28 — InsightLens 完整迁移（阶段 D–H）

- **增量迁移（`014`–`018`，`LATEST_VERSION = 18`）**：
  - [014_reading_library.sql](../src-tauri/src/db/migrations/014_reading_library.sql)：`articles`、`article_blocks`、`article_images`、`article_reading_states`。
  - [015_reading_analysis_and_tags.sql](../src-tauri/src/db/migrations/015_reading_analysis_and_tags.sql)：`reading_preferences`、`reading_feedback`、`article_analyses`、`article_classifications`、`article_tags`、`tag_aliases`、`tag_relations`、`tag_merge_suggestions`。
  - [016_reading_assistant_and_research.sql](../src-tauri/src/db/migrations/016_reading_assistant_and_research.sql)：`article_chat_turns`、`article_chat_memories`、`research_reports`。
  - [017_reading_notes_topics_practice_profile.sql](../src-tauri/src/db/migrations/017_reading_notes_topics_practice_profile.sql)：向后兼容扩展 `kb_notes` 并新建 `practice_runs`、`reading_topics`、`topic_articles`、`topic_notes`、`topic_reports`、`reader_insights`。
  - [018_reading_project_links_and_migration_map.sql](../src-tauri/src/db/migrations/018_reading_project_links_and_migration_map.sql)：`insightlens_id_map`（项目/文章/专题/技术/实践互联复用既有 `entity_links`）。
  - 全部新表已同步注册进 `db/backup.rs` 的 `REQUIRED_TABLE_COLUMNS` 与 `exporter/archive.rs` 的 `export_full_json`；`asset_service.rs` 覆盖文章 Markdown 与 `article_images` 图片保护；`search_service.rs` 接入 `EntityType::Article` 与 `EntityType::Topic` 索引重建。
- **零新增外部依赖**：复用 `Cargo.lock` 既有 `html5ever 0.40.1`、`markup5ever 0.40.0`、`url 2.5.9`、`base64 0.23.1`、`regex 1.13.2` 与 `ureq` + `std::sync::{Mutex, Condvar}`；原样复制 7 份 InsightLens 提示词至 `src-tauri/src/services/prompts/`。
- **后端核心模块**：
  - **阶段 D**：`article_importer/{network, html_dom, extract}.rs`（SSRF/公网/10 跳重定向、微信 `#js_content` 与图床白名单、通用网页提取、单帧 GIF 与像素校验、确定性指纹）、`reading_service.rs`（同版复用保状态、多版本隔离、删除影响预览与级联）、8 个异步命令。
  - **阶段 E**：`reading_ai_client.rs`（SSE 4 MiB 流式解析、响应头/空闲超时独立、取消标志、错误脱敏、多模态 base64 图片分片）、`task_manager.rs`（`imports`/`analyses` 双信号量默认 2、互斥规则、120ms/4KiB 思考增量批发送、退出取消）、`reading_ai_service.rs`（阅读背景/反馈、阅读卡/深入分析、E7 共用引文校验、手动分类保留与标签别名/层级防环/合并归并）、`AppError::Cancelled`、22 个异步命令。
  - **阶段 F**：`reading_research_service.rs`（单篇上下文预算 + 纠正排除旧回答、三类记忆上限 12 条/600 字、F5 本地全文检索每篇 6/合计 60、F6 全馆提问关键词扩展、F7 2–12 篇选文比较 96k 保底覆盖与覆盖校验）、11 个异步命令。
  - **阶段 G**：`reading_learning_service.rs`（阅读笔记扩展含乐观锁/类型锁/来源快照、实践验证四状态与通过人工确认、学习专题与移除文章联动解绑笔记、专题问答版本复核、新增阅读价值最多 4 篇对照与双向引文、个人画像统计与排除笔记正文的画像建议）、20 个异步命令。
  - **阶段 H**：`reading_links_service.rs`（复用 `entity_links` 维护项目↔文章/专题、文章↔技术及 `skill_service::merge` 自动去重、实践↔踩坑/决策）、`insightlens_import_service.rs`（只读打开源库、兼容 v0/v8/v9、v8→v9 回填、base64 图片落盘去重与失败清理、单事务全表导入与 `insightlens_id_map` 幂等重导、源库 SHA-256 零修改）、7 个异步命令。
- **前端界面**：新增 `reading`（首页、只读离线阅读器含三档字号/专注模式/版本切换/引文高亮定位/返回报告、标签整理弹窗、阅读分析侧栏、项目技术关联卡片、阅读笔记页）、`assistant`（单篇多轮问答、圈选引用、记忆管理、用量展示、停止生成）、`research`（仅搜原文/全馆提问/选文比较/研究历史）、`topics`（学习专题/关联管理/专题问答/新增价值）、`practice`（四状态验证记录抽屉）、`profile`（画像统计/主题分布/学习建议与一键采纳）、`components/tasks/task-drawer.tsx`（右下角任务抽屉与实时思考流）、`settings`（`ReadingSettingsCard` 与 `InsightLensImportCard`）；同步扩展 `labels.ts`、`command-palette.tsx`、`router.tsx`、`layout.tsx`、`query-keys.ts`。
- **尚未在本次自动环境完成的实机验收项（如实标注）**：
  - 真实外网微信公众号/技术博客在线抓取与断网桌面重启人工目视核验；
  - 已授权真实大模型端点的流式阅读卡、图文分析、问答、全馆研究、专题问答与画像生成实测；
  - 使用用户本机真实 `insightlens.db` 历史库在桌面 GUI 界面内的两轮导入与人工逐项对照验收。

## 2026-12-28 — 界面打磨 UI.4a：踩坑抽屉与全局踩坑库文案

- **改动**：
  - [pitfall-drawer.tsx](../src/features/pitfalls/pitfall-drawer.tsx)：去掉排查过程、根因分析、解决方案、验证结果 4 处折叠态小字括号提示；标签 `参考链接 / 代码锚点（Commit / PR / Issue）` 改 `参考链接`，占位符改 `贴 Commit、PR 或 Issue 链接`；`1. 现象与报错（支持直接粘贴截图）` 改 `1. 现象与报错`；`已整理为知识笔记（保留来源）` 改 `已整理为知识笔记`；笔记所在目录去掉外层括号；删除确认去掉「全文索引」说法；整理为笔记的说明去掉「同一事务内」「来源关系」，改成结果描述。
  - [global-pitfalls-page.tsx](../src/features/pitfalls/global-pitfalls-page.tsx)：筛选项 `无归属（独立排错）` 与列表里的 `独立排错` 统一为 `不属于任何项目`；占位符 `极速记一条排错记录，回车即建…` 改 `记一条排错记录，回车新建…`。
- **验证**：`pnpm typecheck` 退出码 `0`；`pnpm exec eslint src` 退出码 `0`；`impeccable detect` 对两个文件返回 `[]`。
- **未验证**：仓库级 `pnpm lint` 当前失败，原因是另一个会话留下的 `.atlas-dh-review.local` 目录被 ESLint 扫描（该目录已被 `.gitignore` 忽略），与本步无关；本步只改文字，未在浏览器与真实桌面窗口中复测；两个文件里的原生下拉与原生 `title` 属于 UI.3 与后续步骤，未动。

## 2026-12-28 — 独立验收报告（D–H REVIEW.md）阻断项与界面缺口修复

- **P0 / P1 阻断项修复**：
  1. [reading_service.rs](../src-tauri/src/services/reading_service.rs)：`list_articles` 两处 SQL 修正为 `reading_verdict` / `an.reading_verdict`；新增 `load_import_limits()` 从 `reading_preferences` 读取字符/图片/超时限额并透传给 `import_from_url_with_cancel`；`delete_article` 删除前将 `kb_notes.source_article_id` 置 `NULL` 并保留标题/链接/摘录快照。
  2. [query-client.ts](../src/app/query-client.ts)：为 `queries` 与 `mutations` 设置 `networkMode: "always"`，修复离线模式下本地 SQLite IPC 误报「未找到这篇文章」。
  3. [extract.rs](../src-tauri/src/services/article_importer/extract.rs) / [reading_ai_service.rs](../src-tauri/src/services/reading_ai_service.rs) / [task_manager.rs](../src-tauri/src/services/task_manager.rs)：`save_from_url_with_cancel` 在抓取前、抓取后、每张图片下载前及落盘前检查取消标志；`TaskManager::finish` 优先判断取消标志（即使 `work` 返回 `Ok(())` 也保持 `Cancelled`），并移除冗余的 `Err(AppError::Cancelled(_))` 分支。
  4. [asset_service.rs](../src-tauri/src/services/asset_service.rs) / [insightlens_import_service.rs](../src-tauri/src/services/insightlens_import_service.rs)：`save_image_checked` 返回 `(rel_path, mime, created_new)`，迁移回滚仅清理本次新建文件不误删共享图片；迁移器转换 `insightlens-image:<id>` 引用、兼容 `imagesAnalyzed`、映射问答 `analysisId` 与 Atlas 当前 `content_hash`、`remap_references` 剥离源库多余字段严格输出四字段 `SourceReference`、`research_reports.article_ids_json` 从引文去重提取、专题快照保留 `topic.revision` 与 `priors`/`usedNoteIds`；`import_favorites_and_states` 不再覆盖用户已改回的未读状态并正确计入复用；`lookup_map` 校验目标行存在性，清除悬空映射避免删文章后重导触发 FK 错误。
- **业务规则与界面入口补齐**：
  - [reading_learning_service.rs](../src-tauri/src/services/reading_learning_service.rs)：`create_reading_note` 校验 `source_excerpt` 必须为所选 `source_block_id` 的去空白连续子串；专题增删文章/笔记均递增 `revision`；`load_topic_qa_context` 改为按问题与目标相关度打分并轮询各篇文章保底选取。
  - 前端补齐：[reading-home-page.tsx](../src/features/reading/reading-home-page.tsx)「后台导入」入口、[article-reader-page.tsx](../src/features/reading/article-reader-page.tsx) 窄屏抽屉化与工具栏「记阅读笔记」、[article-chat-panel.tsx](../src/features/assistant/article-chat-panel.tsx) 每轮回答「转存笔记」、[reading-notes-page.tsx](../src/features/reading/reading-notes-page.tsx) 原文已删除纯文本展示、新建 [project-learning-panel.tsx](../src/features/projects/project-learning-panel.tsx) 并挂载到 [project-hub-page.tsx](../src/features/projects/project-hub-page.tsx)、[article-links-section.tsx](../src/features/reading/article-links-section.tsx)「加入学习专题」、[topics-page.tsx](../src/features/topics/topics-page.tsx)「关联项目」、[practice-runs-panel.tsx](../src/features/practice/practice-runs-panel.tsx)「关联项目踩坑 / 架构决策」。
- **验证**：`pnpm exec eslint src vite.config.ts`（0 错 0 警）、`pnpm build`（`tsc --noEmit && vite build`，4660 modules）、`pnpm check:rust`（`cargo fmt --check`、`clippy --all-targets -- -D warnings`、`cargo test` **107 passed; 0 failed; 1 ignored** + `trigram_probe` **1 passed**），其中 `real_insightlens_db_copy_imports_all_images_refs_and_links_when_present` 对真实 `insightlens.db` 副本实测 0 残留 `insightlens-image:`、图片数 57、问答关联 2、指纹一致 2、问答引文 5、研究引文 9、专题版本 2 与专题引文 12、副本 SHA-256 零变化；新增单测覆盖 `verdict` 筛选与删文章置空笔记来源、摘录不匹配拒绝与专题版本递增、任务运行中取消强制保持 `Cancelled`。
- **未验证（诚实留待人工/环境具备后复验）**：仓库级 `eslint .` 受 `.atlas-dh-review.local/source/` 外部副本影响（未改 `eslint.config.js`）；未用具备可靠结构化输出与多模态能力的大模型（非本机 `qwen3:0.6b`）重跑全部 AI 业务流程；未重新执行 `pnpm build:app` 桌面打包与 GUI 断网重启/安装测试；`PLAN.md` 对应 `D/E/F/G/H8` 保持 `[ ]`。

## 2026-12-28 — 真实模型端到端复验（GLM Coding Plan · `glm-5.3-flash`）

- **安全准备**：[.gitignore](../.gitignore) 补充 `.env` / `.env.*`（保留 `!.env.example`）；新增纯占位符模板 [.env.example](../.env.example)；新建默认 `#[ignore]` 的隔离临时库验收测试 [verify_real_ai_e2e.rs](../src-tauri/tests/verify_real_ai_e2e.rs)（零打印密钥、结束自动销毁临时目录）。
- **实测结果（`https://open.bigmodel.cn/api/coding/paas/v4` · `glm-5.3-flash`，12/12 通过，0 失败，总耗时 467.33 s）**：
  - 前置：真实 `insightlens.db` 只读副本导入 8 篇文章、转化 74 张图片（0 失败），副本 SHA-256 零变化；
  - `0. 连通性测试` 2.9 s（回复 `"连接正常"`）；
  - `1. 文字阅读卡` 31.8 s（`Read`，3 条引文，270 字）；
  - `2. 图文阅读卡（含真实历史图片）` 52.6 s（`Skim`，`images_analyzed=2`，3 条引文，307 字）；
  - `3. 深入分析` 54.8 s（`Read`，4 条引文，1,488 字）；
  - `4. 自动分类` 4.5 s（`data`，5 个标签）；
  - `5. 阅读助手首轮提问 + 转存笔记` 16.0 s（3 条引文，458 字，笔记落库成功）；
  - `6. 纠正记忆 + 第 2 轮连续追问` 10.8 s（3 条引文，`used_correction_memory=true`；核查 [reading_research_service.rs](../src-tauri/src/services/reading_research_service.rs#L1081-L1086) 已按 `omitted=true` 清空被纠正旧回答正文）；
  - `7. 全馆研究` 52.3 s（`matches=10`，`sources=10`，7 条引文，1,073 字）；
  - `8. 多篇文章比较（2 篇）` 72.6 s（`sources=8`，8 条引文，1,061 字）；
  - `9. 专题问答` 70.1 s（`snap_rev=1`，8 条引文，1,862 字）；
  - `10. 新增阅读价值判断` 69.6 s（`findings=6`，`priors=1`，1,667 字）；
  - `11. 个人画像建议` 26.5 s（`interests=6`，668 字）。
- **结论与剩余待验**：零放宽领域层 `#[serde(deny_unknown_fields)]` 与 E7 引文子串校验，真实多模态模型一次性 12/12 全过，确认此前 `qwen3:0.6b` 失败源于小参数模型输出不合规。仍待执行：重新打包 `pnpm build:app` 并做桌面 GUI 目视复验（离线重启、960px 窄窗、新增关联入口、Windows 安装包测试）；`PLAN.md` 中相关 GUI 验收项仍保持 `[ ]`。

## 2026-12-28 — 正式打包（`pnpm build:app`）与隔离 WebView2 桌面端 11/11 复验

- **正式构建产物**：`pnpm build:app` 退出码 `0`（`vite build` 4660 modules，release 编译 + 打包 11m28s）：
  - `src-tauri/target/release/atlas.exe`（SHA-256：`2484A9FB11758DE04A3AD634C605B7077806FD85C04A6924920D0ED9788098EB`）
  - `src-tauri/target/release/bundle/msi/Atlas_0.1.0_x64_en-US.msi`（14.09 MiB）
  - `src-tauri/target/release/bundle/nsis/Atlas_0.1.0_x64-setup.exe`（10.09 MiB）
- **隔离 GUI 复验（`com.atlas.dhverify2` + CDP 端口 `9442` + 只读 `insightlens.db` 副本，完成后正式版 `atlas.exe` SHA-256 精确还原）**：
  - Phase 1（1–10 项全通过，Console Error 0）：空库阅读馆无 SQL 错且含「后台导入」；两轮导入复用 8 篇 / 转化 74 图 / 0 失败；列表查询 8 篇与 `verdict=read` 筛选 6 篇正常；改回未读后重导保留 `unread`；**7 篇带图文章全部 74/74 真实图片加载成功**（48/48、9/9、5/5、4/4、3/3、3/3、2/2，0 空 `src` 业务图、0 坏图，说明先前诊断的 9 个空 `src` 为 ProseMirror 内部 `.ProseMirror-separator` 占位符）；960px 窄屏抽屉可展开「生成阅读卡 / 助手 / 记阅读笔记 / 加入学习专题」；26 条引文（问答 5、研究 9、专题 12）全部读取且「转存笔记」按钮可见；项目学习面板、专题「关联项目」、实践弹窗「关联项目踩坑 / 架构决策」全部渲染可见；通过真实 UI「删除文章」按钮删除后，笔记页正确显示「原文已删除」且重导恢复 1 篇零外键错误；SQLite `integrity_check = ok`、`fkCount = 0`、`missingImgs = 0`、`unmapped = 0`。
  - Phase 2（真正重启进程 + CDP 离线模式，Console Error 0）：未缓存文章《从碰运气到体系化——如何让 LLM 尽可能找全漏洞？》正常加载标题与正文，未误报「未找到这篇文章」。
  - 源库 `InsightLens\data\insightlens.db` 测试前后 SHA-256 完全一致：`8E58F1E46183FC9D5EE36BABD85EC29388C28BF141D736523AADDE036E237280`。
- **仍未覆盖项（如实标注）**：MSI / NSIS 安装包实际安装与卸载测试、真实外网微信/文档站新一轮抓取（上一轮已测，本轮未重复联网抓取）、全量 `eslint .`（仍受外部留存目录 `.atlas-dh-review.local/source/` 干扰）、macOS / Linux。

## 2026-12-28 — Step B.1：多版本简历描述增量迁移 `019`

- **完成事项**：
  1. 新增不可变迁移 [019_project_resume_variants.sql](../src-tauri/src/db/migrations/019_project_resume_variants.sql)（`LATEST_VERSION = 19`）：保存 `id` (UUIDv7)、`project_id` (`ON DELETE CASCADE`)、`label`、`target_role`、`jd_text`、`focus_angle`、`content_md`、`match_summary_json` (`CHECK json_valid`)、`is_active`（部分唯一索引 `WHERE is_active = 1` 保证同项目至多一条主版本）、`created_at`、`updated_at`。
  2. 同步登记至 [migrations.rs](../src-tauri/src/db/migrations.rs)、[backup.rs](../src-tauri/src/db/backup.rs)（`REQUIRED_TABLE_COLUMNS`）与 [archive.rs](../src-tauri/src/exporter/archive.rs)（`export_full_json`）。
  3. 新增 `migration_019_adds_project_resume_variants_with_active_uniqueness_and_cascade` 单测验证部分唯一索引冲突拦截、非法 JSON 拦截与删项目级联清除。
- **下一步**：Step B.2 实现领域模型、多版本 CRUD（设主版本同步镜像 `projects.resume_md`）及全量素材聚合 JD 定制 STAR 生成服务，并立即用真实 `Yuanjian` 项目 + Agent Infra JD + `glm-5.3-flash` 输出多版本效果预览。

## 2026-12-28 — Step B.2：多版本简历服务与 `Yuanjian` 真实 JD 生成实测

- **完成事项**：
  1. 新增 [resume.rs](../src-tauri/src/domain/resume.rs)（`ResumeStyle`、`ResumeSourceCounts`、`ResumeMatchSummary`、`ProjectResumeVariant`、`Save/Update/Generate*` 类型）与 [resume_variant_service.rs](../src-tauri/src/services/resume_variant_service.rs)（`list` / `create` / `update` / `set_active` / `delete` / `generate_variants`）。
  2. 复用 [ai_service.rs](../src-tauri/src/services/ai_service.rs)（仅放宽 `call_chat_json_with_system`、`read_safe_doc`、`truncate_chars` 为 `pub(crate)`）；`generate_variants` 聚合项目档案 + 技术栈 + ADR + 踩坑 + 亮点 + 可选本地仓库文档，严格按大厂 STAR 版式输出 3 套差异化版本 + JD 匹配关键词/缺口/待补指标。
  3. 切换/新建/编辑/删除主版本均在同一写事务内处理 `idx_project_resume_variants_active` 唯一性并同步镜像 `projects.resume_md`。
  4. 新增默认 `#[ignore]` 预览测试 [preview_yuanjian_resume.rs](../src-tauri/tests/preview_yuanjian_resume.rs)，拷贝正式库副本只读跑通真实 `Yuanjian` + 「大模型 Agent 基础设施」JD + `glm-5.3-flash`（45,912 字符上下文，104.63 s 一次产出 3 版高质量结果）。
- **验证**：`pnpm check:rust` 退出码 `0`（`atlas_lib` **111 passed; 0 failed; 1 ignored**，`trigram_probe` **1 passed**）；`preview_yuanjian_resume` 退出码 `0`。
- **已知小瑕疵（待 Step B.3 顺带修正）**：Windows 大小写不敏感文件系统导致 `["PRD.md", "prd.md"]` 重复读取一次，需按 canonical 文件名或内容哈希去重。
- **STAR 改版迭代（同步完成）**：
  - 按用户反馈重构为强 STAR 结构化输出（`ResumeStarBullet { title, situation_task, action, result, rendered_bullet }` + Rust 侧统一拼装 `content_md`），禁用内部代码标识符与自测数字凑数，3 版本重定位为 `jd_aligned` / `architecture_depth` / `one_page_elite`；
  - 改用 `reading_ai_client::complete_stream_json`（并按 `ureq 3.x` `timeout_recv_body` 总时长语义配置 240–300s `body_timeout`），压缩高信噪比上下文至 28K 且按 `canonicalize` 修复 Windows `PRD.md`/`prd.md` 重复读取；
  - 实测 `preview_yuanjian_resume` 耗时 **84.33 s** 一次通过，补 `normalize_variant_draft` 单测。

## 2026-12-29 — Step B.3：暴露多版本简历 Tauri Commands 与刷新 `bindings.ts`

- **完成事项**：
  1. 新增 [commands/resume.rs](../src-tauri/src/commands/resume.rs)，暴露 6 个异步命令（`list/save/update/set_active/delete_project_resume_variant` 与 `ai_generate_project_resume_variants`），全部走 `run_blocking` 脱离 UI 主线程。
  2. 在 [commands/mod.rs](../src-tauri/src/commands/mod.rs) 与 [lib.rs](../src-tauri/src/lib.rs) 挂载 `AppState::resume_variants` 并注册进 `collect_commands!`，通过 `cargo test` 的 `export_bindings` 自动刷新 [src/bindings.ts](../src/bindings.ts)。
- **下一步**：Step B.4 落地前端「简历项目描述」多版本标签切换条与「按 JD 生成」弹窗。

## 2026-12-29 — Step B.4：前端多版本「简历项目描述」切换区与「按 JD 生成」弹窗

- **完成事项**：
  1. [query-keys.ts](../src/lib/query-keys.ts) 与 [resume-variants-api.ts](../src/features/projects/resume-variants-api.ts)：新增多版本简历 React Query Hooks（含 `setQueryData` 同步回写防闪退回滚，以及主版本变化时失效项目详情缓存）。
  2. [resume-jd-dialog.tsx](../src/features/projects/resume-jd-dialog.tsx)：新增「按岗位 JD 生成 STAR 简历」弹窗，支持填写目标岗位、切换标准大厂版（4 条）/一页纸极简版（3 条）、勾选读取本地仓库文档、生成前自动 flush 项目草稿、展示 JD 匹配关键词/缺口/补测建议、3 套候选版本切换预览与可展开逐条 STAR 拆解、一键复制、改名另存或存为默认主版本。
  3. [project-resume-section.tsx](../src/features/projects/project-resume-section.tsx) 与 [project-hub-page.tsx](../src/features/projects/project-hub-page.tsx)：升级项目概览页「简历项目描述」区——无版本时兼容既有 `projects.resume_md` 并支持一键转为首个版本；有版本时提供多版本标签切换（切前 flush）、内联改名、三层防丢自动保存、设为默认主版本、JD 诊断折叠区与删除确认，并通过 `onSyncResumeMirror` 同步父级内存 `draft.resume_md` 防止编辑概览其他字段时覆盖主版本。

## 2026-12-28 — A0.1a：关闭窗口与退出时保存最后一次输入

- [关闭处理](../src/app/close-guard.ts) 每轮调用 `flushAllDirty()`，让编辑器立即提交 Markdown，再读取待保存列表。[hasPendingEdits](../src/stores/dirty.ts) 在写入完成后同步检查编辑器，等待期间新增的文字会进入下一轮保存。
- Windows 隔离实例 `com.atlas.quitcheck29`，通过 WebView2 输入项目正文并触发 Tauri 事件，按项目编号直接读取 SQLite 的 `projects.overview_md`。5 项通过：输入后约 9 毫秒退出、约 266 毫秒退出、退出过程中追加「并继续补充」、空白项目退出、输入后约 8 毫秒触发关闭窗口。关闭窗口场景在触发退出前已读回完整正文。
- `pnpm typecheck`、`pnpm lint`、`pnpm build --outDir .close-check.local/dist` 均返回 0。当前没有前端单测脚本。本次验证使用 Windows 调试程序，直接触发关闭与退出事件，未操作系统托盘菜单。

## 2026-12-28 — UI.2a：按访问路径加载页面

- [router.tsx](../src/app/router.tsx) 直接加载应用布局和项目列表。其余 13 条路由通过 `lazy.Component` 按需加载 12 个页面模块，两条专题路径共用同一个模块。
- Windows 隔离实例 `com.atlas.quitcheck29` 使用同一份 SQLite 数据、WebView2 和 Vite 本地预览服务，禁用 HTTP 缓存。两份生产构建各启动 3 次，每次另测 7 次重新加载，耗时取中位数。计时从页面开始加载到首张项目卡片出现在 DOM，不含桌面进程初始化。
- 首页实际请求的 JavaScript 合计从 1,972,243 字节降至 874,027 字节，减少 55.7%。首次加载从 296.4 ms 降至 202.7 ms，重新加载从 129.1 ms 降至 88.2 ms。首次点击项目到编辑器出现从 84.4 ms 增至 131.8 ms。
- 每轮均验证项目编辑器、侧栏页面地址与标题、返回首页后的项目卡片。文章详情和专题详情的直接访问未单独验证。
- `pnpm typecheck`、`pnpm lint`、`pnpm build --outDir .startup-check.local/after` 均返回 0。Vite 仍提示部分 JavaScript 文件超过 500 kB。未重新打包桌面安装程序。

## 2026-12-29 — UI.2b：提前加载项目编辑器

- [项目卡片和列表](../src/features/projects/project-list-page.tsx)、[侧栏项目](../src/app/layout.tsx) 与[项目路由](../src/app/router.tsx) 共用 [loadProjectHub](../src/features/projects/load-project-hub.ts)。首次指针移动、链接聚焦或按下时加载代码，进入详情后读取项目数据。
- Windows 隔离实例 `com.atlas.quitcheck29` 使用同一项目、同版 `bindings.ts` 和同一份页面样式。WebView2 通过本地 Vite 预览服务读取生产构建，禁用 HTTP 缓存。计时从点击到首个 `.ProseMirror` 出现在页面，取中位数。
- 每版独立启动 4 次。对项目链接连续触发两次 DOM `pointermove`，150 ms 后点击。首次进入编辑器的等待从 173.4 ms 降至 80.65 ms。150 ms 为测试设置的提前量，应用不会主动延迟点击。
- 每版另测 36 次访问，其中卡片、列表、侧栏聚焦及指针移动共 28 次，提前 150 ms 触发后，点击等待从 101.5 ms 降至 42.1 ms。新版 8 次直接点击均正常进入编辑器，点击前未请求项目详情模块。实际触屏手势未验证。
- 新版 40 次首页检查均未请求项目详情模块，进入后每次只请求一次。首页 JavaScript 从 874,554 字节变为 874,728 字节。性能样本取自本次路由变更的对照构建，未包含随后并行加入的简历界面。
- `pnpm typecheck`、`pnpm lint`、`pnpm build --outDir .editor-check.local/after` 均返回 0。未重新打包安装程序。


## 2026-12-29 — I0 & I1：求职模块极简重构规划与冗余工作台清理

- **需求收敛与架构重塑（I0）**：
  - 下线未提交的重型求职工作台（在线 A4 简历工坊与 6 套模板、PDF/PNG/DOCX 简历导出、JD 匹配与招呼语生成、AI 面试手册与逐题模拟面试、求职资料库与独立回收站）。
  - 收敛为**「1 个入口（`/career` 求职投递，含列表/状态看板双视图）+ 3 层一站式打通」**：① 单条投递合一记录投递信息与状态进展，支持勾选关联所投 Atlas 项目与简历描述版本（可直接带入投递 JD 复用项目既有 `ResumeJdDialog` 改写话术，一键跳往项目面试备战页）；② 投递详情内嵌多轮面试时间线；③ 每轮面试一键在知识库 `面经` 文件夹新建或关联标准 Markdown 面经笔记并自动绑定关联项目引用，实现「投递 ⇄ 项目 ⇄ 知识库面经」三处双向互通。
  - 保留 `.agents/skills/resume-improvement` 本地改简历 Skill（及配套 [NOTICE](../NOTICE) 第三方开源声明）。
- **基线清理落地（I1）**：
  - 卸载仅旧简历导出使用的 `docx` 与 `modern-screenshot`，删除旧未提交迁移 `020`–`024`、旧 `career` 前后端代码与其余 3 个冗余求职 Skills，数据库基线保持干净的 `LATEST_VERSION = 19`。
  - [layout.tsx](../src/app/layout.tsx) 保留三大可折叠领域分组，「求职与投递」收敛为唯一入口「求职投递」（`/career`），挂载轻量占位壳 [career-page.tsx](../src/features/career/career-page.tsx)；[archive.rs](../src-tauri/src/exporter/archive.rs) 保留 `serde_json::Map` 循环重构以规避宏递归上限。
  - 同步修订 [PRD.md](./PRD.md)、[PLAN.md](./PLAN.md) 与 [LEARNING.md](./LEARNING.md)，后续从 `I2`（`020_job_applications.sql`）起按原子步骤推进。

## 2026-12-29 — I2–I6：求职投递 ⇄ 项目管理 ⇄ 知识库面经一站式打通

- **I2（数据库增量迁移 `020`）**：新增不可变迁移 [020_job_applications.sql](../src-tauri/src/db/migrations/020_job_applications.sql)（`job_applications`、`job_application_projects`、`job_interview_rounds`，带 `WHERE note_id IS NOT NULL` 部分索引），同步登记 [migrations.rs](../src-tauri/src/db/migrations.rs)（`LATEST_VERSION = 20`）、[backup.rs](../src-tauri/src/db/backup.rs) 与 [archive.rs](../src-tauri/src/exporter/archive.rs)；新增 `migration_020_adds_career_tables_and_preserves_kb_notes` 单测验证无损升级、删简历版本仅置空 `variant_id`、删项目级联清理关联行、删笔记仅置空 `note_id` 与删投递保留知识库面经。
- **I3（领域模型、服务层与既有联动）**：新增 [domain/career.rs](../src-tauri/src/domain/career.rs) 与 [career_service.rs](../src-tauri/src/services/career_service.rs)，实现投递 CRUD、项目与简历描述版本绑定（`COALESCE` 三层回退）、多轮面试 CRUD、`create_round_interview_note` 单事务四步联动（查找/创建根目录 `面经` → 新建模板笔记并索引 → 回写 `note_id` → 为投递关联项目批量 `INSERT OR IGNORE` `references_note`）、绑定已有笔记/解绑与按项目反查投递；同步扩展 [event.rs](../src-tauri/src/domain/event.rs)、[search_indexer.rs](../src-tauri/src/services/search_indexer.rs)、[search_service.rs](../src-tauri/src/services/search_service.rs)（`job_application` 增量同步与全量重建）、[domain/link.rs](../src-tauri/src/domain/link.rs) 与 [link_service.rs](../src-tauri/src/services/link_service.rs)（`interview_rounds` 反向引用）、[asset_service.rs](../src-tauri/src/services/asset_service.rs)（保护 `jd_md` / `notes_md` 图片引用）。
- **I4（极薄 Commands 与类型绑定）**：新增 [commands/career.rs](../src-tauri/src/commands/career.rs) 暴露 13 个异步命令并接入 [lib.rs](../src-tauri/src/lib.rs)（`AppState::career` + `collect_commands![]`），运行 `export_bindings` 自动刷新 [src/bindings.ts](../src/bindings.ts)；补齐 [labels.ts](../src/lib/labels.ts)、[query-keys.ts](../src/lib/query-keys.ts) 与 [command-palette.tsx](../src/components/command-palette/command-palette.tsx) 的全局搜索直达 `/career?app=<id>`。
- **I5（`/career` 主视图与双视图）**：新增 [career-labels.ts](../src/features/career/career-labels.ts)、[api.ts](../src/features/career/api.ts)、[create-application-dialog.tsx](../src/features/career/create-application-dialog.tsx) 并替换 [career-page.tsx](../src/features/career/career-page.tsx)，落地顶部统计筛选胶囊、关键词防抖搜索、`Select` 状态/渠道筛选、「列表 / 状态看板」双视图切换（本地持久化）、行内与卡片快捷流转、以及带 `data-quick-create`（响应 `Ctrl/Cmd + N`）的一步新建投递弹窗（含勾选关联项目）。
- **I6（投递详情作战抽屉与三处双向打通）**：
  - [resume-jd-dialog.tsx](../src/features/projects/resume-jd-dialog.tsx) 新增可选 `initialTargetRole` 与 `initialJdText`，支持弹窗打开边沿自动预填投递岗位与 JD；
  - 新增 [application-drawer.tsx](../src/features/career/application-drawer.tsx)、[application-projects-panel.tsx](../src/features/career/application-projects-panel.tsx) 与 [application-rounds-panel.tsx](../src/features/career/application-rounds-panel.tsx)，接入 `useAutoSave` 三层防丢保存（含 `MarkdownEditor` 相对路径贴图）、关联项目版本切换/展开预览/复制/按本岗 JD 改写并自动绑定新变体/跳项目面试备战页、快捷多轮面试时间线与一键新建/关联/解绑知识库面经；
  - [project-resume-section.tsx](../src/features/projects/project-resume-section.tsx) 底部补齐项目反查关联投递列表；[note-backlinks-panel.tsx](../src/features/links/note-backlinks-panel.tsx) 补齐「关联面试轮次」反向引用分组（使用 `round_id` 作为唯一行 key）。
- **验证与说明**：零新增第三方依赖，未触碰既有无关未提交改动。`pnpm lint`（0 错 0 警）、`pnpm build`（`tsc --noEmit && vite build`，4673 modules）、`cargo fmt --check`、`cargo clippy --all-targets -- -D warnings` 全部退出码 `0`；全量 `cargo test --lib` 为 **113 passed; 1 failed; 1 ignored**，唯一失败项为基线既有的无关未提交改动断言 `services::ai_service::tests::extracts_message_content_and_passes_through_upstream_errors`（`src/services/ai_service.rs:661`）。真实桌面 GUI 端到端手测留待实机确认。

## 2026-12-29 — F7.3：从引文返回当前报告

- [资料研究页](../src/features/research/research-page.tsx#L28)使用地址中的 `report` 读取当前报告。切换报告时更新当前历史记录，从文章返回或刷新时按同一编号读取。
- 独立 Windows 桌面实例加载本次前端生产构建，使用已有的 `glm-5.3-flash` 报告。全馆研究 11 处和多篇比较 7 处引文均定位到对应原文，点击「返回报告」后均保留原报告及全部引文。两份报告分别刷新页面后仍可读取。`pnpm typecheck`、`pnpm lint`、`pnpm build` 均通过。
