pub mod commands;
pub mod db;
pub mod domain;
pub mod exporter;
pub mod services;

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use tauri::{
    AppHandle, Emitter, Manager,
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};

/// 托盘右键「退出 Atlas」通知前端 `useCloseGuard` 的事件名，确保退出前同样完成未落盘数据 flush。
const TRAY_QUIT_EVENT: &str = "atlas://request-quit";
const TRAY_MENU_SHOW_ID: &str = "tray_show";
const TRAY_MENU_QUIT_ID: &str = "tray_quit";

use crate::{
    exporter::archive::ExportService,
    services::{
        ai_service::AiService, asset_service::AssetService, backup_service::BackupService,
        career_service::CareerService, decision_service::DecisionService,
        harvest_service::HarvestService, insightlens_import_service::InsightLensImportService,
        interview_service::InterviewService, kb_service::KbService, link_service::LinkService,
        pitfall_service::PitfallService, project_service::ProjectService,
        prompt_service::PromptService, reading_ai_service::ReadingAiService,
        reading_learning_service::ReadingLearningService,
        reading_links_service::ReadingLinksService,
        reading_research_service::ReadingResearchService, reading_service::ReadingService,
        resume_variant_service::ResumeVariantService, search_service::SearchService,
        skill_service::SkillService, task_manager::TaskManager,
    },
};

/// Tauri 全局共享状态，Command 通过 `State<'_, AppState>` 访问。
pub struct AppState {
    pub projects: Arc<ProjectService>,
    pub skills: Arc<SkillService>,
    pub pitfalls: Arc<PitfallService>,
    pub decisions: Arc<DecisionService>,
    pub harvests: Arc<HarvestService>,
    pub interviews: Arc<InterviewService>,
    pub kb: Arc<KbService>,
    pub prompts: Arc<PromptService>,
    pub reading: Arc<ReadingService>,
    pub reading_ai: Arc<ReadingAiService>,
    pub reading_learning: Arc<ReadingLearningService>,
    pub reading_links: Arc<ReadingLinksService>,
    pub reading_research: Arc<ReadingResearchService>,
    pub insightlens_import: Arc<InsightLensImportService>,
    pub tasks: Arc<TaskManager>,
    pub links: Arc<LinkService>,
    pub career: Arc<CareerService>,
    pub ai: Arc<AiService>,
    pub resume_variants: Arc<ResumeVariantService>,
    pub search: Arc<SearchService>,
    pub assets: Arc<AssetService>,
    pub backups: Arc<BackupService>,
    pub exporter: Arc<ExportService>,
    pub quit_ack: Arc<AtomicBool>,
}

impl AppState {
    /// 打开（或新建）应用数据目录下的数据库，并组装全部 service。
    pub fn init(data_dir: &Path) -> domain::error::AppResult<Self> {
        let db = db::DbHandle::open(data_dir)?;
        let events = domain::event::EventBus::new();

        let projects = Arc::new(ProjectService::new(db.clone(), events.clone()));
        let skills = Arc::new(SkillService::new(db.clone(), events.clone()));
        let pitfalls = Arc::new(PitfallService::new(db.clone(), events.clone()));
        let decisions = Arc::new(DecisionService::new(db.clone(), events.clone()));
        let harvests = Arc::new(HarvestService::new(db.clone(), events.clone()));
        let interviews = Arc::new(InterviewService::new(db.clone(), events.clone()));
        let kb = Arc::new(KbService::new(db.clone(), events.clone()));
        let prompts = Arc::new(PromptService::new(db.clone(), events.clone()));
        let reading = Arc::new(ReadingService::new(db.clone(), events.clone()));
        let career = Arc::new(CareerService::new(db.clone(), events.clone()));
        let links = Arc::new(LinkService::new(db.clone(), events));
        let ai = Arc::new(AiService::new(data_dir, db.clone()));
        let resume_variants = Arc::new(ResumeVariantService::new(db.clone()));
        let tasks = Arc::new(TaskManager::default());
        let reading_ai = Arc::new(ReadingAiService::new(
            db.clone(),
            Arc::clone(&ai),
            Arc::clone(&reading),
            Arc::clone(&tasks),
        ));
        let reading_learning = Arc::new(ReadingLearningService::new(
            db.clone(),
            Arc::clone(&ai),
            Arc::clone(&reading_ai),
            Arc::clone(&tasks),
        ));
        let reading_links = Arc::new(ReadingLinksService::new(db.clone()));
        let insightlens_import = Arc::new(InsightLensImportService::new(db.clone()));
        let reading_research = Arc::new(ReadingResearchService::new(
            db.clone(),
            Arc::clone(&ai),
            Arc::clone(&reading),
            Arc::clone(&reading_ai),
            Arc::clone(&tasks),
        ));
        let search = Arc::new(SearchService::new(db.clone()));
        search.ensure_populated()?;
        let assets = Arc::new(AssetService::new(db.clone()));
        let backups = Arc::new(BackupService::new(db.clone()));
        let exporter = Arc::new(ExportService::new(
            db,
            Arc::clone(&projects),
            Arc::clone(&pitfalls),
            Arc::clone(&decisions),
            Arc::clone(&harvests),
            Arc::clone(&interviews),
            Arc::clone(&links),
        ));
        let quit_ack = Arc::new(AtomicBool::new(false));

        Ok(Self {
            projects,
            skills,
            pitfalls,
            decisions,
            harvests,
            interviews,
            kb,
            prompts,
            reading,
            reading_ai,
            reading_learning,
            reading_links,
            reading_research,
            insightlens_import,
            tasks,
            links,
            career,
            ai,
            resume_variants,
            search,
            assets,
            backups,
            exporter,
            quit_ack,
        })
    }
}

