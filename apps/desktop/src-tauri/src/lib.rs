pub mod ai;
mod change_feed;
pub mod commands;
pub mod csv_tools;
#[cfg(feature = "dev-bridge")]
pub mod dev_bridge;
pub mod error;
pub mod host_services;
pub mod http_client;
pub mod security;
pub mod state;
pub mod toml_tools;

use commands::{
    ai_cmd::{
        ai_chat, ai_grade_answer, ai_import_questions_direct, ai_parse_questions,
        ai_parse_questions_from_images,
    },
    ai_proxy::{ai_get_runtime_target, ai_prepare_chat_context, ai_proxy_abort, ai_proxy_stream},
    ai_tools::{
        ai_tool_get_bank_outline, ai_tool_get_questions_by_ids,
        ai_tool_get_wrong_book_and_weakness, ai_tool_list_bank_questions, ai_tool_search_questions,
    },
    csv::{csv_download_template, csv_export, csv_import, csv_parse_file, csv_select_file},
    database_path,
    draft::{draft_clear, draft_load, draft_save},
    icon::get_file_icon,
    ingest::{
        anki_export_apkg, document_extract_bytes, document_extract_file, ingest_parse_file,
        ingest_select_file,
    },
    knowledge::{
        knowledge_point_apply_ai_taxonomy, knowledge_point_auto_classify_local,
        knowledge_point_create, knowledge_point_delete, knowledge_point_get_bank_overview,
        knowledge_point_get_mastery, knowledge_point_link_question, knowledge_point_list,
        knowledge_point_list_question_links, knowledge_point_merge, knowledge_point_rename,
    },
    legacy_candidates,
    mcp::{mcp_get_status, mcp_rotate_token, mcp_start, mcp_stop},
    media::media_save_image_base64,
    practice::{
        practice_finish_session, practice_get_all_stats, practice_get_records, practice_save_record,
    },
    prompt_chat::{
        chat_history_delete, chat_history_get_all, chat_history_get_by_id, chat_history_save,
        chat_history_update, prompt_create, prompt_delete, prompt_get_all, prompt_get_by_id,
        prompt_update,
    },
    question::{
        question_create, question_create_batch, question_delete, question_find_duplicates,
        question_find_semantic_duplicates, question_find_similar, question_get_by_bank_id,
        question_get_by_id, question_get_random, question_list_revisions, question_list_trash,
        question_restore, question_search, question_search_semantic, question_update,
    },
    question_bank::{
        question_bank_create, question_bank_delete, question_bank_get_all, question_bank_get_by_id,
        question_bank_update,
    },
    review::{
        review_get_due_queue, review_get_forecast, review_optimize_parameters, review_submit_rating,
    },
    semantic_model::{
        semantic_model_abort_download, semantic_model_delete, semantic_model_download,
        semantic_model_get_status, semantic_model_set_backend,
    },
    settings::{
        migration_backup_and_replace_from_legacy, migration_get_legacy_status,
        settings_activate_api_profile, settings_delete_api_profile, settings_get_api_config,
        settings_get_auto_knowledge_ai_enabled, settings_get_locale, settings_get_theme,
        settings_get_wrong_book_threshold, settings_list_api_profiles, settings_save_api_profile,
        settings_set_api_config, settings_set_auto_knowledge_ai_enabled, settings_set_locale,
        settings_set_theme, settings_set_wrong_book_threshold, settings_test_api_connection,
    },
    stats::{
        db_create_snapshot, db_health_status, db_list_changes_since, db_subscribe_changes,
        stats_get_activity_heatmap, stats_get_dashboard, stats_get_operation_logs,
        stats_get_type_distribution,
    },
    toml::{read_image_data_url, read_text_file, toml_parse_file, toml_select_file},
    typeset::{typeset_export_bank, typeset_preview_bank},
    updater::{app_check_update, app_download_and_install_update, app_open_release_page},
    web_collector::{
        WebCollectorEvent, web_collector_clear_session, web_collector_close, web_collector_extract,
        web_collector_list_pta_problem_sets, web_collector_nav_action, web_collector_navigate,
        web_collector_open,
    },
    wrong_book::{
        wrong_book_clear, wrong_book_get_counts_by_bank, wrong_book_get_items,
        wrong_book_get_random_questions, wrong_book_remove_item, wrong_book_update_from_practice,
    },
};
use qp_domain::{AppError, DbChangedBatch, QuestionRecord, ReviewState};
use state::AppState;
use tauri::{DragDropEvent, Manager, WindowEvent};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use tauri_specta::{Builder as SpectaBuilder, Event, collect_commands, collect_events};

