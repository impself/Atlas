#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() -> tauri::Result<()> {
    tauri::Builder::default()
        // 插件必须先在此 init，capabilities 里声明的对应权限才会在运行时生效
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .run(tauri::generate_context!())
}

#[cfg(test)]
mod tests {
    #[test]
    fn smoke_check() {
        assert_eq!(2 + 2, 4);
    }
}
