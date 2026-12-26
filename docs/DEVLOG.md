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
