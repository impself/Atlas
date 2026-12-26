# Atlas 产品需求文档（PRD v0.1）

| 字段 | 内容 |
| :--- | :--- |
| **项目名称** | Atlas（个人发展与项目资产管理工具） |
| **文档版本** | v0.1 MVP（第一性原理与开源对标修订基线） |
| **产品形态** | Local-first 跨平台桌面应用（Windows / macOS / Linux） |
| **更新日期** | 2026-12-25 |

---

## 1. 产品背景与核心目标

### 1.1 解决的核心痛点
传统 Markdown 笔记软件本质是**平铺文档驱动（Document-centric）**，而重度表单管理软件又因**录入摩擦力过高**难以坚持，在管理个人项目与长期技术成长时存在三大结构性痛点：
1. **资产散落与高摩擦弃用**：排错正焦头烂额时没空找文件夹或填繁琐审批单，随手记在杂乱文档里又写完即吃灰，极难二次复用。
2. **缺乏跨项目技术栈聚合与短词精准检索**：面对半年后重复出现的技术报错（如 `"Go 内存"`、`"Rust 锁"` 或特殊报错符号），无法按技术栈及别名一键调出所有历史项目的排错记录。
3. **日常实战与职业回报脱节**：日常解决了大量棘手 Bug、做了关键架构取舍，但在写简历、准备面试或阶段复盘时仍需对着空白文档从头回忆提炼 STAR 案例。

### 1.2 核心定位与设计原则
从“平铺文档”转向**“低摩擦捕获 → 渐进式结构化实体 → 职业资产转化闭环”**：
- **本地优先、完整自持**：本地 SQLite 数据库配合内容寻址 `$APPDATA/assets/` 图片目录作为唯一数据源（Single Source of Truth），离线零延迟、分级自动热备、支持含图片的 `.zip` 完整归档迁移与无损导出标准 Markdown。
- **渐进式结构化沉淀（Progressive Structuring）**：支持单框极速记下 `open` 问题单与报错截图，事后渐进补全根因与解法，并支持从高价值踩坑/ADR **一键提炼为 STAR 简历收获草稿**。
- **纯净 Markdown 单一真源（SSOT）与演进底座**：所有富文本字段统一采用 **Tiptap v3 + `@tiptap/markdown`** 双向读写干净的 GFM Markdown（`*_md`），无私有 JSON 双写漂移；底层预留通用有向图关联表 `entity_links` 与 `DomainEvent` 钩子，后续接入可视化 DAG 成长路线图与本地 MCP Server 无需重构主表。

### 1.3 版本规划与本期范围（Scope）

| 版本 | 定位 | 范围摘要 |
| :--- | :--- | :--- |
| **v0.1（本期）** | **项目与工程资产闭环** | 项目工作台、渐进式踩坑库（项目内+全局）、轻量 MADR 架构决策、STAR 收获（含从踩坑/ADR 一键提炼）、带别名的技术栈词典、无污染本地图片粘贴、Token 级全局瞬搜、Markdown/简历导出、分级热备与 `.zip` 整包安全恢复。 |
| v0.2 | 系统级零摩擦日常流 | 系统全局快捷键悬浮窗随时捕获碎片流、独立长期技术笔记库、日常碎片一键升华为踩坑/ADR/笔记。 |
| v0.3 | 可视化 DAG 成长路线 | 基于 React Flow + `entity_links` 多父有向无环图（DAG）的成长路线图，自动挂载关联项目与踩坑作为掌握证据。 |
| v0.4+ | 多端同步与本地 AI/MCP | WebDAV/Git/S3 同步、本地向量检索（`sqlite-vec`）、本地 MCP Server（供外部 Coding Agent 直接读写踩坑库）与 AI 周报复盘。 |

---

## 2. 信息架构与全局交互规范

