//! 从宿主命令注册表生成穷尽分发。新增命令必须在此明确选择共享处理器、专用通道或桌面限定行为。

use qp_app::AiChatContextOptions;
use qp_domain::{
    AppError, ChatHistoryInput, CreatePromptInput, CreateQuestionBankInput, CreateQuestionInput,
    ErrorCode, FsrsRating, PracticeFinishInput, PracticeRecordInput, WrongBookPracticeResult,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::ai;
use crate::commands::ai_proxy::{get_runtime_target_with_state, prepare_chat_context_with_state};
use crate::commands::settings::TestApiConfigInput;
use crate::commands::typeset::TypesetExportOptions;
use crate::commands::{
    FileSaveResult, ai_cmd, ai_tools, draft, ingest, knowledge, mcp, media, practice, prompt_chat,
    question, question_bank, review, semantic_model, settings, stats, typeset, wrong_book,
};
use crate::state::AppState;

// 枚举名直接沿用 IPC 协议名，避免另行维护字符串清单。
macro_rules! bridge_commands {
    ($($name:ident),* $(,)?) => {
        #[allow(non_camel_case_types)]
        enum Command { $($name),* }

        impl Command {
            fn parse(name: &str) -> Result<Self, AppError> {
                match name {
                    $(stringify!($name) => Ok(Self::$name),)*
                    _ => Err(AppError::not_found(ErrorCode::NotFound, "未注册的桌面命令")),
                }
            }
        }
    };
}

crate::with_registered_commands!(bridge_commands);

fn parse_arg<T: DeserializeOwned>(value: &Value, key: &str) -> Result<T, AppError> {
    // 反序列化错误可能包含用户传入的配置或文件内容，只报告参数名。
    T::deserialize(value).map_err(|_| {
        AppError::validation(
            ErrorCode::ValidationFailed,
            format!("参数 {key} 格式不正确"),
        )
    })
}

fn arg_required<T: DeserializeOwned>(args: &Value, key: &str) -> Result<T, AppError> {
    let value = args.get(key).ok_or_else(|| {
        AppError::validation(ErrorCode::ValidationFailed, format!("缺少必需参数: {key}"))
    })?;
    parse_arg(value, key)
}

fn arg_optional<T: DeserializeOwned>(args: &Value, key: &str) -> Result<Option<T>, AppError> {
    args.get(key)
        .filter(|value| !value.is_null())
        .map(|value| parse_arg(value, key))
        .transpose()
}

fn to_json<T: serde::Serialize>(value: T) -> Result<Value, AppError> {
    serde_json::to_value(value).map_err(|_| AppError::internal("序列化响应失败"))
}

pub(super) async fn dispatch_command(
    state: &AppState,
    cmd: &str,
    args: &Value,
) -> Result<Value, AppError> {
    match Command::parse(cmd)? {
        // ==================== 题库管理 ====================
        Command::question_bank_create => {
            let data: CreateQuestionBankInput = arg_required(args, "data")?;
            to_json(question_bank::create_with_state(state, data).await?)
        }
        Command::question_bank_get_all => to_json(question_bank::get_all_with_state(state).await?),
        Command::question_bank_get_by_id => {
            let id: i64 = arg_required(args, "id")?;
            to_json(question_bank::get_by_id_with_state(state, id).await?)
        }
        Command::question_bank_update => {
            let id: i64 = arg_required(args, "id")?;
            let data: CreateQuestionBankInput = arg_required(args, "data")?;
            to_json(question_bank::update_with_state(state, id, data).await?)
        }
        Command::question_bank_delete => {
            let id: i64 = arg_required(args, "id")?;
            question_bank::delete_with_state(state, id).await?;
            Ok(Value::Null)
        }

        // ==================== 题目管理 ====================
        Command::question_create => {
            let data: CreateQuestionInput = arg_required(args, "data")?;
            let bank_id: i64 = arg_required(args, "bankId")?;
            to_json(question::create_with_state(state, data, bank_id).await?)
        }
        Command::question_create_batch | Command::csv_import => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let questions: Vec<CreateQuestionInput> = arg_required(args, "questions")?;
            to_json(question::create_batch_with_state(state, bank_id, questions).await?)
        }
        Command::question_get_by_bank_id => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let page = arg_optional::<u32>(args, "page")?;
            let page_size = arg_optional::<u32>(args, "pageSize")?;
            let question_type = arg_optional::<String>(args, "questionType")?;
            to_json(
                question::get_by_bank_id_with_state(state, bank_id, page, page_size, question_type)
                    .await?,
            )
        }
        Command::question_get_random => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let limit = arg_optional::<u32>(args, "limit")?;
            let question_type = arg_optional::<String>(args, "questionType")?;
            to_json(question::get_random_with_state(state, bank_id, limit, question_type).await?)
        }
        Command::question_get_by_id => {
            let id: i64 = arg_required(args, "id")?;
            to_json(question::get_by_id_with_state(state, id).await?)
        }
        Command::question_update => {
            let id: i64 = arg_required(args, "id")?;
            let data: CreateQuestionInput = arg_required(args, "data")?;
            to_json(question::update_with_state(state, id, data).await?)
        }
        Command::question_delete => {
            let ids: Vec<i64> = arg_required(args, "ids")?;
            question::delete_with_state(state, ids).await?;
            Ok(Value::Null)
        }
        Command::question_restore => {
            let ids: Vec<i64> = arg_required(args, "ids")?;
            to_json(question::restore_with_state(state, ids).await?)
        }
        Command::question_list_trash => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            to_json(question::list_trash_with_state(state, bank_id).await?)
        }
        Command::question_list_revisions => {
            let question_id: i64 = arg_required(args, "questionId")?;
            to_json(question::list_revisions_with_state(state, question_id).await?)
        }
        Command::question_search => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let keyword: String = arg_required(args, "keyword")?;
            let page = arg_optional::<u32>(args, "page")?;
            let page_size = arg_optional::<u32>(args, "pageSize")?;
            let question_type = arg_optional::<String>(args, "questionType")?;
            to_json(
                question::search_with_state(
                    state,
                    bank_id,
                    keyword,
                    page,
                    page_size,
                    question_type,
                )
                .await?,
            )
        }
        Command::question_find_duplicates => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            to_json(question::find_duplicates_with_state(state, bank_id).await?)
        }
        Command::question_find_semantic_duplicates => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let threshold = arg_optional::<f64>(args, "threshold")?;
            to_json(question::find_semantic_duplicates_with_state(state, bank_id, threshold).await?)
        }
        Command::question_find_similar => {
            let question_id: i64 = arg_required(args, "questionId")?;
            let limit = arg_optional::<u32>(args, "limit")?;
            to_json(question::find_similar_with_state(state, question_id, limit).await?)
        }
        Command::question_search_semantic => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            let query: String = arg_required(args, "query")?;
            let limit = arg_optional::<u32>(args, "limit")?;
            to_json(question::search_semantic_with_state(state, bank_id, query, limit).await?)
        }

        // ==================== 统计与数据库维护 ====================
        Command::stats_get_dashboard => to_json(stats::get_dashboard_with_state(state).await?),
        Command::stats_get_operation_logs => {
            let limit = arg_optional::<u32>(args, "limit")?;
            to_json(stats::get_operation_logs_with_state(state, limit).await?)
        }
        Command::stats_get_type_distribution => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            to_json(stats::get_type_distribution_with_state(state, bank_id).await?)
        }
        Command::stats_get_activity_heatmap => {
            let days = arg_optional::<u32>(args, "days")?;
            to_json(stats::get_activity_heatmap_with_state(state, days).await?)
        }
        Command::db_health_status => to_json(stats::db_health_status_with_state(state).await?),
        Command::db_list_changes_since => {
            let since_seq: i64 = arg_required(args, "sinceSeq")?;
            let limit = arg_optional::<u32>(args, "limit")?;
            to_json(stats::db_list_changes_since_with_state(state, since_seq, limit).await?)
        }
        Command::db_subscribe_changes => Err(AppError::validation(
            ErrorCode::ValidationFailed,
            "变更订阅请使用 /events 通道",
        )),
        Command::db_create_snapshot => {
            let target_path: String = arg_required(args, "targetPath")?;
            to_json(stats::db_create_snapshot_with_state(state, target_path).await?)
        }

        // ==================== 设置、配置、草稿与迁移 ====================
        Command::settings_get_theme => to_json(settings::get_theme_with_state(state).await?),
        Command::settings_set_theme => {
            settings::set_theme_with_state(state, arg_required(args, "theme")?).await?;
            Ok(Value::Null)
        }
        Command::settings_get_locale => to_json(settings::get_locale_with_state(state).await?),
        Command::settings_set_locale => {
            settings::set_locale_with_state(state, arg_required(args, "locale")?).await?;
            Ok(Value::Null)
        }
        Command::settings_get_wrong_book_threshold => {
            to_json(settings::get_wrong_book_threshold_with_state(state).await?)
        }
        Command::settings_set_wrong_book_threshold => {
            settings::set_wrong_book_threshold_with_state(state, arg_required(args, "threshold")?)
                .await?;
            Ok(Value::Null)
        }
        Command::settings_get_api_config => {
            to_json(settings::get_api_config_with_state(state).await?)
        }
        Command::settings_set_api_config => to_json(
            settings::set_api_config_with_state(state, arg_required(args, "config")?).await?,
        ),
        Command::settings_list_api_profiles => {
            to_json(settings::list_api_profiles_with_state(state).await?)
        }
        Command::settings_save_api_profile => to_json(
            settings::save_api_profile_with_state(state, arg_required(args, "input")?).await?,
        ),
        Command::settings_activate_api_profile => to_json(
            settings::activate_api_profile_with_state(state, arg_required(args, "profileId")?)
                .await?,
        ),
        Command::settings_delete_api_profile => to_json(
            settings::delete_api_profile_with_state(state, arg_required(args, "profileId")?)
                .await?,
        ),
        Command::settings_test_api_connection => {
            let config = arg_optional::<TestApiConfigInput>(args, "config")?;
            to_json(settings::test_api_connection_with_state(state, config).await?)
        }
        Command::migration_get_legacy_status => {
            to_json(settings::legacy_status_with_state(state).await?)
        }
        Command::migration_backup_and_replace_from_legacy => {
            let legacy_path: String = arg_required(args, "legacyPath")?;
            let confirmation: String = arg_required(args, "confirmation")?;
            to_json(
                settings::replace_from_legacy_with_state(state, legacy_path, confirmation).await?,
            )
        }
        Command::draft_save => {
            let data: Value = arg_required(args, "data")?;
            to_json(draft::save_with_state(state, data).await?)
        }
        Command::draft_load => to_json(draft::load_with_state(state).await?),
        Command::draft_clear => to_json(draft::clear_with_state(state).await?),

        // ==================== Prompt 与聊天历史 ====================
        Command::prompt_get_all => to_json(prompt_chat::prompt_get_all_with_state(state).await?),
        Command::prompt_get_by_id => {
            let id: i64 = arg_required(args, "id")?;
            to_json(prompt_chat::prompt_get_by_id_with_state(state, id).await?)
        }
        Command::prompt_create => {
            let data: CreatePromptInput = arg_required(args, "data")?;
            to_json(prompt_chat::prompt_create_with_state(state, data).await?)
        }
        Command::prompt_update => {
            let id: i64 = arg_required(args, "id")?;
            let data: CreatePromptInput = arg_required(args, "data")?;
            to_json(prompt_chat::prompt_update_with_state(state, id, data).await?)
        }
        Command::prompt_delete => {
            let id: i64 = arg_required(args, "id")?;
            to_json(prompt_chat::prompt_delete_with_state(state, id).await?)
        }
        Command::chat_history_save => {
            let data: ChatHistoryInput = arg_required(args, "data")?;
            to_json(prompt_chat::chat_history_save_with_state(state, data).await?)
        }
        Command::chat_history_update => {
            let id: i64 = arg_required(args, "id")?;
            let messages: Value = arg_required(args, "messages")?;
            to_json(prompt_chat::chat_history_update_with_state(state, id, messages).await?)
        }
        Command::chat_history_get_all => {
            let limit = arg_optional::<u32>(args, "limit")?;
            to_json(prompt_chat::chat_history_get_all_with_state(state, limit).await?)
        }
        Command::chat_history_get_by_id => {
            let id: i64 = arg_required(args, "id")?;
            to_json(prompt_chat::chat_history_get_by_id_with_state(state, id).await?)
        }
        Command::chat_history_delete => {
            let id: i64 = arg_required(args, "id")?;
            to_json(prompt_chat::chat_history_delete_with_state(state, id).await?)
        }

        // ==================== 练习、错题本、FSRS 与知识点 ====================
        Command::practice_save_record => {
            let record: PracticeRecordInput = arg_required(args, "record")?;
            to_json(practice::save_record_with_state(state, record).await?)
        }
        Command::practice_finish_session => {
            let input: PracticeFinishInput = arg_required(args, "input")?;
            to_json(practice::finish_session_with_state(state, input).await?)
        }
        Command::practice_get_records => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let limit = arg_optional::<u32>(args, "limit")?;
            to_json(practice::get_records_with_state(state, bank_id, limit).await?)
        }
        Command::practice_get_all_stats => {
            to_json(practice::get_all_stats_with_state(state).await?)
        }
        Command::wrong_book_get_counts_by_bank => {
            to_json(wrong_book::get_counts_by_bank_with_state(state).await?)
        }
        Command::wrong_book_get_items => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            let page = arg_optional::<u32>(args, "page")?;
            let page_size = arg_optional::<u32>(args, "pageSize")?;
            to_json(wrong_book::get_items_with_state(state, bank_id, page, page_size).await?)
        }
        Command::wrong_book_get_random_questions => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            let limit = arg_optional::<u32>(args, "limit")?;
            to_json(wrong_book::get_random_questions_with_state(state, bank_id, limit).await?)
        }
        Command::wrong_book_update_from_practice => {
            let results: Vec<WrongBookPracticeResult> = arg_required(args, "results")?;
            let threshold = arg_optional::<i64>(args, "threshold")?;
            to_json(wrong_book::update_from_practice_with_state(state, results, threshold).await?)
        }
        Command::wrong_book_remove_item => {
            let question_id: i64 = arg_required(args, "questionId")?;
            to_json(wrong_book::remove_item_with_state(state, question_id).await?)
        }
        Command::wrong_book_clear => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            to_json(wrong_book::clear_with_state(state, bank_id).await?)
        }
        Command::review_get_due_queue => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            let limit = arg_optional::<u32>(args, "limit")?;
            to_json(review::get_due_queue_with_state(state, bank_id, limit).await?)
        }
        Command::review_submit_rating => {
            let question_id: i64 = arg_required(args, "questionId")?;
            let rating: FsrsRating = arg_required(args, "rating")?;
            to_json(review::submit_rating_with_state(state, question_id, rating).await?)
        }
        Command::review_get_forecast => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            let days = arg_optional::<u32>(args, "days")?;
            to_json(review::get_forecast_with_state(state, bank_id, days).await?)
        }
        Command::review_optimize_parameters => {
            to_json(review::optimize_parameters_with_state(state).await?)
        }
        Command::knowledge_point_list => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            to_json(knowledge::kp_list_with_state(state, bank_id).await?)
        }
        Command::knowledge_point_create => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let name: String = arg_required(args, "name")?;
            let parent_id = arg_optional::<i64>(args, "parentId")?;
            to_json(knowledge::kp_create_with_state(state, bank_id, name, parent_id).await?)
        }
        Command::knowledge_point_delete => {
            let id: i64 = arg_required(args, "id")?;
            to_json(knowledge::kp_delete_with_state(state, id).await?)
        }
        Command::knowledge_point_link_question => {
            let question_id: i64 = arg_required(args, "questionId")?;
            let kp_ids: Vec<i64> = arg_required(args, "kpIds")?;
            to_json(knowledge::kp_link_question_with_state(state, question_id, kp_ids).await?)
        }
        Command::knowledge_point_get_mastery => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            to_json(knowledge::kp_get_mastery_with_state(state, bank_id).await?)
        }
        Command::knowledge_point_rename => {
            let id: i64 = arg_required(args, "id")?;
            let name: String = arg_required(args, "name")?;
            to_json(knowledge::kp_rename_with_state(state, id, name).await?)
        }
        Command::knowledge_point_merge => {
            let source_id: i64 = arg_required(args, "sourceId")?;
            let target_id: i64 = arg_required(args, "targetId")?;
            to_json(knowledge::kp_merge_with_state(state, source_id, target_id).await?)
        }
        Command::knowledge_point_list_question_links => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            to_json(knowledge::kp_list_question_links_with_state(state, bank_id).await?)
        }
        Command::knowledge_point_get_bank_overview => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            to_json(knowledge::kp_get_bank_overview_with_state(state, bank_id).await?)
        }
        Command::knowledge_point_auto_classify_local => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let force_rebuild = arg_optional::<bool>(args, "forceRebuild")?;
            to_json(
                knowledge::kp_auto_classify_local_with_state(state, bank_id, force_rebuild).await?,
            )
        }
        Command::knowledge_point_apply_ai_taxonomy => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let assignments: Vec<qp_domain::AutoKnowledgeAssignment> =
                arg_required(args, "assignments")?;
            let replace_auto = arg_optional::<bool>(args, "replaceAuto")?;
            to_json(
                knowledge::kp_apply_ai_taxonomy_with_state(
                    state,
                    bank_id,
                    assignments,
                    replace_auto,
                )
                .await?,
            )
        }
        Command::settings_get_auto_knowledge_ai_enabled => {
            to_json(settings::get_auto_knowledge_ai_enabled_with_state(state).await?)
        }
        Command::settings_set_auto_knowledge_ai_enabled => {
            let enabled: bool = arg_required(args, "enabled")?;
            to_json(settings::set_auto_knowledge_ai_enabled_with_state(state, enabled).await?)
        }

        // ==================== AI、文档摄取、排版、语义模型与 MCP ====================
        Command::ai_parse_questions => {
            let content: String = arg_required(args, "content")?;
            to_json(ai_cmd::parse_questions_with_state(state, content).await?)
        }
        Command::ai_parse_questions_from_images => {
            let images: Vec<ai::AiImageInput> = arg_required(args, "images")?;
            let extra_text = arg_optional::<String>(args, "extraText")?;
            to_json(
                ai_cmd::parse_questions_from_images_with_state(state, images, extra_text).await?,
            )
        }
        Command::ai_grade_answer => {
            let input: ai::AiGradeAnswerInput = arg_required(args, "input")?;
            to_json(ai_cmd::grade_answer_with_state(state, input).await?)
        }
        Command::ai_chat => {
            let messages: Vec<ai::AiMessage> = arg_required(args, "messages")?;
            let prompt_id = arg_optional::<i64>(args, "promptId")?;
            let context_options = arg_optional::<AiChatContextOptions>(args, "contextOptions")?;
            to_json(ai_cmd::chat_with_state(state, messages, prompt_id, context_options).await?)
        }
        Command::ai_import_questions_direct => {
            let content: String = arg_required(args, "content")?;
            let bank_id: i64 = arg_required(args, "bankId")?;
            to_json(ai_cmd::import_questions_direct_with_state(state, content, bank_id).await?)
        }
        Command::ai_get_runtime_target => to_json(get_runtime_target_with_state(state).await?),
        Command::ai_prepare_chat_context => {
            let messages: Vec<ai::AiMessage> = arg_required(args, "messages")?;
            let prompt_id = arg_optional::<i64>(args, "promptId")?;
            let context_options = arg_optional::<AiChatContextOptions>(args, "contextOptions")?;
            to_json(
                prepare_chat_context_with_state(state, messages, prompt_id, context_options)
                    .await?,
            )
        }
        Command::ai_proxy_abort => {
            let request_id: String = arg_required(args, "requestId")?;
            to_json(state.abort_ai_proxy_request(request_id.trim()))
        }
        Command::ai_tool_get_questions_by_ids => {
            let ids: Vec<i64> = arg_required(args, "ids")?;
            to_json(ai_tools::get_questions_by_ids_with_state(state, ids).await?)
        }
        Command::ai_tool_search_questions => {
            let query: String = arg_required(args, "query")?;
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            let limit = arg_optional::<u32>(args, "limit")?;
            to_json(ai_tools::search_questions_with_state(state, query, bank_id, limit).await?)
        }
        Command::ai_tool_list_bank_questions => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            let only_without_analysis = arg_optional::<bool>(args, "onlyWithoutAnalysis")?;
            let question_type = arg_optional::<String>(args, "questionType")?;
            let page = arg_optional::<u32>(args, "page")?;
            let page_size = arg_optional::<u32>(args, "pageSize")?;
            to_json(
                ai_tools::list_bank_questions_with_state(
                    state,
                    bank_id,
                    only_without_analysis,
                    question_type,
                    page,
                    page_size,
                )
                .await?,
            )
        }
        Command::ai_tool_get_bank_outline => {
            let bank_id: i64 = arg_required(args, "bankId")?;
            let only_without_analysis = arg_optional::<bool>(args, "onlyWithoutAnalysis")?;
            let question_type = arg_optional::<String>(args, "questionType")?;
            let page = arg_optional::<u32>(args, "page")?;
            let page_size = arg_optional::<u32>(args, "pageSize")?;
            to_json(
                ai_tools::get_bank_outline_with_state(
                    state,
                    bank_id,
                    only_without_analysis,
                    question_type,
                    page,
                    page_size,
                )
                .await?,
            )
        }
        Command::ai_tool_get_wrong_book_and_weakness => {
            let bank_id = arg_optional::<i64>(args, "bankId")?;
            let limit = arg_optional::<u32>(args, "limit")?;
            to_json(ai_tools::get_wrong_book_and_weakness_with_state(state, bank_id, limit).await?)
        }
        Command::document_extract_bytes => {
            let file_name: String = arg_required(args, "fileName")?;
            let data_base64: String = arg_required(args, "dataBase64")?;
            to_json(ingest::document_extract_bytes(file_name, data_base64).await?)
        }
        Command::typeset_preview_bank => {
            let options: TypesetExportOptions = arg_required(args, "options")?;
            to_json(typeset::preview_bank_with_state(state, options).await?)
        }
        Command::semantic_model_get_status => {
            to_json(semantic_model::build_status_with_state(state).await)
        }
        Command::semantic_model_abort_download => to_json(state.abort_semantic_download()),
        Command::semantic_model_set_backend => {
            let backend: String = arg_required(args, "backend")?;
            to_json(semantic_model::set_backend_with_state(state, backend).await?)
        }
        Command::semantic_model_delete => {
            to_json(semantic_model::delete_model_with_state(state).await?)
        }
        Command::mcp_get_status => to_json(mcp::get_status_with_state(state).await),
        Command::mcp_start => {
            let port = arg_optional::<u16>(args, "port")?;
            to_json(mcp::start_with_state(state, port).await?)
        }
        Command::mcp_stop => to_json(mcp::stop_with_state(state).await),
        Command::mcp_rotate_token => to_json(mcp::rotate_token_with_state(state).await),

        // ==================== 本地题目图片媒体库 ====================
        Command::media_save_image_base64 => {
            to_json(media::save_image_with_state(state, arg_required(args, "base64Data")?).await?)
        }

        // ==================== 网页采集伴随窗口（仅 Tauri 桌面原生可用） ====================
        Command::web_collector_open
        | Command::web_collector_navigate
        | Command::web_collector_nav_action
        | Command::web_collector_extract
        | Command::web_collector_list_pta_problem_sets
        | Command::web_collector_clear_session
        | Command::web_collector_close => Err(AppError::config(
            "学习通网页采集窗口依赖 Tauri 原生 WebView2，请在桌面端运行（开发态可使用 pnpm run tauri:dev:lite）",
        )),

        // ==================== 原生窗口 / 对话框命令在浏览器桥中的平滑处理 ====================
        Command::csv_select_file | Command::toml_select_file | Command::ingest_select_file => {
            Ok(Value::Null)
        }
        Command::csv_download_template
        | Command::csv_export
        | Command::typeset_export_bank
        | Command::anki_export_apkg => to_json(FileSaveResult {
            success: false,
            cancelled: Some(true),
            file_path: None,
            count: None,
        }),
        Command::app_check_update => Ok(json!({
            "hasUpdate": false,
            "currentVersion": format!("{} (dev-bridge)", env!("CARGO_PKG_VERSION")),
            "latestVersion": env!("CARGO_PKG_VERSION"),
            "releaseName": format!("v{}", env!("CARGO_PKG_VERSION")),
            "releaseNotes": "",
            "publishedAt": null,
            "htmlUrl": "https://github.com/Congmoow/QuestPilot/releases",
            "assetName": null,
            "assetUrl": null,
            "assetSize": null,
            "canDirectInstall": false
        })),
        Command::app_open_release_page => Ok(Value::Null),
        Command::get_file_icon => Ok(Value::String(String::new())),
        Command::ai_proxy_stream => Err(AppError::validation(
            ErrorCode::ValidationFailed,
            "AI 代理流请使用 /stream/ai-proxy 通道",
        )),
        Command::csv_parse_file
        | Command::toml_parse_file
        | Command::read_text_file
        | Command::read_image_data_url
        | Command::semantic_model_download
        | Command::ingest_parse_file
        | Command::document_extract_file
        | Command::app_download_and_install_update => Err(AppError::validation(
            ErrorCode::ValidationFailed,
            "此操作需要桌面应用，请在 Tauri 桌面窗口中执行",
        )),
    }
}