/// 强类型 IPC 的唯一配置入口。运行时与 `export_bindings` 测试共用同一份配置，
/// 保证导出的 TS 绑定与实际行为一致。
fn ipc_builder() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new()
        .error_handling(tauri_specta::ErrorHandlingMode::Result)
        .dangerously_cast_bigints_to_number()
        .disable_serde_phases()
        .commands(tauri_specta::collect_commands![
            // Projects
            commands::project::create_project,
            commands::project::scan_project_folder,
            commands::project::import_project_from_folder,
            commands::project::get_project,
            commands::project::list_projects,
            commands::project::list_project_cards,
            commands::project::update_project,
            commands::project::delete_project,
            // Project Resume Variants
            commands::resume::list_project_resume_variants,
            commands::resume::save_project_resume_variant,
            commands::resume::update_project_resume_variant,
            commands::resume::set_active_project_resume_variant,
            commands::resume::delete_project_resume_variant,
            commands::resume::ai_generate_project_resume_variants,
            // Skills
            commands::skill::create_skill,
            commands::skill::list_skills,
            commands::skill::search_skills,
            commands::skill::get_skill_evidence,
            commands::skill::update_skill,
            commands::skill::delete_skill,
            commands::skill::bind_skill_to_project,
            commands::skill::create_and_bind_skill,
            commands::skill::unbind_skill_from_project,
            commands::skill::update_project_skill_note,
            commands::skill::merge_skills,
            // Pitfalls
            commands::pitfall::create_pitfall,
            commands::pitfall::get_pitfall,
            commands::pitfall::list_pitfalls,
            commands::pitfall::update_pitfall,
            commands::pitfall::delete_pitfall,
            commands::pitfall::extract_star_from_pitfall,
            // Decisions
            commands::decision::create_decision,
            commands::decision::get_decision,
            commands::decision::list_decisions,
            commands::decision::update_decision,
            commands::decision::delete_decision,
            commands::decision::extract_star_from_decision,
            // Harvests
            commands::harvest::create_harvest,
            commands::harvest::get_harvest,
            commands::harvest::list_harvests,
            commands::harvest::update_harvest,
            commands::harvest::delete_harvest,
            // Interview questions
            commands::interview::create_interview_question,
            commands::interview::get_interview_question,
            commands::interview::list_interview_questions,
            commands::interview::update_interview_question,
            commands::interview::delete_interview_question,
            // Knowledge Base
            commands::kb::create_kb_folder,
            commands::kb::list_kb_folders,
            commands::kb::update_kb_folder,
            commands::kb::delete_kb_folder,
            commands::kb::create_kb_note,
            commands::kb::get_kb_note,
            commands::kb::mark_kb_note_accessed,
            commands::kb::list_kb_notes,
            commands::kb::update_kb_note,
            commands::kb::delete_kb_note,
            commands::kb::import_kb_markdown_file,
            commands::kb::import_kb_markdown_dir,
            commands::kb::export_kb_note_markdown,
            commands::kb::export_kb_folder_markdown,
            // Prompts
            commands::prompt::create_prompt_category,
            commands::prompt::list_prompt_categories,
            commands::prompt::update_prompt_category,
            commands::prompt::delete_prompt_category,
            commands::prompt::create_prompt,
            commands::prompt::get_prompt,
            commands::prompt::list_prompts,
            commands::prompt::list_prompt_tag_stats,
            commands::prompt::update_prompt,
            commands::prompt::record_prompt_used,
            commands::prompt::duplicate_prompt,
            commands::prompt::delete_prompt,
            commands::prompt::import_prompt_vault_db,
            // Reading Library (Stage D)
            commands::reading::save_article_from_url,
            commands::reading::list_articles,
            commands::reading::get_article,
            commands::reading::get_library_stats,
            commands::reading::set_article_favorite,
            commands::reading::set_article_reading_status,
            commands::reading::get_article_delete_impact,
            commands::reading::delete_article,
            // Reading AI & Tasks (Stage E)
            commands::reading_ai::list_reading_categories,
            commands::reading_ai::list_reading_tasks,
            commands::reading_ai::cancel_reading_task,
            commands::reading_ai::start_article_import_task,
            commands::reading_ai::get_reading_preferences,
            commands::reading_ai::save_reading_preferences,
            commands::reading_ai::get_reading_feedback,
            commands::reading_ai::set_reading_feedback,
            commands::reading_ai::clear_reading_feedback,
            commands::reading_ai::list_article_analyses,
            commands::reading_ai::start_article_analysis,
            commands::reading_ai::get_article_classification,
            commands::reading_ai::start_article_classification,
            commands::reading_ai::set_article_category,
            commands::reading_ai::get_tag_graph,
            commands::reading_ai::upsert_tag_alias,
            commands::reading_ai::delete_tag_alias,
            commands::reading_ai::upsert_tag_relation,
            commands::reading_ai::delete_tag_relation,
            commands::reading_ai::generate_tag_merge_suggestions,
            commands::reading_ai::confirm_tag_merge,
            commands::reading_ai::reject_tag_merge,
            // Reading Assistant & Research (Stage F)
            commands::reading_research::list_article_chat_turns,
            commands::reading_research::start_article_chat,
            commands::reading_research::clear_article_chat,
            commands::reading_research::list_article_chat_memories,
            commands::reading_research::save_article_chat_memory,
            commands::reading_research::update_article_chat_memory,
            commands::reading_research::delete_article_chat_memory,
            commands::reading_research::search_article_passages,
            commands::reading_research::list_research_reports,
            commands::reading_research::get_research_report,
            commands::reading_research::start_reading_research,
            // Reading Notes, Topics, Practice & Profile (Stage G)
            commands::reading_learning::list_reading_notes,
            commands::reading_learning::create_reading_note,
            commands::reading_learning::update_reading_note,
            commands::reading_learning::list_practice_runs,
            commands::reading_learning::save_practice_run,
            commands::reading_learning::delete_practice_run,
            commands::reading_learning::list_reading_topics,
            commands::reading_learning::get_reading_topic,
            commands::reading_learning::save_reading_topic,
            commands::reading_learning::add_article_to_topic,
            commands::reading_learning::remove_article_from_topic,
            commands::reading_learning::add_note_to_topic,
            commands::reading_learning::remove_note_from_topic,
            commands::reading_learning::delete_reading_topic,
            commands::reading_learning::list_topic_reports,
            commands::reading_learning::start_topic_qa,
            commands::reading_learning::start_article_novelty,
            commands::reading_learning::get_reader_profile_stats,
            commands::reading_learning::list_reader_insights,
            commands::reading_learning::start_reader_profile_insight,
            // Cross-entity Links & InsightLens Import (Stage H)
            commands::reading_h::link_reading_entity,
            commands::reading_h::unlink_reading_entity,
            commands::reading_h::list_reading_links_by_source,
            commands::reading_h::list_reading_links_by_target,
            commands::reading_h::get_skill_reading_links,
            commands::reading_h::preview_insightlens_import,
            commands::reading_h::run_insightlens_import,
            // Cross-entity Links (Stage C)
            commands::link::add_note_reference,
            commands::link::remove_note_reference,
            commands::link::list_referenced_notes,
            commands::link::get_note_backlinks,
            commands::link::extract_note_from_pitfall,
            commands::link::list_derived_notes_from_pitfall,
            // Career Applications (Stage I)
            commands::career::list_job_applications,
            commands::career::get_job_application,
            commands::career::create_job_application,
            commands::career::update_job_application,
            commands::career::set_job_application_projects,
            commands::career::delete_job_application,
            commands::career::create_interview_round,
            commands::career::update_interview_round,
            commands::career::delete_interview_round,
            commands::career::create_round_interview_note,
            commands::career::bind_round_existing_note,
            commands::career::unbind_round_note,
            commands::career::list_project_applications,
            // AI Assistant
            commands::ai::get_ai_config,
            commands::ai::save_ai_config,
            commands::ai::test_ai_connection,
            commands::ai::ai_analyze_project,
            commands::ai::ai_analyze_pitfall,
            commands::ai::ai_polish_harvest,
            commands::ai::ai_review_interview_answer,
            commands::ai::ai_analyze_note,
            commands::ai::ai_optimize_prompt,
            // Search
            commands::search::search_global,
            commands::search::rebuild_search_index,
            // Assets
            commands::asset::save_image_asset,
            commands::asset::scan_orphan_assets,
            commands::asset::cleanup_orphan_assets,
            // Export
            commands::export::preview_project_markdown,
            commands::export::export_project_markdown,
            commands::export::export_full_zip,
            commands::export::import_full_zip,
            commands::export::export_full_json,
            // Backup & system paths
            commands::backup::list_backups,
            commands::backup::create_manual_backup,
            commands::backup::restore_backup_snapshot,
            commands::backup::get_startup_warnings,
            commands::backup::get_data_dir,
            commands::backup::open_local_path,
            commands::backup::ack_quit_request,
        ])
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() -> tauri::Result<()> {
    let builder = ipc_builder();
    let specta_handler = builder.invoke_handler();
    let raw_asset_handler = move |invoke: tauri::ipc::Invoke<tauri::Wry>| -> bool {
        let handler: fn(tauri::ipc::Invoke<tauri::Wry>) -> bool =
            tauri::generate_handler![commands::asset::save_image_asset_raw];
        handler(invoke)
    };
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(move |invoke: tauri::ipc::Invoke<tauri::Wry>| {
            if invoke.message.command() == "save_image_asset_raw" {
                raw_asset_handler(invoke)
            } else {
                specta_handler(invoke)
            }
        })
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            let state = AppState::init(&data_dir)?;
            let task_handle = app.handle().clone();
            let stream_handle = app.handle().clone();
            state.tasks.set_sinks(
                Arc::new(move |snap| {
                    let _ = task_handle.emit("reading-task-updated", snap);
                }),
                Arc::new(move |evt| {
                    let _ = stream_handle.emit("reading-task-stream", evt);
                }),
            );
            app.manage(state);
            setup_tray(app)?;
            Ok(())
        })
        .build(tauri::generate_context!())?
        .run(|app, event| {
            if let tauri::RunEvent::ExitRequested { .. } | tauri::RunEvent::Exit = event
                && let Some(state) = app.try_state::<AppState>()
            {
                state.tasks.cancel_all();
            }
        });
    Ok(())
}

fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// 注册右下角系统托盘：左键唤起主窗口，右键提供「显示主窗口」与受防丢守卫保护的「退出 Atlas」。
fn setup_tray(app: &mut tauri::App) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, TRAY_MENU_SHOW_ID, "显示主窗口", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, TRAY_MENU_QUIT_ID, "退出 Atlas", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &separator, &quit_item])?;

    let mut tray_builder = TrayIconBuilder::with_id("atlas-tray")
        .menu(&menu)
        .tooltip("Atlas")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            TRAY_MENU_SHOW_ID => show_main_window(app),
            TRAY_MENU_QUIT_ID => {
                if app.get_webview_window("main").is_some() {
                    let ack = app.state::<AppState>().quit_ack.clone();
                    ack.store(false, Ordering::SeqCst);
                    let _ = app.emit(TRAY_QUIT_EVENT, ());
                    // 超时兜底：仅当渲染进程 3 秒内连 ACK 都未回传（疑似卡死/崩溃）时强制退出，
                    // 若已回传 ACK 说明防丢守卫正在正常运行（或正在弹窗等待用户处理），绝不强杀丢数据。
                    let handle = app.clone();
                    std::thread::spawn(move || {
                        for _ in 0..30 {
                            std::thread::sleep(Duration::from_millis(100));
                            if ack.load(Ordering::SeqCst) {
                                return;
                            }
                        }
                        handle.exit(0);
                    });
                } else {
                    app.exit(0);
                }
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main_window(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon().cloned() {
        tray_builder = tray_builder.icon(icon);
    }

    // 显式托管进 AppState 生命周期：Tauri 文档说明 TrayIcon 引用归零时会被移除。
    let tray = tray_builder.build(app)?;
    app.manage(tray);
    Ok(())
}

#[cfg(test)]
mod tests {
    /// 通过 `cargo test` 无头生成并校验 `src/bindings.ts`（AGENTS.md 4.3）。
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