### 2.1 三段式工作台布局
采用克制、高信息密度的桌面端风格（参考 Linear / Raycast）：
1. **左侧固定导航栏（220px，支持 `Cmd/Ctrl + \` 折叠）**：
   - 顶部：`Cmd/Ctrl + K` 全局搜索与快捷命令触发入口。
   - 一级导航：`项目档案`、`全局踩坑库`、`技术栈词典`。
   - 快捷列表：进行中（`active`）/ 置顶项目直达。
   - 底部：`数据备份与设置`。
2. **主内容区（自适应宽度）**：承载项目列表、项目工作台 Tab 内容、全局踩坑库或技术栈词典。
3. **右侧分栏 / 滑出抽屉**：点击踩坑记录、ADR 卡片、收获条目或技术栈实战证据时在右侧浏览与编辑，保持左侧列表上下文不丢失。

### 2.2 核心交互准则
- **三层防丢零保存按钮**：所有表单与编辑区防抖 500ms 自动落盘 SQLite；在①切换条目、②关闭抽屉/卸载组件、③**关闭桌面应用窗口（`onCloseRequested` 拦截）**三类边界强制 flush 全部挂起改动，右上角展示轻量化状态（`保存中` / `已保存`）。
- **键盘优先与极速捕获**：`Cmd/Ctrl + K` 全局搜索与命令、`Cmd/Ctrl + N` 当前上下文极速新建、`Esc` 关闭弹窗或抽屉。
- **无污染本地贴图**：在富文本编辑区直接 `Cmd/Ctrl + V` 粘贴截图，后端按 SHA-256 哈希去重存入 `$APPDATA/assets/<hash>.<ext>`；数据库与编辑器模型层仅存相对路径 `assets/<hash>.<ext>`，视图层动态解析渲染。

---

## 3. 功能需求详述（v0.1）

### 3.1 项目档案与工作台（Project Hub）`[P0]`

**项目列表页**
- 支持「卡片网格」与「紧凑列表」两种视图切换，支持项目置顶（`pinned`）。
- 支持按状态（`idea` / `active` / `shipped` / `maintenance` / `archived`）、定位（`personal` / `work` / `opensource` / `learning`）及关联技术栈组合筛选，支持按最近更新或创建时间排序。
- 卡片展示：项目名称、状态徽章、一句话简介、核心技术栈 Chips（最多显示 5 个 + 折叠数）、资产统计（踩坑数 / 决策数 / 收获数）。

**项目工作台（详情页）**
- **顶部头栏**：项目名内联编辑、状态下拉切换、GitHub/Demo 外链跳转（调用系统默认浏览器）、本地仓库路径快捷复制/打开、右上角「导出 Markdown」按钮。
- **技术栈绑定条**：横向展示已绑定的 `Skill` 标签（支持简短角色备注，如 `Rust · 本地后端`）；点击 `+` 可模糊搜索已有技能（**同时匹配技能名与别名 `aliases`**），无匹配项时回车直接创建并绑定。
- **四个平级 Tab**：`概览`、`踩坑库`、`架构决策 (ADR)`、`收获与里程碑`。

**概览 Tab**
- **结构化元信息**：起止日期、项目定位、线上仓库地址（`repo_url`）、**本地代码目录（`local_repo_path`，可选）**、Demo 地址（`demo_url`）、一句话简介（`summary`）。
- **架构与目标编辑区**：Tiptap v3 块级富文本编辑器（`@tiptap/markdown`），支持标准 Markdown 快捷键、表格、代码块语法高亮与截图粘贴，持久化唯一权威字段 `overview_md`。

### 3.2 渐进式结构化踩坑库（Pitfall Log）`[P0]`

**数据结构**
- **核心属性**：标题、所属项目（`project_id` 允许为 `NULL`，支持无归属项目的独立排错记录）、解决状态（`open` / `workaround` / `solved`）、严重度（`low` / `medium` / `high`）、关联技术栈（多对多）、**参考链接/代码锚点（`reference_url`，可选，如 Commit / PR / Issue URL）**、创建时间与解决时间（`resolved_at`，状态切为 `solved` 时自动记录）。
- **渐进式三段正文（均存储干净 GFM Markdown，支持代码块与粘贴截图）**：
  1. `现象与报错（symptom_md）`：报错日志、复现条件、截图（创建时可仅填标题与现象，甚至仅填标题立刻创建 `open` 单）。
  2. `根因分析（root_cause_md）`：底层原因定位（`open` 状态下允许为空，折叠/弱化展示，定位后补全）。
  3. `解决方案（solution_md）`：修复步骤、关键代码片段或临时绕过手段（解决后补全）。

**双入口与价值转化交互**
- **极速新建**：项目内或 `Cmd/Ctrl + K` 输入标题（及可选技术栈）回车即可 3 秒建好 `open` 踩坑单，零必填长表单阻塞。
- **项目内踩坑 Tab**：左列表 + 右抽屉分栏编辑，支持列表内一键切换解决状态。
- **全局踩坑库（一级导航）**：跨项目汇总全部踩坑记录，支持按技术栈、解决状态、严重度、所属项目组合过滤，点击展开完整解法或一键跳回所属项目。
- **一键提炼 STAR 草稿**：在任意踩坑详情抽屉提供「提炼为 STAR 收获」按钮，自动将该项目的简介 + 踩坑现象带入 `Situation / Task`、将根因与解法带入 `Action` 并在当前项目下新建一条待润色 `STAR` 收获卡片（无所属项目时提示选择目标项目）。

### 3.3 架构决策（轻量 MADR）与收获沉淀（Harvest）`[P0]`

**轻量架构决策（ADR，吸收 MADR 标准精髓）**
- 按决策日期倒序卡片流，支持状态标记（`proposed` / `accepted` / `superseded`）；当标记为 `superseded` 时，支持关联指向**替代它的新决策（`superseded_by_id`）**并可点击跳转。
- 固定四段精炼表单（均存 `*_md`）+ 决策日期：
  1. `面临抉择与约束 (context_md)`：业务/工程背景与硬约束。
  2. `考虑过的备选方案 (alternatives_md)`：当时对比过的方案列表（允许简短要点，防止半年后忘记曾评估过什么）。
  3. `最终选择 (choice_md)`：拍板采纳的方案。
  4. `权衡理由与代价 (rationale_md)`：选它的决定性理由，以及接受的负面代价/妥协（Trade-offs & Consequences）。
- 同样支持从高价值 ADR 一键「提炼为 STAR 收获草稿」。

**收获与里程碑（Harvest）**
- 支持三种类型：`star`（STAR 亮点卡片）、`milestone`（阶段里程碑）、`reflection`（通用复盘）。
- `star` 模式下提供四个独立紧凑编辑框（对应强类型数据库列，支持轻量 Markdown 格式）：
  - `S - 背景与目标 (star_situation_md)`
  - `T - 核心挑战与难点 (star_task_md)`
  - `A - 关键技术行动 (star_action_md)`
  - `R - 量化结果与影响 (star_result_md)`
- `milestone` / `reflection` 模式使用统一的正文编辑区 `content_md`。

### 3.4 技术栈词典（Skill Registry）`[P1]`
- 按分类（`frontend` / `backend` / `database` / `infra` / `ai` / `desktop` / `tool` / `other`）分组展示全部技术栈，包含名称（大小写不敏感唯一）、**别名列表（`aliases_json`，如 `["pg", "postgres"]`）**、分类、自定义标签色、熟练度（`wishlist` / `learning` / `practicing` / `proficient`）。
- **实战证据反查**：点击任意技术栈，右侧抽屉聚合展示使用该技术栈的**全部项目**与**全部踩坑记录**。
- **治理与防复发合并**：支持重命名、别名管理与**事务化技能合并**（例如将 `Postgres` 合并至 `PostgreSQL`：在同一事务内迁移全部 `project_skills` 与 `pitfall_skills` 关联、**自动把 `"Postgres"` 及其原有别名并入 `PostgreSQL` 的 `aliases_json`**、同步更新 `search_fts` 并删除冗余实体，杜绝后续输入 `Postgres` 时再次重复创建）。

### 3.5 全局瞬搜与命令面板（Command Palette）`[P0]`
- `Cmd/Ctrl + K` 随时呼出，统一跨 5 类实体检索：**项目、踩坑、ADR、Harvest 与技术栈（含别名）**。
- **Token 级混合检索策略**：
  - 将查询串按空白符切分为多个查询词（Tokens）：
    - `token.chars().count() >= 3`：走 `search_fts` FTS5 `trigram` `MATCH`（双引号安全转义包裹）；
    - `token.chars().count() < 3`：自动在同一 `search_fts` 归一化窄表上走转义后的 `LIKE '%...%' ESCAPE '\'` 子串匹配；
  - 所有 Token 取交集过滤，按标题命中优先及更新时间排序，并返回匹配片段高亮（完美覆盖 `"锁"`、`"Go"`、`"Go 内存"`、`"Rust 锁"`、`"100%"` 及长串报错栈）。