/// 数据库事务提交后的强类型广播事件（前端通过 `events.dbChangedEvent.listen` 订阅）。
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, specta::Type, tauri_specta::Event)]
pub struct DbChangedEvent(pub DbChangedBatch);

/// 同一份注册表驱动 Tauri 命令、命令名清单和开发桥的穷尽匹配。
macro_rules! with_registered_commands {
    ($callback:ident) => {
        $callback! {
            question_bank_create,
            question_bank_get_all,
            question_bank_get_by_id,
            question_bank_update,
            question_bank_delete,
            question_create,
            question_create_batch,
            question_get_by_bank_id,
            question_get_random,
            question_get_by_id,
            question_update,
            question_delete,
            question_restore,
            question_list_trash,
            question_list_revisions,
            question_search,
            question_find_duplicates,
            stats_get_dashboard,
            stats_get_operation_logs,
            stats_get_type_distribution,
            db_health_status,
            db_list_changes_since,
            db_subscribe_changes,
            db_create_snapshot,
            settings_get_theme,
            settings_set_theme,
            settings_get_locale,
            settings_set_locale,
            settings_get_api_config,
            settings_set_api_config,
            settings_list_api_profiles,
            settings_save_api_profile,
            settings_activate_api_profile,
            settings_delete_api_profile,
            settings_test_api_connection,
            migration_get_legacy_status,
            migration_backup_and_replace_from_legacy,
            ai_parse_questions,
            ai_parse_questions_from_images,
            ai_grade_answer,
            ai_chat,
            ai_import_questions_direct,
            ai_get_runtime_target,
            ai_prepare_chat_context,
            ai_proxy_stream,
            ai_proxy_abort,
            ai_tool_get_questions_by_ids,
            ai_tool_search_questions,
            ai_tool_list_bank_questions,
            ai_tool_get_bank_outline,
            ai_tool_get_wrong_book_and_weakness,
            settings_get_wrong_book_threshold,
            settings_set_wrong_book_threshold,
            draft_save,
            draft_load,
            draft_clear,
            prompt_get_all,
            prompt_get_by_id,
            prompt_create,
            prompt_update,
            prompt_delete,
            chat_history_save,
            chat_history_update,
            chat_history_get_all,
            chat_history_get_by_id,
            chat_history_delete,
            practice_save_record,
            practice_finish_session,
            practice_get_records,
            practice_get_all_stats,
            wrong_book_get_counts_by_bank,
            wrong_book_get_items,
            wrong_book_get_random_questions,
            wrong_book_update_from_practice,
            wrong_book_remove_item,
            wrong_book_clear,
            csv_download_template,
            csv_select_file,
            csv_parse_file,
            csv_import,
            csv_export,
            toml_select_file,
            toml_parse_file,
            read_text_file,
            read_image_data_url,
            get_file_icon,
            review_get_due_queue,
            review_submit_rating,
            review_get_forecast,
            review_optimize_parameters,
            stats_get_activity_heatmap,
            knowledge_point_list,
            knowledge_point_create,
            knowledge_point_delete,
            knowledge_point_link_question,
            knowledge_point_get_mastery,
            knowledge_point_rename,
            knowledge_point_merge,
            knowledge_point_list_question_links,
            knowledge_point_get_bank_overview,
            knowledge_point_auto_classify_local,
            knowledge_point_apply_ai_taxonomy,
            settings_get_auto_knowledge_ai_enabled,
            settings_set_auto_knowledge_ai_enabled,
            question_find_semantic_duplicates,
            question_find_similar,
            question_search_semantic,
            semantic_model_get_status,
            semantic_model_download,
            semantic_model_abort_download,
            semantic_model_set_backend,
            semantic_model_delete,
            typeset_preview_bank,
            typeset_export_bank,
            ingest_select_file,
            ingest_parse_file,
            document_extract_file,
            document_extract_bytes,
            anki_export_apkg,
            mcp_get_status,
            mcp_start,
            mcp_stop,
            mcp_rotate_token,
            media_save_image_base64,
            app_check_update,
            app_download_and_install_update,
            app_open_release_page,
            web_collector_open,
            web_collector_navigate,
            web_collector_nav_action,
            web_collector_extract,
            web_collector_list_pta_problem_sets,
            web_collector_clear_session,
            web_collector_close,
        }
    };
}

