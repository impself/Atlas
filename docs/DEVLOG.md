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
