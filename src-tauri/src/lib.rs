pub mod commands;
pub mod db;
pub mod domain;
pub mod services;

use std::path::Path;

use tauri::Manager;

use crate::services::project_service::ProjectService;

/// Tauri 全局共享状态，Command 通过 `State<'_, AppState>` 访问。
pub struct AppState {
    pub projects: ProjectService,
}

impl AppState {
    /// 打开（或新建）应用数据目录下的数据库，并组装全部 service。
    pub fn init(data_dir: &Path) -> domain::error::AppResult<Self> {
        let db = db::Db::open(data_dir)?;
        let events = domain::event::EventBus::new();
        Ok(Self {
            projects: ProjectService::new(db, events),
        })
    }
}

/// 强类型 IPC 的唯一配置入口。运行时与 `export_bindings` 测试共用同一份配置，
/// 保证导出的 TS 绑定与实际行为一致。
fn ipc_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new()
        // 失败的调用返回 { status: "error", error } 而不是直接 reject，
        // 错误类型才会出现在 TS 绑定里，前端才能按 code 穷举处理
        .error_handling(tauri_specta::ErrorHandlingMode::Result)
        // AGENTS.md 4.3：大整数导出为 number。本版本的 API 名是 dangerously_cast_bigints_to_number
        // （等价于旧文档里的 BigIntExportBehavior::Number）；超过 2^53 的整数会丢精度，
        // 所以传输类型里应避免使用 i64 / u64
        .dangerously_cast_bigints_to_number()
        // 领域类型没有使用分阶段的 serde 属性，关闭后不再生成 _Serialize / _Deserialize 双别名
        .disable_serde_phases()
        .commands(tauri_specta::collect_commands![
            commands::project::create_project,
            commands::project::list_projects,
        ])
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() -> tauri::Result<()> {
    let builder = ipc_builder();
    tauri::Builder::default()
        // 插件必须先在此 init，capabilities 里声明的对应权限才会在运行时生效
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(builder.invoke_handler())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            app.manage(AppState::init(&data_dir)?);
            Ok(())
        })
        .run(tauri::generate_context!())
}

#[cfg(test)]
mod tests {
    /// 通过 `cargo test` 无头生成并校验 `src/bindings.ts`（AGENTS.md 4.3）。
    /// 路径相对于 `src-tauri/`（Cargo 的 manifest 目录）。
    #[test]
    fn export_bindings() {
        super::ipc_builder()
            .export(
                specta_typescript::Typescript::default(),
                "../src/bindings.ts",
            )
            .expect("export src/bindings.ts");
    }
}