#[cfg(feature = "dev-bridge")]
pub(crate) use with_registered_commands;

macro_rules! command_name_slice {
    ($($cmd:ident),* $(,)?) => {
        &[$(stringify!($cmd)),*]
    };
}

/// 宿主已注册的全部 Tauri IPC 命令名清单（与 `collect_commands!` 单源同构）。
pub const REGISTERED_COMMAND_NAMES: &[&str] = with_registered_commands!(command_name_slice);

/// 构建统一的 Tauri + Specta IPC 契约，供运行时与 TypeScript 绑定导出共用。
pub fn specta_builder() -> SpectaBuilder<tauri::Wry> {
    SpectaBuilder::<tauri::Wry>::new()
        .commands(with_registered_commands!(collect_commands))
        .events(collect_events![DbChangedEvent, WebCollectorEvent])
        .typ::<AppError>()
        .typ::<QuestionRecord>()
        .typ::<ReviewState>()
        .dangerously_cast_bigints_to_number()
        .disable_serde_phases()
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let specta = specta_builder();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .register_uri_scheme_protocol("qp-media", |ctx, request| {
            commands::media::serve_qp_media_request(ctx.app_handle(), request)
        })
        .invoke_handler(specta.invoke_handler())
        .setup(move |app| {
            specta.mount_events(app);

            let handle = app.handle();
            let db_path =
                database_path(handle).map_err(|e| std::io::Error::other(e.to_string()))?;
            let candidates =
                legacy_candidates(handle).map_err(|e| std::io::Error::other(e.to_string()))?;
            let state = match tauri::async_runtime::block_on(AppState::initialize(db_path, &candidates)) {
                Ok(state) => state,
                Err(err) => {
                    // 初始化失败时不展示空题库。主线程必须保持事件循环运行，等用户读完再退出。
                    if let Some(window) = handle.get_webview_window("main") {
                        let _ = window.hide();
                    }
                    let exit_handle = handle.clone();
                    handle.dialog()
                        .message(format!("无法打开本地数据库。请保留原数据库和 backups 目录，排除故障后重新启动。\n\n{err}"))
                        .title("QuestPilot 启动失败")
                        .kind(MessageDialogKind::Error)
                        .show(move |_| exit_handle.exit(1));
                    return Ok(());
                }
            };

            // 后台桥接 SQLite 提交广播到 Tauri 强类型事件 DbChangedEvent
            let feed = change_feed::ChangeFeed::subscribe(&state);
            let emit_handle = handle.clone();
            tauri::async_runtime::spawn(async move {
                feed.forward(None, |batch| {
                    if let Err(err) = DbChangedEvent(batch).emit(&emit_handle) {
                        tracing::debug!(error = %err, "推送 DbChangedEvent 失败");
                    }
                    std::future::ready(true)
                })
                .await;
            });

            app.manage(state);
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main"
                && matches!(
                    event,
                    WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed
                )
            {
                commands::web_collector::shutdown_collector_on_app_exit(window.app_handle());
            }
            if let WindowEvent::DragDrop(drag_event) = event
                && let Some(state) = window.try_state::<AppState>()
            {
                match drag_event {
                    DragDropEvent::Enter { paths, .. } | DragDropEvent::Drop { paths, .. } => {
                        state.authorize_dropped_paths(paths);
                    }
                    _ => {}
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("启动 QuestPilot Tauri 应用失败");
}

#[cfg(test)]
mod bindings_export {
    use std::fs;
    use std::path::PathBuf;

    use specta_typescript::Typescript;

    use super::specta_builder;

    #[test]
    fn export_typescript_bindings() {
        let out_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../packages/bindings/src/index.ts");
        if let Some(parent) = out_path.parent() {
            fs::create_dir_all(parent).expect("创建 packages/bindings/src 目录失败");
        }

        let exporter = Typescript::default().header(
            "// @generated by tauri-specta — DO NOT EDIT MANUALLY\n// Regenerate via: pnpm run bindings:export\n",
        );
        specta_builder()
            .export(exporter, &out_path)
            .expect("导出 TypeScript IPC 绑定失败");

        // 统一规范为 LF 换行，避免 Windows / Linux CI 出现伪漂移
        let content = fs::read_to_string(&out_path).expect("读取生成绑定失败");
        let normalized = content.replace("\r\n", "\n");
        if normalized != content {
            fs::write(out_path, normalized).expect("写入规范化 LF 绑定失败");
        }
    }
}