- 支持键盘上下选择、回车直达对应项目的目标 Tab 并自动打开右侧详情抽屉；支持快捷动作命令（新建项目、极速记一条踩坑、立即创建备份、切换明暗主题）。

### 3.6 导出、备份与安全恢复（Export & Data Safety）`[P0]`

**单项目 Markdown 导出**
- **完整档案模式**：导出含 YAML Frontmatter、项目简介、技术栈表、概览、ADR（含备选方案与权衡）、踩坑清单与收获的 `.md` 文件；当文档引用了本地 `assets/` 图片时，支持连同引用的图片子集一并导出到目标文件夹（保持 `assets/<hash>.<ext>` 相对路径在任意外部 Markdown 阅读器中开箱即显示）。
- **简历素材模式**：自动提炼项目简介、周期、核心技术栈与全部 `STAR` 亮点卡片，生成可直接粘贴进简历的精炼 Markdown，支持实时预览、一键复制剪贴板或导出 `.md`。

**分级热备、整包归档与内置安全恢复**
- **分级自动热备**：
  - `daily` 快照：启动时检查当日是否已有 `daily` 备份；若无，通过 SQLite Online Backup API 在 `$APPDATA/backups/daily/` 生成快照，滚动保留最近 **14 份**。
  - `pre-migration` 强备：**仅当数据库已存在旧版表且检测到待执行迁移（`pending_migrations > 0`）时**，在迁移前于 `$APPDATA/backups/pre-migration/` 创建快照，独立保留最近 **5 份**（不被日常启动挤占）。
