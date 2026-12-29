# Atlas 伴学笔记（LEARNING）

> **定位**：单一文件、持续积累的学习笔记。每个原子步骤交付时，把回复里的「🦀 Rust 实战伴学导读」同步整理到这里，按**机制主题**归档（不按步骤流水），并链接真实代码行号，保证日后回看不必翻聊天记录。
>
> **与 [DEVLOG.md](./DEVLOG.md) 的分工**：DEVLOG 回答「做了什么、为什么这样决策、怎么验证的」；本文档回答「这段代码怎么读、语言和框架为什么强制这样写、出了问题怎么排查」。
>
> **标记约定**：⭐ 必须理解的核心｜◇ 暂时不用深究，知道有这回事即可。每节末尾有「自测」，回看时先遮住答案作答。
>
> **追加方式**：在对应主题章节下新增小节，标题末尾注明来源步骤（如 `### 5.6 事务与 RAII — Step 1.4a`）；出现新主题时新增一级章节。本文件单一积累，不要新建其它笔记文件。

## 目录

1. [依赖与构建](#1-依赖与构建)
2. [Rust 语言机制](#2-rust-语言机制)
3. [Tauri 安全模型](#3-tauri-安全模型)
4. [工程方法](#4-工程方法)
5. [SQLite 与 rusqlite](#5-sqlite-与-rusqlite)
6. [项目分层](#6-项目分层)

---

## 1. 依赖与构建

对应代码：`src-tauri/Cargo.toml`

### 1.1 ⭐ 版本约束的三种写法 — Step 1.1b

`Cargo.toml` 里的 `version = "..."` 写的是一个**范围**，不是精确版本；精确版本由自动生成的 `Cargo.lock` 锁定。

| 写法 | 实际含义 | 本项目例子 | 什么时候用 |
| :--- | :--- | :--- | :--- |
| `tauri = "2"` | `>=2.0.0` 且 `<3.0.0` | `tauri`、`uuid`、`thiserror` | 已到 1.0、按大版本迭代的库 |
| `rusqlite = "0.43"` | `>=0.43.0` 且 `<0.44.0`（0.x 只锁到小版本） | `rusqlite`、`r2d2_sqlite` | 还没到 1.0 的库（0.x 的小版本视为互不兼容） |
| `specta = "=2.0.0-rc.29"` | 只认这一个版本 | specta 三件套 | 预发布版、必须配套使用的库 |

TypeScript 对照：`"2"` 相当于 package.json 里的 `^2.0.0`；`"0.43"` 相当于 `^0.43.0`；`"=x"` 相当于不带 `^` 的精确版本。

**为什么预发布版必须用 `=`**：写成 `"2.0.0-rc.30"` 时 Cargo 仍把它当范围，允许自动升到 `rc.31`、`rc.32`。`tauri-specta` 的清单硬性要求同版本的 `specta`；只要它被单独升到下一个 rc，而我们显式锁着的 `specta` 没跟着变，两者就会错位并编译失败。三件套都用 `=` 才能保证永远配套。

### 1.2 ⭐ features：编译期开关 — Step 1.1b

`features = [...]` 让库只把需要的模块编进程序，类似按需引入，区别是发生在编译期。

| 本项目开关 | 作用 | 为什么开 |
| :--- | :--- | :--- |
| `tauri` 的 `protocol-asset` | 注册 `asset` 协议（让网页能显示本地图片） | AGENTS.md 要求；见 §3.3 |
| `rusqlite` 的 `bundled` | 把 SQLite 源码直接编进程序 | 用户机器无需另装 SQLite |
| `rusqlite` 的 `backup` | 启用在线备份接口（`Connection::backup`） | 分级热备要用 |
| `uuid` 的 `v7` / `serde` | 启用 UUIDv7 生成、可序列化 | 主键统一 UUIDv7 |
| `zip` 的 `default-features = false` + `deflate` | 关掉默认特性，只留 deflate | 默认特性会带进 zstd / bzip2 / lzma / xz / aes，备份归档用不到 |

特性开关只影响"编什么"，**不决定能访问什么**。安全相关的放行范围永远看配置（见 §3）。

### 1.3 ⭐ "依赖图里出现两份 crate"是怎么发生的 — Step 1.1b

`rusqlite` 最新是 0.44，但 `r2d2_sqlite 0.38` 和 `rusqlite_migration 2.9` 都依赖 0.43。如果照"最新版"写 `rusqlite = "0.44"`，Cargo 会把 0.44 和 0.43 **两份都下载**。

后果不是"多占点空间"，而是编译失败：`r2d2_sqlite` 的连接池交出来的是「0.43 版 rusqlite」的 `Connection`，而我们代码里写的 `rusqlite::Connection` 是「0.44 版」的。在 Rust 眼里这是**两个不同的类型**——类型名相同不算数，要看来自哪个 crate 的哪个版本。

- 排查命令：`cargo tree -d` 列出图中重复的 crate；`cargo tree -i rusqlite` 查看谁依赖了它。
- 原则：一组互相依赖的库，以**依赖链上共同要求的版本**为准，而不是各自的最新版。

### 1.4 ⭐ MSRV 与 resolver 3：Cargo 如何避开"要求更新的 rustc" — Step 1.1b

- **MSRV** = 一个 crate 声明的"最低可用的 rustc 版本"，写在它清单的 `rust-version` 字段里。
- 本机是 `rustc 1.96.1`，而部分上游 crate 的新版本要求 1.97（例如 `cargo-platform 0.3.5`）。
- 项目的 `edition = "2024"` + `rust-version = "1.96"` 启用了 Cargo 的 **resolver 3**：解析依赖时优先选与本机 rustc 兼容的版本。`Cargo.lock` 里 `cargo-platform` 自动定在 0.3.3 就是它的效果。
- 遇到报错 `package X cannot be built because it requires rustc 1.97` 时：不要直接升级工具链，先用 `cargo tree -i X` 看是谁引入的，再用 `cargo update -p X --precise <兼容版本>` 固定到旧版。

◇ 暂时不用深究：resolver 1 / 2 / 3 的完整差异。

### 1.5 ⭐ 前端的同类问题：peer 依赖要求同版本 — Step 1.1b

Tiptap 各包的 `peerDependencies` 是**精确同版本**（如 `"@tiptap/core": "3.35.3"`）。只要有一个包被单独升级，pnpm 就会报 peer 冲突。所以 Tiptap 全家 9 个包用 `pnpm add -E` 精确安装，`package.json` 里没有 `^`。这与 specta 三件套用 `=` 锁定是同一个道理。

**自测（§1）**

1. `specta` 为什么不能写成 `"2.0.0-rc.29"`？
2. 两个 crate 版本不同但类型名相同，Rust 认为是同一个类型吗？
3. `cargo tree -d` 输出为空，说明什么？

<details><summary>答案</summary>

1. 不带 `=` 的写法是范围，Cargo 可以单独把它升到更新的 rc，与 `tauri-specta` 失去配套。
2. 不是。类型由"crate + 版本 + 类型名"共同决定，跨版本传值会编译失败。
3. 依赖图里没有同一个 crate 的多个版本并存。

</details>

---

## 2. Rust 语言机制

### 2.1 ⭐ Builder 链：把配置写成一条链 — Step 1.1b

对应代码：`src-tauri/src/lib.rs:49-60`

```rust
tauri::Builder::default()
    .plugin(tauri_plugin_dialog::init())
    .plugin(tauri_plugin_opener::init())
    .run(tauri::generate_context!())
```

| 片段 | 含义 | TypeScript 对照 |
| :--- | :--- | :--- |
| `tauri::Builder::default()` | 新建一个"默认配置的应用构建器" | `tauri.Builder.default()`。`::` 是路径分隔符：crate 名 `::` 类型 `::` 关联函数 |
| `.plugin(x)` | 把插件装进构建器，并**返回自身**，所以能继续链下去 | Vite 的 `plugins: [react(), tailwindcss()]`，或 Express 的 `app.use()` |
| `tauri_plugin_dialog::init()` | 构造一个插件对象（一组后端命令 + 初始化钩子） | `createPlugin({ name, setup })` |
| `.run(ctx)` | 按配置构建并启动事件循环，窗口关闭后才返回 | `app.listen(1420)` |

### 2.2 ⭐ `Result<T, E>`：把"可能失败"写进类型 — Step 1.1b

对应代码：`src-tauri/src/lib.rs:48` 的 `pub fn run() -> tauri::Result<()>`

- `tauri::Result<()>` 等于 `Result<(), tauri::Error>`：要么 `Ok(())` 成功，要么 `Err(错误)`。`()` 读作 unit，表示"没有值"，类似 `void`。
- TypeScript 对照：`type Result<T, E> = { ok: true; value: T } | { ok: false; error: E }`。区别在于 `throw` 可以被调用方无视，而 Rust 的错误是**返回值的一部分**，不处理 `Err` 就拿不到 `T`，编译器不允许漏掉。
- `?` 运算符（后续 services 层会大量出现）：`let x = may_fail()?;` 表示"成功就取出值继续，失败就把错误原样返回给上一层"。
- 项目规矩（AGENTS.md 4.3）：生产代码禁止 `.unwrap()` / `.expect()` / `panic!()`，统一返回 `Result<T, AppError>`。

### 2.3 ⭐ `if let`：从枚举里取出错误 — Step 1.1b

对应代码：`src-tauri/src/main.rs:4`

```rust
if let Err(err) = atlas_lib::run() {
    eprintln!("failed to run Atlas desktop application: {err}");
    std::process::exit(1);
}
```

- `if let Err(err) = 表达式`：如果返回值是 `Err` 这个变体，就把里面的错误取出并命名为 `err`；是 `Ok` 则整段跳过。相当于 `if (result.ok === false) { const err = result.error; ... }`。
- `eprintln!` 向标准错误输出；`{err}` 是内嵌变量的格式化占位符。
- `std::process::exit(1)` 以非零退出码结束进程，告诉操作系统"启动失败"。
- 结尾带 `!` 的是**宏**（编译期展开的代码生成），不是普通函数。`println!`、`assert_eq!`、`generate_context!` 都是。
- 这段代码是"启动冒烟"能下结论的依据：运行时插件或权限解析失败时 `run()` 走 `Err` 分支，进程立即退出；**进程存活 = 解析成功**。

### 2.4 ⭐ 插件注册与 capabilities 必须成对 — Step 1.1b

对应代码：`src-tauri/src/lib.rs:52-53` 与 `src-tauri/capabilities/default.json:6`

| `.plugin()` 注册 | capabilities 授权 | 结果 |
| :--- | :--- | :--- |
| ✓ | ✓ | 调用成功 |
| ✗ | ✓ | 调用报 `Command dialog.open not found` |
| ✓ | ✗ | 调用报 `dialog.open not allowed` |
| ✗ | ✗ | 同第二行 |

- **编译期**：tauri-build 校验权限标识符是否存在，写错时 `cargo test` 直接报错。
- **运行期**：`Builder::build()` 解析 capabilities 并注入 IPC 层，失败则 `run()` 返回 `Err`。
- 排查口诀：`not allowed` 查 capabilities，`not found` 查 `lib.rs` 有没有 `.plugin(...)`。

### 2.5 ⭐ 模块树：文件路径就是代码路径 — Step 1.2a

Rust 用**模块**组织代码，模块路径和目录结构一一对应：

```text
src/lib.rs                      pub mod db;          → 根模块下的 db
src/db/mod.rs                   pub mod migrations;  → db::migrations（mod.rs 是一个目录的入口文件）
src/db/migrations.rs                                 → db::migrations 的代码本体
src/db/migrations/001_core_tables.sql                 → 普通文件，不是模块，由 include_str! 读取
```

- `mod x;` 声明模块；前缀 `pub` 表示对外可见，类似 TypeScript 的 `export`。私有模块里如果有从未被使用的函数，编译器会报 `dead_code` 警告，而本项目 `clippy -D warnings` 会把警告升级成错误，所以这里用 `pub mod`。
- 测试里的 `use super::all;`：`super` 指"上一级模块"，相当于 `import { all } from '../migrations'`。
- `use` 只是把某个路径引入当前作用域，不产生任何副作用。

### 2.6 ⭐ `include_str!`：编译期把文件嵌进程序 — Step 1.2a

对应代码：`src-tauri/src/db/migrations.rs:13`

```rust
M::up(include_str!("migrations/001_core_tables.sql"))
```

- 编译时把这个 SQL 文件的内容当作字符串字面量放进去，路径相对于**当前源码文件**所在目录。
- 结果：发布出去的可执行文件自带全部迁移脚本，不依赖磁盘上有没有 `.sql` 文件；文件不存在时直接编译失败，而不是等到运行时才出错。
- TypeScript 对照：Vite 里的 `import sql from './001.sql?raw'`。

### 2.7 ⭐ `#[cfg(test)]`：测试代码不进发布包 — Step 1.2a

对应代码：`src-tauri/src/db/migrations.rs:18`

`#[cfg(test)] mod tests { ... }` 表示"这段代码只在跑 `cargo test` 时才编译"。发布构建里完全不存在测试代码，所以测试里可以放心用 `.unwrap()` / `.expect()`：项目"生产代码禁止 unwrap"的规矩管不到这里，因为测试失败本来就应该直接报错并指出位置。

以 `#` 开头、写在方括号里的 `#[...]` 叫**属性**，是给编译器的附加指令；`#[test]` 标记"这是一个测试函数"。

### 2.8 ⭐ `matches!` 与守卫条件：判断"是不是这个变体" — Step 1.2a

对应代码：`src-tauri/src/db/migrations.rs:57`

```rust
matches!(err, rusqlite::Error::SqliteFailure(e, _) if e.code == ErrorCode::ConstraintViolation)
```

- `matches!(值, 模式)` 是一个返回 `bool` 的宏：值符合模式即为 `true`。
- `SqliteFailure(e, _)` 是在解构枚举的某个变体：第一个字段取名为 `e`，`_` 表示"不关心第二个字段"。
- `if e.code == ...` 是**守卫条件**，即模式匹配之后额外再判一次。
- TypeScript 对照：`err.kind === 'SqliteFailure' && err.error.code === 'ConstraintViolation'`。

写这个测试时踩过的坑：一开始把 `ErrorCode` 放在了第二个位置，编译器直接报"期望 `Option<String>`，找到 `ErrorCode`"。编译器按变体的字段顺序逐一核对，这类位置错误带不到运行时。

### 2.9 ⭐ `Send` 与 `Sync`：类型能不能跨线程 — Step 1.2c

- `Send`：值可以**移动**到另一个线程；`Sync`：值的**引用**可以被多个线程同时持有。
- 它们是两个"标记 trait"（没有方法，只向编译器声明能力），由编译器根据类型的组成自动推导：所有字段都满足，整个结构体就满足。
- 为什么关心：Tauri 的 `State`（全局共享状态）要求 `Send + Sync`。测试 `db_can_be_shared_across_threads` 用 `fn assert_send_sync<T: Send + Sync>() {}` 在**编译期**断言这一点，不满足就编译失败。
- TypeScript 对照：JS 是单线程，没有对应概念；可以理解为"编译器替你做了一遍线程安全审查"。`r2d2::Pool` 内部用锁保护连接列表，所以它满足 `Sync`。

### 2.10 ⭐ thiserror：用派生宏写错误类型 — Step 1.2c

对应代码：`src-tauri/src/db/mod.rs` 的 `DbError`

```rust
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    #[error("SQLite 错误: {0}")]
    Sqlite(#[from] rusqlite::Error),
    // ...
}
```

- `#[derive(thiserror::Error)]` 自动生成"错误类型"的标准实现（可读文案、`std::error::Error`）；`#[error("...{0}")]` 写每种错误的文案，`{0}` 代表第一个字段。
- `#[from]` 自动生成 `From<rusqlite::Error> for DbError`。于是在返回 `Result<_, DbError>` 的函数里可以直接写 `?`，底层错误会被自动包装成对应变体。
- TypeScript 对照：自定义 `Error` 子类并在边界处包装 `cause`，区别是这里由编译器保证每种错误都有文案和包装路径。
- 一次定义、分层归并：`DbError` 只描述数据库层的失败方式；到 Step 1.4a 定义领域错误 `AppError` 时，同样用 `#[from]` 把它接进去，`?` 就能一路自动向上转换。

### 2.11 ⭐ RAII：资源跟着值一起释放 — Step 1.3a

- RAII（Resource Acquisition Is Initialization，"资源获取即初始化"）：资源的生命周期绑定在值上，值离开作用域时编译器自动调用它的 `Drop` 完成释放。
- 对应代码：`PooledConnection` 离开作用域自动归还连接；`Pool` 的最后一个持有者被 drop 时关闭全部连接；测试里必须先 `drop(db)` 才能删临时目录。
- TypeScript 对照：需要手写 `try / finally` 或 `using`；Rust 由编译器保证"离开作用域必释放"，不存在忘记 `close()` 的代码路径。这也是 Rust 没有 `finally` 仍然安全的原因。
- 事务遵循同一机制：`Transaction` 离开作用域时若没有 `commit`，会自动回滚（Step 1.4 会用到）。

### 2.12 ⭐ 生命周期：告诉编译器"借用来自哪里" — Step 1.4a

- 引用（`&str`、`&T`）都必须依附于某个存活着的值，**生命周期**就是这件事的标注。多数情况下编译器能自动推断（叫"生命周期省略"）：函数只有一个引用参数时，返回值里的引用默认来自它。
- 参数里有**多个**引用时，编译器无法推断返回值借用自哪一个，会报 `missing lifetime specifier`。写测试辅助函数 `fn doc(id: &str, title: &str, body: &str) -> SearchDoc<'_>` 时就撞上了它。
- 解法是给参数和返回值标注同一个生命周期名：`fn doc<'a>(id: &'a str, title: &'a str, body: &'a str) -> SearchDoc<'a>`，意思是"返回值与这三个参数活的一样久"。
- 这条规则的价值：返回值不可能引用一个已经失效的临时值，悬垂指针在编译期被消灭。TypeScript 没有对应概念，因为对象由垃圾回收器保活。

### 2.13 ⭐ serde 标签枚举：让错误"自带分类" — Step 1.4a

对应代码：`src-tauri/src/domain/error.rs`

```rust
#[derive(Debug, thiserror::Error, Serialize, specta::Type)]
#[serde(tag = "code", content = "message", rename_all = "snake_case")]
pub enum AppError { NotFound(String), Validation(String), /* ... */ }
```

- 序列化（`Serialize`）是把 Rust 值转成 JSON 的过程；`Deserialize` 反过来。`serde` 是做这件事的库，`specta` 则把类型信息导出成 TypeScript。
- `tag = "code"`：把变体名写进一个叫 `code` 的字段；`content = "message"`：变体携带的数据放进 `message` 字段；`rename_all = "snake_case"`：变体名转成小写下划线。结果是 `{"code":"not_found","message":"..."}`。
- 前端因此得到一个可穷举的联合类型：`switch (error.code) { case "not_found": ... }`，漏掉某个分支时 TypeScript 会报错。
- `specta::Type` 能读懂这些 serde 属性，所以 Rust 类型和 TS 类型保持一致，不需要手写一遍。

### 2.14 ⭐ 互斥锁：不要在持锁时调用外部代码 — Step 1.4a

对应代码：`src-tauri/src/domain/event.rs` 的 `EventBus::publish`

- `Mutex`（互斥锁）保证同一时刻只有一个线程访问数据：`lock()` 拿到锁，守卫（guard）离开作用域时自动解锁。
- 如果在持锁期间调用订阅者，而订阅者内部又调用 `publish` 去拿同一把锁，就会永远等下去（同一线程重复加锁即死锁）。所以这里先 `clone()` 出订阅者列表，锁随守卫释放，再逐个调用。
- 锁中毒（poisoned）：另一个线程在持锁时 panic，锁会被标记为"中毒"，`lock()` 返回 `Err`。生产代码禁止 `unwrap`，这里用 `unwrap_or_else(PoisonError::into_inner)` 接管数据：列表内容本身仍然有效。
- ◇ 暂时不用深究：`RwLock` 与 `Mutex` 的取舍、`Arc` 与 `Mutex` 为什么总是成对出现。

### 2.15 ⭐ `Option` 与 `Result`：把"可能没有"写进类型 — Step 1.4b

对应代码：`src-tauri/src/domain/project.rs`、`src-tauri/src/services/project_service.rs`

- `Option<T>`：要么有值（`Some(T)`），要么没有（`None`），对应 TS 的 `T | null`。`Result<T, E>`：要么成功，要么带着**原因**失败。
- 生产代码禁止 `unwrap()`，所以拆包要用"带默认值或带错误"的方式：

| 写法 | 含义 | 本步例子 |
| :--- | :--- | :--- |
| `opt.unwrap_or(默认值)` | 没有值就用默认值 | `input.status.unwrap_or(ProjectStatus::Idea)` |
| `opt.ok_or_else(\|\| 错误)?` | 没有值就返回这个错误 | `from_db(&s).ok_or_else(\|\| unknown_value(..))?` |
| `if let Some(x) = opt { .. }` | 有值才处理 | 事件订阅者里的分支 |

- `ProjectStatus::from_db` 返回 `Option` 而不是直接 panic：数据库里可能存在外部写入的未知字符串，遇到时应当"报一个说得清的错误"，而不是让程序崩溃或悄悄猜一个值。
- `create` 里的校验是同一种思路的变体：名称为空时 `return Err(AppError::Validation(..))`，TS 里类似提前 `throw`，区别是错误类型写在函数签名里。

### 2.16 ⭐ 枚举与数据库字符串的双向映射 — Step 1.4b

SQLite 没有枚举类型，列里存的是文本。每个枚举配两个函数：`as_str()` 写入时用，`from_db()` 读出时用，并各自有一条往返测试。这样映射关系集中在一处，不会散落在各条 SQL 里。

### 2.17 ⭐ `State<'_, T>`：共享状态的只读句柄 — Step 1.4c

对应代码：`src-tauri/src/commands/project.rs`、`src-tauri/src/lib.rs` 的 `AppState`

- 启动时 `app.manage(state)` 把一个值放进 Tauri 的"全局状态容器"。Command 在参数里写 `state: tauri::State<'_, AppState>`，`#[tauri::command]` 宏就会自动把它注入进来，相当于按参数类型完成的依赖注入。
- `State<'_, T>` 是智能指针：写 `state.projects` 时自动解引用到 `AppState` 的字段。`'_` 是省略的生命周期，表示"借用自本次调用"。
- 为什么不用全局变量：Tauri 在编译期要求状态类型满足 `Send + Sync`，多个 Command 并发访问时由类型系统保证安全；测试时也只需构造一个 `AppState` 传进去。
- TypeScript 对照：把依赖放在请求上下文 `ctx.state` 上，而不是模块级的 `let`。

**自测（§2）**

1. `.plugin()` 为什么要返回自身？
2. 进程启动后立刻退出且终端打印 `failed to run Atlas desktop application: ...`，最可能是哪一层出错？
3. 网页调用"保存文件对话框"报 `dialog.save not allowed`，改哪个文件？
4. 为什么 `migrations.rs` 里的测试可以用 `unwrap`？
5. `include_str!` 找不到文件时，是编译期报错还是运行期报错？
6. `Send` 和 `Sync` 分别表示什么能力？
7. `#[from]` 替你省掉了哪段代码？
8. 为什么 Rust 代码里几乎看不到 `close()` 或 `finally`？
9. 一个函数有两个引用参数并返回引用，为什么必须手写生命周期？
10. 为什么 `EventBus::publish` 要先把订阅者列表克隆一份？
11. `unwrap_or` 与 `ok_or_else` 分别在什么时候用？
12. Command 函数里的 `state: tauri::State<'_, AppState>` 是怎么拿到值的？

<details><summary>答案</summary>

1. 为了让下一个 `.plugin()` 能接在后面继续配置（链式调用）。
2. `run()` 返回了 `Err`，多半是运行时权限或插件解析失败，读冒号后面的错误信息。
3. `src-tauri/capabilities/default.json`，补 `dialog:allow-save`。
4. 测试模块带 `#[cfg(test)]`，不会进入发布构建；测试失败就应该立刻报错。
5. 编译期。
6. `Send`：值可以移动到另一个线程；`Sync`：它的引用可以被多个线程同时持有。
7. 手写 `From<底层错误> for DbError` 的转换，有了它 `?` 才能自动包装错误。
8. RAII：资源的释放绑定在值的 `Drop` 上，值离开作用域时编译器自动调用，不需要手写。
9. 编译器无法推断返回值借用自哪一个参数，必须由人指明，返回值才不可能引用已失效的数据。
10. 避免在持锁时执行订阅者；否则订阅者内部再次 `publish` 会重复加锁而死锁。
11. "没有值也有合理默认"用 `unwrap_or`；"没有值就是错误"用 `ok_or_else`。
12. `#[tauri::command]` 宏按参数类型，把启动时 `app.manage` 放入的状态以只读句柄的形式注入；它是智能指针，访问字段时自动解引用。

</details>

---

## 3. Tauri 安全模型

对应代码：`src-tauri/tauri.conf.json:24`、`src-tauri/capabilities/default.json:7`

### 3.1 ⭐ 三道边界各管一件事 — Step 1.1b

| 边界 | 配置位置 | 管什么 | 类比 |
| :--- | :--- | :--- | :--- |
| CSP | `tauri.conf.json` 的 `security.csp` | 网页能从**哪里加载资源**（脚本、样式、图片、字体、网络连接） | 浏览器的来源白名单 |
| assetProtocol scope | `security.assetProtocol.scope` | `asset:` 协议可以读取**哪些磁盘路径** | 文件系统的可读目录白名单 |
| capabilities | `capabilities/default.json` | 网页通过 IPC 可以**调用哪些后端命令** | 接口权限表 |

三者独立：改了一道边界不会自动放开另一道。

### 3.2 ⭐ 逐行读本步的安全配置 — Step 1.1b

CSP 字符串按分号分成多条指令：

```text
default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' asset: http://asset.localhost blob: data:
```

- `default-src 'self'`：没单独写的类别，默认只允许同源。
- `style-src 'self' 'unsafe-inline'`：允许内联样式，因为编辑器和组件库会直接写 `style` 属性。
- `img-src` 后面五个来源：
  - `'self'`：打包进应用的图片。
  - `asset:`：macOS / Linux 上，WebView 用这个协议表示本地文件。
  - `http://asset.localhost`：Windows 的 WebView2 用这个地址表达同一件事。两者都写才能跨平台，AGENTS.md 规定的就是这一串。
  - `blob:`、`data:`：程序临时生成的图片（如粘贴的截图预览）。

```json
"assetProtocol": { "enable": true, "scope": ["$APPDATA/assets/**"] }
```

只放行应用数据目录下的 `assets` 子目录。`**` 出现在**路径末尾**表示"其下所有层级"，这是安全的；严禁写成单独的 `"**"`（任意路径）。

capabilities 的 4 条权限：

| 权限 | 作用 |
| :--- | :--- |
| `dialog:allow-open` | 弹出"打开文件"选择框 |
| `dialog:allow-save` | 弹出"保存文件"选择框 |
| `opener:allow-open-url` | 允许调用"用系统默认程序打开链接" |
| `opener:allow-default-urls` | 给上一条划定范围：仅 `http://*`、`https://*`、`mailto:*`、`tel:*` |

没给的权限同样重要：`dialog:allow-message`、`opener:allow-reveal-item-in-dir`、任何 `fs:*` 都未授权。Step 1.5a 做关窗保存时需要补 `core:window:allow-destroy`，用到时再加。

### 3.3 ⭐ 为什么"只开 Cargo 特性、不配置 scope"是安全的 — Step 1.1b

`protocol-asset` 特性只是让 Tauri **注册** asset 协议；决定"能读哪些文件"的是 scope。tauri 源码里，`src/manager/webview.rs` 注册协议时使用的 `asset_scope` 取自 `Scopes.asset_protocol`，而后者在 `src/app.rs` 中由配置的 `assetProtocol.scope` 构造；没配置就是空列表，等于全部拒绝。

可迁移的原则：安全相关的**开关**和**范围**分开看，默认应该是拒绝。

### 3.4 ⭐ 强类型 IPC：tauri-specta 如何把 Rust 类型变成 TS — Step 1.4c

对应代码：`src-tauri/src/lib.rs` 的 `ipc_builder()`、`src/bindings.ts`

- **流程三步**：
  1. `collect_commands![create_project, list_projects]` 登记命令；
  2. `builder.export(Typescript::default(), "../src/bindings.ts")` 导出；
  3. `#[test] fn export_bindings()` 让 `cargo test` 每次都重新生成，类型漂移当场暴露。
- **`bindings.ts` 里有什么**：
  - `commands.createProject(input)`：函数名转成 camelCase，参数名与 Rust 一致。
  - `AppError`：`{ code: "validation"; message: string } | ...`，`switch (error.code)` 漏掉分支时 TS 会报错。
  - `Project`、`CreateProjectInput`：字段、可空性、枚举字面量联合都来自 Rust 定义。**禁止手写这些 DTO**：改了 Rust、重跑 `cargo test`，TS 类型自动跟上。
- **返回值形态**由 `ErrorHandlingMode` 决定。本项目用 `Result` 模式：`Promise<{ status: "ok"; data: T } | { status: "error"; error: AppError }>`。
- **必须记住的细节**（`bindings.ts` 末尾的 `typedError`）：`if (e instanceof Error) throw e`。领域错误被包成 `{ status: "error" }`，而框架级失败（权限被拒、参数类型不对、命令不存在）是 `Error` 实例，会原样抛出。所以前端封装要同时处理两条路：`status === "error"` 与 `catch`。
- **命名对照**：Rust 的 `create_project` → TS 的 `commands.createProject` → IPC 报文里的字符串 `"create_project"`。
- ◇ 暂时不用深究：类型化事件（`Events`）、`mocks()` 测试替身、语义类型（`Date` / `Uint8Array`）。

◇ 暂时不用深究：`$schema` 指向的 `gen/schemas/*.json` 是 tauri-build 自动生成的权限清单，只给编辑器补全用；`core:default` 的完整内容（窗口只读信息、事件监听等基础权限）。

**自测（§3）**

1. 网页里的 `<img>` 显示不出来，控制台提示 CSP 违规，该看哪个文件的哪一行？
2. 图片能显示，但把 scope 改成 `"**"` 有什么后果？
3. 为什么 `img-src` 里 `asset:` 和 `http://asset.localhost` 要同时写？
4. 为什么不能在 `src/` 里手写一份 `Project` 接口？
5. 调用 `commands.listProjects()` 时，哪些失败会得到 `{ status: "error" }`，哪些会被 `catch` 到？

<details><summary>答案</summary>

1. `tauri.conf.json` 的 `security.csp` 中 `img-src` 一项。
2. 网页可以通过 asset 协议读取磁盘上任意文件，一旦出现 XSS 就等于任意文件读取。
3. macOS / Linux 用 `asset:`，Windows 用 `http://asset.localhost`，只写一个会导致另一个平台裂图。
4. 手写的类型会和 Rust 定义悄悄漂移；绑定由 `cargo test` 自动生成，改了 Rust 就自动更新。
5. 领域错误（`AppError`）得到 `{ status: "error" }`；框架级失败是 `Error` 实例，被 `typedError` 原样抛出，需要 `try / catch`。

</details>

---

## 4. 工程方法

可迁移的工作方法，与具体语言无关。

### 4.1 依赖版本看清单证据，不看"最新版" — Step 1.1b

"最新版"只对单个 crate 成立，对依赖图不成立。落地前读了三份真实清单才定版本：`tauri-specta` 的清单给出配套的 specta 版本，`r2d2_sqlite` 与 `rusqlite_migration` 的清单给出 rusqlite 必须是 0.43。口头的"开 `uuid`、`chrono` 特性"也与清单不符（真实名称是 `uuid1`、`chrono04`）。

### 4.2 高风险改动先在隔离环境验证 — Step 1.1b

加十几个 crate 前先在系统临时目录建一个空 crate，用拟定的清单跑一遍 `cargo generate-lockfile` 和 `cargo check`。成本约一分钟，换来的是：MSRV 冲突、重复 crate、C 编译器缺失这类问题在改动仓库之前就暴露，且仓库全程可保持干净。

### 4.3 用"进程是否存活"反推运行时行为 — Step 1.1b

无法直接观察运行时内部状态时，可以先读源码找到"失败时程序会怎样"（`run()` 返回 `Err` 则进程退出），再用一个可观察的现象（进程存活、日志无 error）反推结论。前提是因果链只有一条，否则结论不可靠。

### 4.4 让测试推翻你的假设 — Step 1.2a

写外键测试时的假设是"SQLite 默认不启用外键，所以不显式打开就能写入脏数据"。测试失败了：脏数据照样被拒绝。正确的处理顺序是**先找证据再改结论**，而不是把断言改到通过为止：

1. 读构建脚本，确认内置版 SQLite 带编译选项 `SQLITE_DEFAULT_FOREIGN_KEYS=1`，默认就开了外键。
2. 分清"想验证的机制"和"顺手依赖的默认值"：要验证的是"外键是按连接生效的开关"，不该绑定在某个默认值上。
3. 把测试改成直接切换开关来验证机制，并把发现写进注释。

一个因为错误原因而通过的测试，比一个失败的测试更危险。同一步里有个相关细节：验证外键时，第二条脏数据换了一个技能 id，否则它会因主键重复而被拒绝——同样报"约束错误"，但证明的不是外键。

### 4.5 失败策略要分级：致命与"记录但不阻断" — Step 1.3a

同一个启动流程里，两类失败采取了相反的策略。判断标准是"继续运行会造成什么后果"：

- **迁移前强备失败 → 中止**：没有快照就升级旧库，一旦迁移出错将无路可退。
- **当日热备失败 → 继续，但记入 `startup_warnings`**：数据库本身完好可用，为了一个备份失败把用户挡在自己的数据外面，代价更高。

两条底线：不做静默吞错，错误必须被记录并且可以展示；不可逆操作之前必须先留退路。

### 4.6 排查环境问题：先拿到确凿证据再归因 — Step 1.4c

构建连续失败，错误信息却在变（`E0786`、`E0462`、`E0460`，涉及的 crate 每次不同）。过程与教训：

1. **时好就坏本身就是线索**。第一次失败后重跑成功，就当作偶发放过了；应该更早追问"它为什么时好时坏"。
2. **先区分"自己的问题"和"环境的问题"**：确认错误与本次代码改动无关、指向的是没动过的依赖；再排除残留进程（文件监视器会中断编译）和磁盘空间。
3. **诊断阶段不要截断输出**。一直用 `grep` 只保留错误标题，直到去掉过滤才看到 `memory allocation of 2097152 bytes failed` 这一行，它才是根因。
4. **用数据检验假设**。先前"杀毒软件占用文件"只是猜测，没有证据；读到"物理内存剩 0.6 GB、提交余量 1.4 GB"，再把并行度降为 1 后构建通过，"内存不足"这个结论才成立。
5. **缓解措施分级**：先用不改项目文件的办法（环境变量 `CARGO_BUILD_JOBS=1`）恢复工作，再建议把结论固化到项目配置。

---

## 5. SQLite 与 rusqlite

对应代码：`src-tauri/src/db/migrations/001_core_tables.sql`、`src-tauri/src/db/migrations.rs`

### 5.1 ⭐ 迁移与 `user_version`：数据库结构怎么演进 — Step 1.2a

- **迁移脚本**是"把数据库从版本 N 升到 N+1"的一段 SQL。所有脚本按顺序排成一个列表，列表顺序就是版本号。
- SQLite 在每个数据库文件里存了一个 32 位整数 `user_version`，专门留给应用记录"我现在是第几版"。`rusqlite_migration` 就用它：`to_latest()` 读出当前版本，把没执行过的脚本按顺序执行，每个脚本各自在一个事务里，成功后把 `user_version` 改成新版本号；中途失败则该事务回滚，数据库不会停在半截状态。
- 三个会用到的接口：`current_version()` 当前版本、`pending_migrations()` 还差几个没执行、`to_latest()` 执行到最新。
- **为什么已合入的脚本不能改**：老用户的数据库已经按旧脚本建好了表，改脚本不会重新执行；而新用户会按新脚本建表，两批人的数据库结构就不一样了。SQLite 也不支持原地修改列约束，要改只能"新建临时表 → 搬数据 → 删旧表 → 改名"，风险和成本都高。
- 测试里的两种写法：清单类测试用 `to_version(conn, 1)` 只执行到指定版本，后面再加迁移也不会让它失效；版本测试依赖常量 `LATEST`，每新增一个迁移必须 +1，由它逼着改动者有意识地确认版本号。

### 5.2 ⭐ 外键是按连接生效的开关 — Step 1.2a

- 外键约束（`REFERENCES ... ON DELETE CASCADE`）的**检查**由每个连接上的 `PRAGMA foreign_keys` 开关控制，不同连接互不影响。
- 本项目用 `rusqlite` 内置的 SQLite，它在编译期带了 `SQLITE_DEFAULT_FOREIGN_KEYS=1`，所以默认是开的。但连接池仍在每个连接建立时显式执行 `PRAGMA foreign_keys = ON`：显式声明的行为不会因为换了 SQLite 构建而悄悄改变。
- 这个开关在事务内部修改无效，所以必须在连接刚建立、还没开始事务时设置，也就是连接池初始化钩子 `with_init` 的时机（Step 1.2c 实现）。
- 排查：删除父行后子行还在，先查对应连接有没有开外键。
- `ON DELETE` 的行为同样事后不可改：**级联删除**（`CASCADE`）用于"随父级一起消失"的资产与关联，例如项目和它的踩坑、决策、收获；**置空**（`SET NULL`）用于"父级没了自己也该留着"的松散链接，例如 `decisions.superseded_by_id`。

### 5.3 ⭐ 表结构里的取舍：为什么这样定 — Step 1.2a

| 决定 | 原因 |
| :--- | :--- |
| 主键用 `TEXT` 存 UUIDv7 | UUIDv7 前缀是时间戳，新行总是追加在索引末尾，不会造成随机写；由应用层生成，不依赖数据库自增 |
| 时间戳存 UTC RFC3339 文本 | 格式一致（长度固定、统一 `Z` 结尾）的字符串可以直接按字典序比较大小，`ORDER BY updated_at` 无需转换 |
| 时间戳带数据库默认值 | 插入时不传也合法，格式由数据库保证一致；日后外部工具写入也不会写错格式 |
| 布尔存 `INTEGER` 的 0 / 1 | SQLite 没有布尔类型；rusqlite 会自动在 Rust 的 `bool` 和 0 / 1 之间转换 |
| `name COLLATE NOCASE UNIQUE` | 唯一性比较忽略大小写。NOCASE 只折叠英文字母 A–Z，对中文无影响 |
| 枚举字段不加 `CHECK` | 改枚举值需要重建整张表；Rust 枚举已在类型层拦住非法值 |
| `aliases_json` 加 `CHECK (json_valid(...))` | 同样事后补要重建表，而现在只多几个字符 |
| 不加 `updated_at` 自动更新触发器 | 由 Rust 写操作显式更新，行为可见；触发器日后可用新迁移补上，成本很低 |
| 不用 `STRICT` 表 | `STRICT` 要求 SQLite 3.37+，旧版数据库工具会直接打不开库；类型安全交给 Rust |

判断标准：**难改的现在定对，好改的以后再说**。

### 5.4 ⭐ 用内存库做测试 — Step 1.2a

`Connection::open_in_memory()` 建一个只存在于内存里的数据库，连接关闭即消失。好处：不写磁盘、不碰真实数据、每个测试独享一个互不干扰；迁移脚本照常执行，所以测到的就是真实的表结构。

测试的套路是"造数据 → 操作 → 断言"，见 `src-tauri/src/db/migrations.rs:126`：插入一个项目和两个技能、建立两条关联，删掉一个技能后关联应剩 1 条，再删项目后应为 0 条。

### 5.5 ◇ 索引与多态关联表 — Step 1.2a

- `project_skills` 的主键是 `(project_id, skill_id)` 联合主键，只能加速"按项目查"；"按技能反查"和级联删除定位关联行要靠 `idx_project_skills_skill`。
- `entity_links` 用 `target_type + target_id` 指向任意实体，这种"多态引用"无法建外键（外键只能指向固定的某张表），数据一致性只能由应用层保证。
- 个人数据量级下索引对性能影响很小，这里建索引主要是为了把约束语义补完整。

◇ 暂时不用深究：查询计划（`EXPLAIN QUERY PLAN`）、`WITHOUT ROWID` 表。

### 5.6 ⭐ 全文索引：FTS5 与 trigram 分词 — Step 1.2b

- **要解决的问题**：`LIKE '%关键词%'` 要逐行扫描，数据多了会变慢。FTS5 预先把文本切成小块并建倒排索引，类似书末的"关键词索引"，查找从"逐页翻"变成"直接查表"。
- **trigram 分词**：不按空格或词典切词，而是把文本按**每 3 个字符**的滑动窗口切块。中文没有空格，这种切法天然适用；代价是索引比按词切分大。
- **实测得到的三条规则**（钉在 `src-tauri/src/db/migrations.rs` 的两个全文检索测试里，Step 4.1a 的 `SearchService` 直接依赖）：
  1. 查询词 ≥ 3 个字符：用 `MATCH '"关键词"'`。双引号把它包成一个短语，内部的双引号写成两个；能命中任意连续子串，ASCII 不区分大小写，`%` 之类的符号也能查。
  2. 查询词不足 3 个字符：`MATCH` 返回**空集**，不报错，所以必须改用 `LIKE '%词%'`。
  3. `LIKE` 里 `%` 和 `_` 是通配符，要按字面匹配必须写 `ESCAPE '\'` 并在符号前加 `\`。
- **`UNINDEXED` 列**：存在表里但不建索引，用来放过滤条件（实体类型、所属项目）和回显用的元数据。按这些列过滤需要扫描，个人数据量级下可以接受。
- **虚拟表**（`CREATE VIRTUAL TABLE`）是一张由扩展模块接管存储与查询的表，`ALTER TABLE ... ADD COLUMN` 对它无效，所以列要一次定清。
- ◇ 暂时不用深究：`detail`、`prefix` 等分词参数，以及 `search_fts_*` 影子表的结构。

### 5.7 ⭐ 连接池与四个 PRAGMA — Step 1.2c

对应代码：`src-tauri/src/db/mod.rs`

- **连接池**：预先建好若干连接放在池里，用的时候借一个、用完自动还回，避免每次操作都重新打开数据库。`Db::conn()` 返回的 `PooledConnection` 离开作用域时自动归还；它能自动解引用成 `Connection`，可以当普通连接用。
- **`with_init` 钩子**：池里每新建一个连接都会执行一次。连接级设置只对当前连接生效，所以必须放在这里，而不是只对第一个连接设一遍。

| PRAGMA | 取值 | 解决的问题 |
| :--- | :--- | :--- |
| `busy_timeout` | 5000 毫秒 | 两个操作同时写时，后来者等待而不是立刻报 `database is locked` |
| `journal_mode` | `WAL` | 预写日志：读不阻塞写、写不阻塞读，是 SQLite 并发性能的关键开关 |
| `synchronous` | `NORMAL` | WAL 模式下的推荐档位：性能好，断电最坏丢掉最后一个事务，不会损坏库 |
| `foreign_keys` | `ON` | 启用外键检查，见 §5.2 |

- **释放顺序会影响测试**：Windows 上文件被打开时不能删除，所以测试结束前要先 `drop(db)` 让所有连接关闭，再删临时目录。这背后是 Rust 的 RAII 机制：值离开作用域时自动释放它持有的资源。
- 排查：某个连接的 `PRAGMA journal_mode` 返回 `delete` 而不是 `wal`，说明它没有经过 `with_init`。

### 5.8 ⭐ 热备与安全恢复 — Step 1.3a

对应代码：`src-tauri/src/db/backup.rs`

- **为什么不能直接复制 `.db` 文件**：WAL 模式下，最新的数据可能还在 `-wal` 文件里没合并回主文件。只拷主文件会得到一个缺少最新数据的副本；数据库正在写入时拷贝，甚至可能拿到写到一半的页面。SQLite 的**在线备份接口**按页复制并正确处理并发写入，得到的是一致的副本。
- **两个槽位互不挤占**：`daily` 每天一份、保留 14 份；`pre-migration` 只在升级旧库前生成、保留 5 份。文件名带定宽时间戳，"按文件名排序"就等于"按时间排序"，清理时删掉名字最小的若干个即可。
- **强备的触发条件**：库里已有旧版结构**并且**有待执行的迁移。全新库没有数据可丢，不需要强备；没有迁移的重启也不该占用配额。
- **恢复的顺序与理由**：
  1. 先用 `PRAGMA integrity_check` 校验快照，坏快照不允许覆盖主库。
  2. 拷到同目录的临时文件，再 `rename` 覆盖。同一目录内的改名在各平台上都是原子的，不会出现"拷到一半"的主库。
  3. 删除旧的 `-wal` / `-shm`。它们属于被替换掉的旧库，留在原处的话，SQLite 打开新主库时会按旧日志重放，导致页校验失败。
  4. 全程以连接池已关闭为前提。
- **为什么不能用默认的 `Connection::open` 校验快照或打开源库**：`Connection::open` 默认包含 `SQLITE_OPEN_CREATE`。若误传不存在的快照路径，SQLite 会凭空新建空文件，`PRAGMA integrity_check` 对空库返回 `"ok"`，后续流程就会用空库覆盖主库。因此 `open_existing` 先检查 `is_file()`，再用 `OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX` 打开（去掉 `CREATE` 标志，仍保持读写模式以避开缺少 `-shm` 的只读 WAL 库风险）。
- **快照写入也采用临时文件 + 改名**：`snapshot()` 先备份到同目录 `.tmp`，显式 `drop` 掉 `Backup` 与连接句柄（Windows 占句柄时无法改名），再原子 `rename` 到目标 `.db`，防止崩溃留下半成品快照导致 `daily` 长期跳过。
- ◇ 暂时不用深究：WAL 的 checkpoint 时机。

### 5.9 ⭐ 索引与业务数据同生共死：把事务借给索引器 — Step 1.4a

对应代码：`src-tauri/src/services/search_indexer.rs`

- **问题**：业务表（如 `projects`）和全文索引表（`search_fts`）是两份数据。如果先提交业务写入、再单独更新索引，中间一旦崩溃或出错，就会出现"数据已改、索引还是旧的"，搜索结果悄悄失真。
- **做法**：`SearchIndexer::upsert(tx, doc)` 不自己开连接、不自己提交，而是接收调用方的 `&Transaction`。所有语句都落在这个事务里，要么一起提交，要么一起回滚。
- **证据**：测试 `index_changes_roll_back_together_with_the_callers_transaction` 先在事务里写入索引、确认事务内可查到，然后不提交、让 `tx` 离开作用域；再查，索引为空。
- 这与 AGENTS.md 4.1"任何实体写操作与其 `search_fts` 更新必须在同一个事务内完成"是同一件事，靠类型签名（参数是 `&Transaction` 而不是 `&Connection`）从结构上保证，而不是靠约定。
- TypeScript 对照：类似把 `db.transaction(tx => ...)` 的 `tx` 对象一路传下去，区别是 Rust 让"不在事务里"这种调用根本无法编译。

### 5.10 ⭐ 行映射：按列名读取，未知枚举值要报错 — Step 1.4b

对应代码：`src-tauri/src/services/project_service.rs` 的 `row_to_project`

- **按列名而不是下标**：`row.get("status")?` 比 `row.get(4)?` 多几个字符，但 `SELECT` 里调整列顺序时不会悄悄读错列。列清单抽成常量 `COLUMNS`，列表和详情共用。
- **未知枚举值**：`from_db` 遇到不认识的字符串返回 `None`，映射函数用 `ok_or_else` 把它变成 `rusqlite::Error::FromSqlConversionFailure`，错误信息里带上字段名和实际值。只可能来自外部改库，但要能一眼定位。
- **布尔**：`pinned: row.get("pinned")?` 直接读成 `bool`，rusqlite 负责在 `0 / 1` 与 `true / false` 之间转换。
- ◇ 暂时不用深究：为领域类型实现 `rusqlite::FromRow` 来去掉手写映射。

**自测（§5）**

1. 为什么不能修改已经合入的迁移脚本？
2. `PRAGMA foreign_keys = ON` 可以在事务开始后再执行吗？
3. 枚举字段不加 `CHECK`，非法的状态值靠什么拦住？
4. 为什么时间戳必须"格式一致"才能按字符串排序？
5. trigram 索引下查询"锁"为什么用 `MATCH` 查不到？应该怎么做？
6. 删除一个项目后，它名下的踩坑和决策还在吗？
7. 连接级 PRAGMA 为什么放在 `with_init` 里，而不是打开数据库后设一次？
8. 测试结束时为什么必须先 `drop(db)` 再删临时目录？
9. 为什么备份不能直接复制 `atlas.db` 文件？
10. 什么情况下启动时会生成迁移前强备？

<details><summary>答案</summary>

1. 老用户的数据库不会重放旧脚本，改了只会造成新老数据库结构不一致。
2. 不行，事务内修改无效；必须在连接刚建立时设置。
3. Rust 枚举在反序列化时就会拒绝非法值。
4. 长度或时区写法不一致时，字典序和真实时间顺序可能对不上。
5. trigram 按 3 个字符切块，不足 3 个字符的查询没有可用的块，`MATCH` 只能返回空集；改用 `LIKE '%锁%'`。
6. 不在了。项目与资产之间是级联删除，删除项目会一并删掉它的踩坑、决策、收获及其技能关联。
7. 连接级设置只对当前连接生效；池会不断新建连接，只有放在每个连接都会经过的钩子里才不会遗漏。
8. 连接还开着时数据库文件处于被占用状态；先 `drop(db)` 让池关闭全部连接，文件才能被删除。
9. WAL 模式下最新数据可能还在 `-wal` 文件里，直接拷主文件会缺数据，写入过程中拷贝还可能撕裂页面；要用 SQLite 的在线备份接口。
10. 库里已有旧版结构，并且有尚未执行的迁移；全新库和无需迁移的重启都不会触发。

</details>

---

## 6. 项目分层

### 6.1 ⭐ 三层依赖方向：db / domain / services — Step 1.4a

目录即分层，依赖只能向"更稳定"的方向流动：

| 目录 | 职责 | 知道什么 / 不知道什么 |
| :--- | :--- | :--- |
| `db/` | 数据库底座：连接池、迁移、备份 | 只懂 SQL 和文件，不知道"项目""踩坑"是什么 |
| `domain/` | 领域模型、错误、事件 | 不依赖框架和存储，是全项目最稳定的一层 |
| `services/` | 业务逻辑：开事务、写表、同步索引、派发事件 | 组合上面两层 |
| `commands/`（Step 1.4c 起） | IPC 适配：参数反序列化后转调 services | 不写 SQL、不含业务规则 |

- 好处：换存储只动 `db`；换界面只动 `commands` 与前端；业务规则集中在 `services`，用临时目录里的数据库就能完整测试。
- `SearchIndexer` 放在 `services` 而不是 `db`：它是一条业务规则（"哪些内容应当可搜"），只是恰好用 SQL 实现。
- 排查口诀：看见 `db` 里出现 `Project`，或者 `commands` 里出现 `SELECT`，说明依赖方向被破坏了。

### 6.2 ⭐ Service 写操作三段式：事务 → 提交 → 派发事件 — Step 1.4b

对应代码：`src-tauri/src/services/project_service.rs` 的 `ProjectService::create`

以后每个实体的写操作都按这个顺序写：

1. **校验输入**：失败直接返回 `AppError::Validation`，此时还没碰数据库。
2. **在一个事务里完成全部写入**：业务行、关联表、全文索引。任何一步失败，`?` 提前返回，事务离开作用域自动回滚。
3. **提交之后**才 `publish` 领域事件。

为什么事件放在提交后：订阅者可能去读数据库或通知外部，如果事件先于提交发出，订阅者会看到一次最终被回滚的写入。

测试怎么证明它：`an_index_failure_rolls_back_the_project_row` 先删掉全文索引表，再调用 `create`——业务行的 `INSERT` 已经成功，但索引写入失败，最终 `list()` 为空且没有事件。

### 6.3 commands 层：薄到只剩转发 — Step 1.4c

对应代码：`src-tauri/src/commands/project.rs`（两个函数各 3 行）

- 一个 Command 只做三件事：接收已反序列化的参数、取 `State`、调用 service 并原样返回结果。
- **越界的信号**：`commands/` 里出现 SQL、出现业务判断的 `if`、出现 `Transaction`。这些都属于 `services/`。
- 好处：以后换一种入口（例如本地 MCP Server），`services/` 原样复用；业务逻辑的测试完全不需要经过 Tauri。

### 6.4 ⭐ 读写锁保护的进程内热替换：`DbHandle` — M4

对应代码：`src-tauri/src/db/mod.rs` 的 `DbHandle`

- **问题**：应用运行时恢复备份必须先关闭全部 SQLite 连接，否则 Windows 会锁住 `.db` 文件且无法安全清理 `-wal` / `-shm`。
- **做法**：用 `Arc<RwLock<Option<Db>>>` 包裹数据库实例。普通读写通过 `with_conn` 获取**读锁**（允许多线程并发借出池化连接）；恢复操作通过 `replace_with` 获取**独占写锁**（等所有在飞读写结束并归还连接后才进入），显式 `drop(guard.take())` 关闭连接池，执行恢复后再重新 `Db::open`。
- **防坑**：即使恢复回调失败，也尽量重新打开旧库放回 `Option`，避免应用永久停留在无库可用状态。

### 6.5 ⭐ 外键级联不管虚拟表：删除项目时显式清 FTS — M2

对应代码：`src-tauri/src/services/project_service.rs` 的 `ProjectService::delete`

- SQLite 的 `ON DELETE CASCADE` 会删掉 `pitfalls` / `decisions` / `harvests` 普通表行，但**不会**自动清理 `search_fts`（FTS5 虚拟表）和无外键的多态表 `entity_links`。
- 因此必须在同一写事务里显式执行 `DELETE FROM search_fts WHERE project_id = ?1 OR ...`，否则全局搜索会持续吐出已删项目的幽灵结果。

### 6.6 ⭐ 多词 FTS5 `MATCH` 与安全防线 — M4

对应代码：`src-tauri/src/services/search_service.rs`、`src-tauri/src/services/asset_service.rs`、`src-tauri/src/exporter/archive.rs`

- **FTS5 子查询交集**：SQLite 不允许在同一查询块里对同一 FTS 表写两次 `MATCH`，所以多个 `>= 3` 字符 Token 改用 `s.rowid IN (SELECT rowid FROM search_fts WHERE search_fts MATCH ?)` 逐词取交集，并与 `< 3` 字符的转义 `LIKE ... ESCAPE '\'` 自由组合。
- **魔数校验图片**：`AssetService::save_image` 不信任调用方传的扩展名，直接核对文件头魔数（PNG / JPEG / WebP / GIF），把伪装成 `.png` 的 `<svg>` XSS 载荷挡在落盘之前。
- **zip-slip 与炸弹上限**：`ExportService::import_full_zip` 逐条校验归档路径不含 `..` / 盘符 / 绝对路径，只放行根目录 `atlas.db` 与单层 `assets/*.{png,jpg,jpeg,webp,gif}`，并用 `Read::take(max + 1)` 限制单文件与总解压体积。

### 6.7 ⭐ 来源追溯与旧快照兼容扫描 — 阶段 A

对应代码：`src-tauri/src/services/harvest_service.rs`、`src-tauri/src/services/asset_service.rs`

- **稳健的来源关系**：踩坑/决策提炼亮点时在同一事务写入 `entity_links(relation_type = 'derived_from')`；查询时通过 `LEFT JOIN` 过滤掉已删除来源行，使“删除来源后保留亮点正文且自动移除失效入口”无需维护冗余状态。
- **跨版本快照扫描**：清理孤儿图片时需同时扫描 `daily`/`pre-migration`/`manual` 中的历史快照，通过 `conn.column_exists` / `conn.table_exists` 按实际表结构拼接 SQL，避免旧版快照因缺少新列而报错。

### 6.7 用枚举表达快照类别 — A0.4

[Slot 与保留规则](../src-tauri/src/db/backup.rs#L19) 类似 TypeScript 的联合类型。加入 `Manual` 后，Rust 会检查每个 `match` 是否已经处理这种快照。`Option<usize>` 表示该类别有没有自动清理配额：`Some(14)` 保留 14 份，`None` 表示跳过自动清理。

[`Backups::manual`](../src-tauri/src/db/backup.rs#L88) 与两种自动快照共用 SQLite 在线备份。正在使用的数据库可能将最新修改保存在 WAL 日志里，在线备份会读取一致的数据库视图并生成单个快照文件。[`BackupService::restore_snapshot`](../src-tauri/src/services/backup_service.rs#L78) 根据类别找到文件，再交给同一个恢复流程。

[服务测试](../src-tauri/src/services/backup_service.rs#L117) 连续生成六份手动快照，核对自动快照仍在，并实际恢复手动快照和既有迁移前快照。

### 6.8 读取旧快照时保护图片 — A0.5

[`referenced_assets`](../src-tauri/src/services/asset_service.rs#L123) 把当前数据库与所有快照里的图片路径收进同一个 `HashSet`。它类似 TypeScript 的 `Set<string>`，同一图片出现在多份快照中时只保留一个路径。扫描和清理用同一个集合规则。

[`collect_referenced_assets`](../src-tauri/src/services/asset_service.rs#L232) 接收 `&Connection` 和 `&mut HashSet<String>`。前者借用已有连接，后者允许把新路径补进同一个集合；函数返回后调用方仍拥有连接和集合。用只读方式打开快照由 SQLite 强制保证；遇到无法读取的快照时，错误会通过 `?` 返回，删除循环不会执行。

### 6.9 先排完整候选，再限制数量 — A0.8

[`ranked_search_query`](../src-tauri/src/services/search_service.rs) 只拼接固定的 SQL 结构。用户输入进入 `Value::Text`，通过占位符传给 SQLite；全文短语和短词匹配仍分别转义。可以把它理解为带参数的 TypeScript 函数：查询模板负责确定怎么查，参数负责提供查什么。

SQLite 的 `ORDER BY` 在 `LIMIT` 之前执行。准确标题和更新时间参与同一次排序，因此位置靠后的准确命中也有机会排到前面。Rust 的 [`SearchService::search`](../src-tauri/src/services/search_service.rs#L52) 只为最终返回的记录提取正文预览。万条记录测量单独执行，常规业务测试校验顺序和重建结果。

### 6.10 恢复前保护快照与错误传播 — A0.9

[`ExportService::import_full_zip`](../src-tauri/src/exporter/archive.rs#L275) 把数据库替换步骤作为闭包交给 `DbHandle::replace_with`，类似 TypeScript 向资源管理函数传入回调。闭包记录要做的操作，连接池的排空和重开由调用方负责。创建保护快照时使用 `backups.manual(live_db)?`：备份失败，后续的替换操作不会执行；备份成功，保护文件进入手动目录。

### 6.11 用下一条迁移给既有表增加字段 — A1.1

[`migrations::all`](../src-tauri/src/db/migrations.rs#L12) 用 `include_str!` 在编译时读入 SQL 文件。应用运行时不依赖源码目录。新 SQL 加到列表末尾，对应新的数据库版本；旧迁移文件原样保留。

[版本 3 迁移](../src-tauri/src/db/migrations/003_project_profile.sql#L1) 用 `NOT NULL DEFAULT ''` 为已有项目提供空文本。测试先用版本 2 创建项目及技术绑定，再执行迁移，直接查库确认新增列和原始关系同时存在。

### 6.12 ⭐ Partial Move 与闭包的独立类型 — 阶段 B

对应代码：`src-tauri/src/services/kb_service.rs`、`src-tauri/src/db/migrations/008_kb_folders.sql`

- **先读判别条件，再 move 字段**：在 `update_note` 中，如果先把 `input.title` / `input.folder_id` 移进局部变量，再写 `input.title.is_some()`，编译器会报 `E0382`（借用了已被部分移动的值）。提前计算 `let content_touched = ...` 既消除错误，也明确表达“仅改收藏不刷新 `updated_at`”的业务不变量。
- **两个相同写法闭包类型不同**：在 `match folder_id` 的两条分支里分别写 `|r| r.get::<_, String>(0)` 会报 `E0308`——Rust 中每个闭包字面量都有唯一匿名类型。在各分支内直接 `.collect::<Result<Vec<String>, _>>()?` 把结果统一成 `Vec<String>` 即可。
- **多语句 SQL 必须用 `execute_batch`**：`conn.execute(...)` 仅接受单条 SQL 语句，单测批量插入测试数据时用 `conn.execute_batch(...)` 避免 `MultipleStatement`。

### 6.13 ⭐ 单一索引规则与零迁移多态互联 — 阶段 C

对应代码：`src-tauri/src/services/link_service.rs`、`src-tauri/src/services/pitfall_service.rs`、`src-tauri/src/exporter/markdown.rs`

- **复用 `entity_links` 避免 Schema 膨胀**：通过 `(source_type, source_id, target_type, target_id, relation_type)` 表达引用与来源，并用 `JOIN` 在查询期实时读取最新标题和目录路径，笔记改名、移动、删除后无需同步回写任何冗余文本。
- **把关联数据查询收进索引函数本身**：`index_pitfall` 内部直接查 `pitfall_skills JOIN skills`，保证新建、编辑、技能更新/合并/删除及 `SearchService::rebuild_index` 全量重建永远共用同一套别名规则。
- **BTreeMap 稳定去重排序**：面试材料第 ⑦ 节用 `HashSet` 按 `note_id` 去重，再用 `BTreeMap<(folder_path, title, note_id), LinkedNoteRef>` 保证导出顺序稳定确定，避免不同查询计划导致 diff 抖动。

### 6.14 ⭐ 确定性只读扫描与 `DoubleEndedIterator::next_back` — 文件夹导入

对应代码：`src-tauri/src/services/project_import_service.rs`

- **先做零 LLM 确定性解析，再为 AI 留接口**：通过文件清单与 `.git/config` 提取客观事实，并把 `detected_docs`（相对路径 + 大小）结构化返回。未来接入 AI 自动分析时，直接订阅 `DomainEvent::ProjectCreated` 并按清单读取文档即可生成 30 秒/3 分钟介绍草稿，无需重写扫描层。
- **双向迭代器的性能细节**：`text.lines()` 返回双向迭代器，取最后一行日期时用 `.next_back()` 是 O(1) 从末尾读，避免 `.last()` 从头遍历全部提交记录（`clippy::double-ended-iterator-last`）。

### 6.15 ⭐ 异步阻塞任务卸载与凭据脱敏边界 — AI 接入

对应代码：`src-tauri/src/commands/ai.rs`、`src-tauri/src/services/ai_service.rs`

- **`async fn` + `spawn_blocking`**：同步 HTTP 库（`ureq`）调用耗时数秒到数十秒，如果放在普通同步 Tauri Command 里直接执行会卡死对应调度线程；使用 `tauri::async_runtime::spawn_blocking` 把阻塞网络 IO 卸载到专用线程池，保持 UI 交互与动画丝滑。
- **把敏感信息拦在 DTO 边界之外**：`StoredAiConfig` 只留在后端服务内部，对外只暴露 `AiConfigView`（仅含 `has_api_key` 与 `api_key_masked`），从类型层面杜绝 API Key 被误回传至 WebView 或日志。
- **Windows GNU 下的 TLS 选型**：`ureq` 默认 `rustls` 会引入 `aws-lc-rs`（依赖 CMake/NASM）；显式启用 `native-tls` 复用系统 SChannel，`win-system-proxy` 自动兼容系统代理，编译稳定且零外部工具链负担。

### 6.16 ⭐ 外键 `ON DELETE SET NULL` 与两阶段树形导入 — 提示词管理

对应代码：`src-tauri/src/db/migrations/012_prompts.sql`、`src-tauri/src/services/prompt_service.rs`

- **删除策略随业务语义选择**：知识库目录使用 `ON DELETE RESTRICT`（防止误删非空资料夹）；提示词分类按需求使用 `ON DELETE SET NULL`（删除分类时自动保留全部提示词并归入「未分类」，并在服务层先把子分类 `parent_id` 上移至原父级避免断链）。
- **两阶段导入规避父子顺序依赖**：导入外部多级分类时，如果子分类排在父分类前面直接插入会触发外键约束报错；先按 `parent_id = NULL` 插入所有节点，再统一回填 `parent_id`，彻底免疫乱序数据并保持 100% 幂等。

### 6.17 ⭐ 索引 v2、Raw IPC 与防死锁经验 — 全量缺陷修复

对应代码：`src-tauri/src/db/migrations/013_search_index_v2.sql`、`src-tauri/src/services/search_indexer.rs`、`src-tauri/src/services/search_service.rs`、`src-tauri/src/db/mod.rs`、`src-tauri/src/commands/asset.rs`

- **`rusqlite_migration::current_version` 的高版本陷阱**：当数据库 `PRAGMA user_version` 高于二进制内嵌迁移数时，该方法返回的是 `SchemaVersion::Outside(v)` 而非 `SchemaVersion::Inside(v)`。若只匹配 `Inside`，高版本拦截会直接漏判；直接查询 `PRAGMA user_version` 才能统一覆盖所有数值。
- **外接内容 FTS5 + 交错编码短词索引**：将文档正文收口在普通表 `search_docs`（以 `(entity_type, entity_id)` 唯一索引定位删除，彻底消除 `UNINDEXED` 列全表扫描），`search_fts` 使用 `content='search_docs'` 由触发器维护；`search_grams` 用 `content=''`、`contentless_delete=1` 存储空格交错文本，使 1/2 字词也成为合法三元组直接走倒排索引。重建索引时临时摘除触发器、批量插入后再 `VALUES ('rebuild')`，2.2 万文档耗时由 ~593 s 降至 9.9 s。
- **Unicode 小写变长与摘要切片**：`'İ'.to_lowercase()` 会产出 2 个字符（`'i'` + `'\u{0307}'`）。在 `lower_compact` 中算出的字符偏移直接切原文本可能越界 panic；构建 `byte_to_orig_char` 映射表可从根源消除这类越界。
- **Tauri v2 Raw Binary IPC**：`save_image_asset_raw` 通过 `tauri::ipc::Request<'_>` 直接接收 `InvokeBody::Raw` 二进制流（扩展名放在请求头 `x-ext-hint`），避免大截图转成 JSON 数字数组导致的 ~3.5× 膨胀与序列化卡顿；在 `lib.rs` 中配合显式函数指针签名 `fn(tauri::ipc::Invoke<tauri::Wry>) -> bool` 即可与 `tauri-specta` 生成的处理器无侵入并存。
- **托盘退出的「存活 ACK」而非盲目强杀**：`atlas://request-quit` 发出后 3 秒内若渲染进程未回传 `ack_quit_request`（说明页面真卡死），才执行 `app.exit(0)`；只要已回传 ACK，即使正在弹窗等待用户处理保存失败，也绝不强杀丢数据。

### 6.18 ⭐ 零 `unsafe` Arena DOM、SSE 流式取消、双信号量与只读历史库导入 — 阶段 D–H

对应代码：`src-tauri/src/services/article_importer/html_dom.rs`、`src-tauri/src/services/reading_ai_client.rs`、`src-tauri/src/services/task_manager.rs`、`src-tauri/src/domain/reading_ai.rs`、`src-tauri/src/services/insightlens_import_service.rs`

- **`TreeSink` 零 `unsafe` 静态标签表**：`html5ever` 的 `TreeSink::elem_name` 要求返回借用生命周期为 `'a` 的 `ExpandedName<'a>`，不能指向函数内部临时值。通过 `macro_rules! static_match!` 为 ~70 个标准 HTML5 标签各生成 `static LazyLock<LocalName>`，实现零 `unsafe`、零泄漏且初始化后无锁的只读引用返回。
- **独立超时与协作取消的 SSE 流解析**：`build_streaming_agent` 使用 `ureq` 的 `timeout_recv_response`（等响应头）与 `timeout_recv_body`（空闲读超时）分离限时并禁用自动重定向（`max_redirects(0)`），在逐行解析 SSE 时每次读块前检查 `Arc<AtomicBool>` 取消标志，限制单事件与累计响应体 4 MiB，并用 `sanitize_error_text` 掩码隐藏 API Key。
- **双信号量与 `Drop` 自动归还许可**：`TaskManager` 用 `Mutex<InnerState> + Condvar` 维护 `imports` 与 `analyses` 两条独立并发配额（默认各 2，范围 1–16），获取许可返回 `PermitGuard`；无论任务成功、失败还是早退，离开作用域时 `Drop` 必然释放并发计数并唤醒等待线程，彻底杜绝配额泄漏。
- **严格反序列化防模型幻觉字段**：为 `RawAnalysisOutput`、`EvidenceItem`、`SourceReference`、`NoveltyFinding` 等加上 `#[serde(deny_unknown_fields)]`，并在落盘前统一调用 `validate_evidence_items` / `validate_source_references` 检查 `(articleId, blockId)` 与去空白连续子串匹配，确保无效 JSON 与编造引文绝不入库。
- **只读历史库导入与原子回滚**：打开外部 `insightlens.db` 强制使用 `OpenFlags::SQLITE_OPEN_READ_ONLY` + `PRAGMA query_only = ON`，严禁触发源库迁移；目标库在单个事务内按引用顺序写入 21 张业务表并维护 `insightlens_id_map` 保证幂等重导；一旦事务失败，立即清理本次新建的图片文件，保留双方原有数据和共享图片。

### 6.19 ⭐ 迁移契约清洗、协作取消防竞态与「只清新建」资源保护 — 阶段 D–H 验收修复

对应代码：`src-tauri/src/services/task_manager.rs`、`src-tauri/src/services/insightlens_import_service.rs`、`src-tauri/src/services/asset_service.rs`

- **协作取消的终态一致性（避免 TOCTOU 竞态）**：在 [task_manager.rs](../src-tauri/src/services/task_manager.rs#L416-L437) 中，即使后台线程在收到 `cancel()` 的瞬间恰好完成并返回 `Ok(())`，`finish()` 仍先读取 `entry.cancel.load(Ordering::Relaxed)` 再决定终态，保证用户点取消后不会“先返回 true、最后却显示 completed”。TypeScript 对照：相当于在 `Promise` settle 前二次核对 `AbortSignal.aborted`。
- **边界清洗 vs 放宽校验**：[insightlens_import_service.rs](../src-tauri/src/services/insightlens_import_service.rs#L1649-L1688) 中的 `remap_references` 只在**历史库迁移边界**把旧版 8 字段 JSON 剥离为 Atlas 四字段 `SourceReference`，绝不为了迁就旧数据或小模型去移除领域层的 `#[serde(deny_unknown_fields)]`——核心不变量始终收紧，兼容逻辑只写在适配器入口。
- **「谁创建谁清理」的三元组返回值**：`AssetService::save_image_checked` 返回 `(rel_path, mime, created_new)`（只有真正新建磁盘文件时为 `true`），事务失败回滚只删除 `created_new == true` 的路径，防止内容寻址去重场景下回滚误删其他文章正在引用的共享图片。
- **按值传参 vs 借用传参（`E0308`）**：`list_articles(&self, filter: ArticleFilter)` 消费所有权，调用处直接传 `ArticleFilter::default()`；如果传 `&ArticleFilter::default()` 会报 `expected ArticleFilter, found &ArticleFilter`。只在确实不想移交所有权时给函数签名加 `&`。

### 6.20 ⭐ 部分唯一索引（Partial Unique Index）— Step B.1

对应代码：`src-tauri/src/db/migrations/019_project_resume_variants.sql`

- **`WHERE is_active = 1` 把业务不变量下沉给数据库**：同一个项目可以有多条 `is_active = 0` 的备选简历版本，但最多只能有 1 条 `is_active = 1` 的主版本。普通 `UNIQUE(project_id, is_active)` 会错误地连 `is_active = 0` 也限制成只能 1 条；加上 `WHERE is_active = 1` 后，SQLite 只对主版本强制唯一性，从存储根源杜绝并发切换导致“出现两个主版本”。
- **服务层切换主版本时的事务顺序**：后续 Step B.2 在同一个写事务里必须先将该项目旧主版本置为 `0`，再把目标版本置为 `1` 并同步镜像 `projects.resume_md`，避免触发唯一约束冲突。

### 6.21 ⭐ 主版本镜像一致性与跨服务按值传参 — Step B.2

对应代码：`src-tauri/src/services/resume_variant_service.rs`

- **单一写入事务维护跨表不变量**：`create`、`update`、`set_active`、`delete` 都在 `TransactionBehavior::Immediate` 内同时更新 `project_resume_variants` 和镜像列 `projects.resume_md`；删除主版本时自动提升 `updated_at DESC, id ASC` 的下一条记录为主版本（无剩余记录则清空镜像），消除双表状态漂移。
- **跨层复用避免重复造轮子**：直接给 [ai_service.rs](../src-tauri/src/services/ai_service.rs#L377-L389) 放宽 `pub(crate) fn call_chat_json_with_system`，保留既有的 NativeTLS、2 MiB 响应体上限、HTTP 状态码映射与围栏剥离逻辑，零新增 HTTP 代码。

### 6.22 ⭐ `Arc::clone` 跨 `spawn_blocking` 边界传递服务句柄 — Step B.3

对应代码：`src-tauri/src/commands/resume.rs`

- **为什么每个 Command 都要 `Arc::clone(&state.xxx)`**：Tauri 传进来的 `state: State<'_, AppState>` 只是一次请求生命周期内的借用引用，而 `run_blocking(move || ...)` 会把闭包发送到独立阻塞线程池执行，编译器要求闭包必须满足 `'static`（不借用栈上短命引用）。`Arc::clone` 只把原子引用计数 +1（零数据拷贝），把所有权安全移进后台线程，类似 TypeScript 传对象引用但由编译期杜绝悬垂指针。


## 阶段 I · 求职投递与项目、知识库联动伴学笔记

### 6.23 ⭐ 用 `serde_json::Map` 替代超大 `json!({...})` 宏字面量 & 契约驱动清理 — Step I1

对应代码：[archive.rs](../src-tauri/src/exporter/archive.rs#L336-L384)、[lib.rs](../src-tauri/src/lib.rs#L170-L205)

- **为什么保留 `serde_json::Map` 循环**：Rust 的 `serde_json::json!({ "a": ..., "b": ... })` 是声明宏（`macro_rules!`），编译期会把每个键值对递归展开成嵌套表达式；当全库导出的表数量超过 30–40 张时，编译器容易触碰默认的宏展开递归深度上限（`recursion limit reached`）。改用运行期 `let mut map = serde_json::Map::new(); for table in [...] { map.insert(...); }`，心智模型等价于 TypeScript 的 `const map: Record<string, unknown> = {}; for (const t of tables) map[t] = query(t)`，彻底消除编译期宏递归瓶颈，后续增删表也只需维护一处字符串切片。
- **`tauri-specta` 契约回收的闭环保障**：当从 `lib.rs` 的 `collect_commands![]` 移除下线命令并运行 `cargo test --lib export_bindings` 时，Rust 侧会自动重新生成 `src/bindings.ts` 并剔除废弃 DTO 与方法；此时 TypeScript `tsc --noEmit` 会立即在编译期标出前端任何残留的失效引用，杜绝“后端已删、前端还留着死调用”的运行时隐患。

### 6.24 ⭐ 部分索引（Partial Index）与外键删除语义分层 — Step I2

对应代码：[020_job_applications.sql](../src-tauri/src/db/migrations/020_job_applications.sql)、[migrations.rs](../src-tauri/src/db/migrations.rs#L920-L985)

- **部分索引 `WHERE note_id IS NOT NULL`**：早期很多面试轮次还没写面经，`note_id` 都是 `NULL`。加上 `WHERE note_id IS NOT NULL` 后，SQLite 只索引真正关联了笔记的行，既加快知识库反向引用查询（`WHERE note_id = ?1`），又避免给大量空值建无用索引项。
- **把「生命周期归属」刻进外键规则**：
  - `job_application_projects.project_id` → `ON DELETE CASCADE`：项目没了，关联行无意义，随父级清除。
  - `job_application_projects.variant_id` → `ON DELETE SET NULL`：删掉某个定制简历版本时，项目关联仍在，查询自动回退该项目默认主版本或 `projects.resume_md`。
  - `job_interview_rounds.note_id` → `ON DELETE SET NULL`：删掉面经笔记只断开链接，面试轮次与简评保留；反之删除投递记录只会级联删轮次，绝不连带删掉 `kb_notes` 里的面经笔记。

### 6.25 ⭐ 单一写事务四步串联与 `type-complexity` 结构体具名化 — Step I3

对应代码：[career_service.rs](../src-tauri/src/services/career_service.rs)、[link_service.rs](../src-tauri/src/services/link_service.rs#L215-L245)

- **单事务跨表联动（All-or-Nothing）**：`create_round_interview_note` 在同一个 `TransactionBehavior::Immediate` 写事务内完成「找/建根目录 `面经` → 新建预填模板的 `kb_notes` 并重建其搜索索引 → 回写 `job_interview_rounds.note_id` → 逐条 `INSERT OR IGNORE` 项目到笔记的 `references_note` 双向引用」，中途任一步失败（含 `?` 提前返回）时 `Transaction` 离开作用域自动回滚，绝不留下孤立空文件夹或悬空引用。
- **多字段 SQL 行用命名结构体而非超长元组**：`clippy::type_complexity` 提醒避免超过若干成员的元组（如 `Option<(String, String, ...)>`）。抽成私有的 `IndexableAppRow` 与 `RoundStats` 后，字段语义清晰自解释（`app.company` 远胜 `row.0`），也彻底杜绝取值下标错位风险。
- **三层回退查询 `COALESCE`**：在 SQL 里直接写 `COALESCE(v.content_md, av.content_md, p.resume_md)`，等价于 TypeScript 的 `explicitVariant?.content_md ?? activeVariant?.content_md ?? project.resume_md`，在数据库层一次完成“显式绑定版本 → 项目默认激活版本 → 兼容字段”的优先级解析，无需额外往返查询。

### 6.26 ⭐ 跨模块 `async` IPC 透传与端到端类型闭环 — Step I4

对应代码：[commands/career.rs](../src-tauri/src/commands/career.rs)、[lib.rs](../src-tauri/src/lib.rs#L305-L320)

- **极薄适配层模式**：13 个 Tauri Command 全部只做两件事：`Arc::clone(&state.career)` 把服务句柄引用计数 +1 移入闭包，再交由 `run_blocking` 放到后台阻塞线程池执行。`commands/` 零 SQL、零业务判断；同时 `cargo test --lib tests::export_bindings` 自动刷新 `src/bindings.ts`，为前端 `CommandPalette`、列表/看板与作战抽屉提供编译期强类型保护。

### 6.27 解析器的节点句柄与借用

在 [html_dom.rs](../src-tauri/src/services/article_importer/html_dom.rs#L264)，`TreeSink` 类似 TypeScript 的接口：应用实现接口，HTML 解析库通过接口询问元素身份和修改树结构。每个句柄保留节点编号与 `QualName`，后者含原始元素名和命名空间。`elem_name` 借用句柄里的名称，Rust 会限制引用的使用期限。节点身份比较仍使用编号，页面正文的提取则沿用节点树和可读性评分。

### 6.28 结构化错误与模型输出校验

- [AI 错误测试](../src-tauri/src/services/ai_service.rs#L627) 使用 `matches!` 取出 `Err(AppError::Internal(message))` 里的值。Rust 枚举可以携带数据，像带 `code` 的 TypeScript 联合类型。这里直接核对服务保留的上游消息，`Display` 的前缀只负责显示。
- [简历服务](../src-tauri/src/services/resume_variant_service.rs#L478) 使用 `retain_mut` 逐项核对草稿字段：修改内容并返回是否保留该项。找不到原文行动的项不会进入草稿；结果字段只有在验证或成果材料中找到原句时才保留。展示用 Markdown 在核对之后生成。
