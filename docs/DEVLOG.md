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