- **内置 WAL 安全恢复与整包 `.zip` 迁移**：
  - 设置页支持从任意本地快照**一键安全恢复**（后端自动排空关闭连接池 → 清理残留 `-wal` 与 `-shm` 锁文件 → 原子替换 `.db` → 重新打开连接池，彻底规避手动覆盖 WAL 库导致的数据损坏）。
  - 支持一键导出/导入 **`.zip` 全量归档包（完整包含 `atlas.db` + `assets/` 全部本地截图）**，以及导出可读全量 JSON 归档、一键重建 FTS 搜索索引、**一键扫描并清理未被引用的孤儿图片资源**、打开本地数据目录。

---

## 4. 核心数据模型概要（SQLite v0.1）

| 表名 | 职责说明与核心字段设计 |
| :--- | :--- |
| `projects` | 项目主表（UUIDv7 主键、状态、定位、置顶、周期、`repo_url`、`local_repo_path`、`demo_url`、`summary`、单一真源 `overview_md`、UTC 时间戳） |
| `skills` | 技术栈词典表（UUIDv7 主键、唯一 `name`、`aliases_json`、分类、色值、熟练度；不设单父 `parent_id`） |
| `project_skills` | 项目与技能多对多关联表（联合主键 + `role_note` + `sort_order`，级联删除） |
| `pitfalls` | 渐进式踩坑主表（UUIDv7 主键、可空 `project_id`、状态、严重度、`symptom_md`、`root_cause_md`、`solution_md`、`reference_url`、`resolved_at`） |
| `pitfall_skills` | 踩坑与技能多对多关联表（联合主键，级联删除） |
| `decisions` | 轻量 MADR 架构决策表（UUIDv7 主键、`project_id`、状态、决策日期、`context_md`、`alternatives_md`、`choice_md`、`rationale_md`、可空自引用 `superseded_by_id`） |
| `harvests` | 收获与 STAR 卡片表（UUIDv7 主键、`project_id`、类型、标题、`content_md`、强类型四列 `star_situation_md / star_task_md / star_action_md / star_result_md`） |
| `entity_links` | 通用有向图/双向链接表（`source_type`, `source_id`, `target_type`, `target_id`, `relation_type`；支撑跨实体引用及 v0.3 多父 DAG 技能成长路线图） |
| `search_fts` | FTS5 `trigram` 归一化虚拟表（`entity_type UNINDEXED`, `entity_id UNINDEXED`, `project_id UNINDEXED`, `title`, `body`；在业务写事务中由 `SearchIndexer` 同步维护） |

---

## 5. 非功能性需求与扩展预留

- **性能目标**：冷启动 `< 1.0s`；本地列表与详情读写 `< 20ms`；10,000 条规模内 Token 级混合全局检索 `< 50ms`。
- **并发与一致性**：`r2d2_sqlite` 连接统一开启 `busy_timeout = 5000ms`、`WAL`、`synchronous = NORMAL` 与 `foreign_keys = ON`；主键统一 **UUIDv7**；业务写操作与 `search_fts` 更新必须在单事务内完成。
- **桌面安全边界**：严格启用 CSP（限定 `img-src` 放行 `asset:` / `http://asset.localhost`）并将 `assetProtocol` scope 锁死在 `$APPDATA/assets/**`，遵循 Tauri v2 Capabilities 最小权限原则。
- **AI 与 MCP 演进预留**：全库纯净 GFM Markdown 单一真源，Rust `services` 层写操作统一派发 `DomainEvent` 钩子，后期挂载本地 MCP Server 或 `sqlite-vec` 向量索引零主表改造、零双格式冲突。
