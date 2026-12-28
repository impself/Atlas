//! IPC 适配层：只做参数反序列化并转调 services。不写 SQL、不含业务规则。
//!
//! Command 的错误类型是 `AppError`。Tauri 已为所有实现 `Serialize` 的类型提供了
//! `Into<InvokeError>` 转换，而 `AppError` 派生了 `Serialize`，所以这里不需要手写转换；
//! 再写一份会与 Tauri 的通用实现冲突（E0119）。

pub mod ai;
pub mod asset;
pub mod backup;
pub mod decision;
pub mod export;
pub mod harvest;
pub mod interview;
pub mod kb;
pub mod link;
pub mod pitfall;
pub mod project;
pub mod prompt;
pub mod search;
pub mod skill;
