use questpilot_tauri_lib::ai::{
    AiConfig, AiFileAttachment, AiGradeAnswerInput, AiImageInput, AiMessage, build_chat_request,
    build_chat_request_with_context, build_grade_answer_request, build_ocr_parse_request,
    build_parse_request, build_reqwest_headers, detect_provider, normalize_ai_parse_result,
    normalize_grade_answer_result, parse_api_response, parse_json_from_ai_content,
    split_markdown_into_chunks, test_connection,
};
use serde_json::json;

#[test]
fn direct_and_streaming_requests_use_the_same_validated_provider_headers() {
    use questpilot_tauri_lib::ai::protocol_for_name;
    for (origin, provider, header) in [
        ("https://api.example.org", "openai", "authorization"),
        ("https://api.anthropic.com", "anthropic", "x-api-key"),
        (
            "https://generativelanguage.googleapis.com",
            "gemini",
            "x-goog-api-key",
        ),
    ] {
        let config = AiConfig {
            api_key: "  artificial-test-value  ".into(),
            api_url: origin.into(),
            model_id: "model".into(),
        };
        let request = build_parse_request(&config, "题干", None).unwrap();
        let direct = build_reqwest_headers(&request.headers).unwrap();
        let mut streaming = reqwest::header::HeaderMap::new();
        protocol_for_name(provider)
            .apply_auth_headers(&config.api_key, &mut streaming)
            .unwrap();
        assert_eq!(direct[header], streaming[header]);
        assert!(direct[header].is_sensitive());
        assert!(streaming[header].is_sensitive());
        assert_eq!(
            direct.get("anthropic-version"),
            streaming.get("anthropic-version")
        );

        let invalid = AiConfig {
            api_key: "rejected-test-value\r\nx-invalid: value".into(),
            ..config
        };
        let err = build_parse_request(&invalid, "题干", None).unwrap_err();
        assert!(!err.contains("rejected-test-value"));
        let err = protocol_for_name(provider)
            .apply_auth_headers(&invalid.api_key, &mut streaming)
            .unwrap_err();
        assert!(!err.message.contains("rejected-test-value"));
    }
}

#[test]
fn request_debug_omits_credentials_and_user_content() {
    let config = AiConfig {
        api_key: "artificial-key-for-debug".into(),
        api_url: "https://api.example.org/secret-path".into(),
        model_id: "model".into(),
    };
    let request = build_parse_request(&config, "仅供测试的私有题目", None).unwrap();
    let debug = format!("{config:?} {request:?}");
    for private in [
        "artificial-key-for-debug",
        "secret-path",
        "仅供测试的私有题目",
    ] {
        assert!(!debug.contains(private));
    }
}

#[test]
fn ai_client_builds_openai_compatible_chat_request() {
    let config = AiConfig {
        api_key: "token-test".to_string(),
        api_url: "https://api.example.com".to_string(),
        model_id: "model-x".to_string(),
    };

    let request = build_chat_request(
        &config,
        vec![AiMessage {
            role: "user".to_string(),
            content: "解释二叉树".to_string(),
            ..Default::default()
        }],
        Some("用考研导师风格回答。".to_string()),
    )
    .expect("应能构造聊天请求");

    assert_eq!(request.url, "https://api.example.com/v1/chat/completions");
    assert_eq!(
        request.headers.get("Authorization").map(String::as_str),
        Some("Bearer token-test")
    );
    assert_eq!(request.body["model"], "model-x");
    assert_eq!(request.body["messages"][0]["role"], "system");
    assert_eq!(
        request.body["messages"][0]["content"],
        "用考研导师风格回答。"
    );
    assert_eq!(request.body["messages"][1]["content"], "解释二叉树");
}

#[test]
fn import_and_preview_use_the_same_typed_question_and_error_fields() {
    let response = json!({
        "questions": [
            {"type":"boolean", "content":"测试题", "answer":"正确"},
            {"type":"boolean", "answer":"缺少题干"}
        ],
        "chunkErrors": [
            {"chunkIndex": 2, "message": "上游超时", "raw": "不应转发的内容"},
            {"chunkIndex": "unknown"}
        ],
        "chunks": {"total": 3, "success": 2}
    });
    let preview = questpilot_tauri_lib::ai::parse_result_from_value(response.clone());
    let (questions, errors, parsed_count) = qp_app::AppServices::extract_ai_response(response);
    assert_eq!(parsed_count, 2);
    assert_eq!(questions.len(), 1);
    assert_eq!(questions[0].content, preview.questions[0].content);
    assert_eq!(json!(errors), json!(preview.chunk_errors));
    assert_eq!(
        json!(errors),
        json!([{"chunkIndex": 2, "message": "上游超时"}])
    );
    assert_eq!(preview.chunks.unwrap().total, 3);
}

#[test]
fn ai_client_builds_gemini_parse_request() {
    let config = AiConfig {
        api_key: "gemini-key".to_string(),
        api_url: "https://generativelanguage.googleapis.com".to_string(),
        model_id: "gemini-1.5-flash".to_string(),
    };

    let request = build_parse_request(&config, "1. Rust 适合做什么？", Some("第 1/2 块"))
        .expect("应能构造解析请求");

    assert_eq!(detect_provider(&config.api_url), "gemini");
    assert_eq!(
        request.url,
        "https://generativelanguage.googleapis.com/v1beta/models/gemini-1.5-flash:generateContent"
    );
    assert_eq!(
        request.headers.get("x-goog-api-key").map(String::as_str),
        Some("gemini-key")
    );
    assert_eq!(request.body["contents"][0]["role"], "user");
    assert!(
        request.body["contents"][0]["parts"][0]["text"]
            .as_str()
            .expect("用户消息应为文本")
            .contains("第 1/2 块")
    );
}

#[test]
fn ai_client_parses_fenced_json_and_normalizes_questions() {
    let parsed = parse_json_from_ai_content(
        r#"```json
{
  "questions": [
    {
      "type": "单选题",
      "content": "CPU 主要由什么组成？",
      "options": ["A. 运算器", "B. 显示器"],
      "answer": "选项A"
    },
    {
      "type": "判断题",
      "content": "栈是先进先出结构。",
      "answer": false
    }
  ]
}
```"#,
    )
    .expect("应能解析围栏 JSON");

    let normalized = normalize_ai_parse_result(parsed);
    assert_eq!(normalized["questions"][0]["type"], "single");
    assert_eq!(normalized["questions"][0]["options"][0]["id"], "A");
    assert_eq!(normalized["questions"][0]["answer"], "A");
    assert_eq!(normalized["questions"][1]["type"], "boolean");
    assert_eq!(normalized["questions"][1]["answer"], "错误");
}

#[test]
fn ai_client_splits_markdown_by_question_boundaries() {
    let text = "## 第一组\n\n1. 第一题内容很长\n\n2. 第二题内容很长\n\n3. 第三题内容很长";
    let chunks = split_markdown_into_chunks(text, 28);

    assert!(chunks.len() >= 2);
    assert!(chunks[0].contains("第一组") || chunks[0].contains("第一题"));
    assert!(chunks.iter().all(|chunk| !chunk.trim().is_empty()));
}

#[test]
fn ai_client_parses_chat_response_and_errors() {
    let response = parse_api_response(
        json!({
            "choices": [
                { "message": { "content": "答案是 A。" } }
            ]
        }),
        "openai",
        false,
    )
    .expect("应能解析聊天响应");

    assert_eq!(response["message"], "答案是 A。");
    assert!(
        parse_api_response(
            json!({ "error": { "message": "Key 无效" } }),
            "openai",
            false,
        )
        .is_err()
    );
}

#[test]
fn ai_client_appends_study_context_to_system_prompt_without_mutating_user_message() {
    let config = AiConfig {
        api_key: "token-test".to_string(),
        api_url: "https://api.example.com".to_string(),
        model_id: "model-x".to_string(),
    };

    let request = build_chat_request_with_context(
        &config,
        vec![AiMessage {
            role: "user".to_string(),
            content: "我最近哪些题库比较薄弱？".to_string(),
            ..Default::default()
        }],
        Some("请扮演严格高效的备考教练。".to_string()),
        Some("【QuestPilot 本地题库与学情上下文】\n- [题库#1] 计算机网络：平均正确率 62%"),
    )
    .expect("应能构造带学情上下文的聊天请求");

    let system_text = request.body["messages"][0]["content"]
        .as_str()
        .expect("system prompt 应为字符串");
    assert!(system_text.contains("请扮演严格高效的备考教练。"));
    assert!(system_text.contains("计算机网络：平均正确率 62%"));
    assert_eq!(
        request.body["messages"][1]["content"],
        "我最近哪些题库比较薄弱？"
    );
}

#[test]
fn ai_client_builds_multimodal_ocr_requests_for_openai_anthropic_and_gemini() {
    let sample_img = AiImageInput {
        mime_type: "image/png".to_string(),
        data: "data:image/png;base64,iVBORw0KGgo=".to_string(),
        name: Some("exam-page-1.png".to_string()),
    };

    // 1. OpenAI 兼容多模态格式
    let openai_cfg = AiConfig {
        api_key: "sk-test".to_string(),
        api_url: "https://api.openai.com".to_string(),
        model_id: "gpt-4o".to_string(),
    };
    let openai_req = build_ocr_parse_request(
        &openai_cfg,
        std::slice::from_ref(&sample_img),
        Some("只提取选择题"),
        None,
    )
    .expect("应能构造 OpenAI OCR 请求");
    let openai_parts = openai_req.body["messages"][1]["content"]
        .as_array()
        .expect("OpenAI 用户内容应为多模态数组");
    assert_eq!(openai_parts.len(), 2);
    assert_eq!(openai_parts[1]["type"], "image_url");
    assert_eq!(
        openai_parts[1]["image_url"]["url"],
        "data:image/png;base64,iVBORw0KGgo="
    );
    assert!(
        openai_parts[0]["text"]
            .as_str()
            .unwrap()
            .contains("只提取选择题")
    );

    // 2. Anthropic Claude 多模态格式
    let claude_cfg = AiConfig {
        api_key: "sk-ant".to_string(),
        api_url: "https://api.anthropic.com".to_string(),
        model_id: "claude-sonnet-4".to_string(),
    };
    let claude_req =
        build_ocr_parse_request(&claude_cfg, std::slice::from_ref(&sample_img), None, None)
            .expect("应能构造 Claude OCR 请求");
    let claude_parts = claude_req.body["messages"][0]["content"]
        .as_array()
        .expect("Claude 用户内容应为多模态数组");
    assert_eq!(claude_parts[1]["type"], "image");
    assert_eq!(claude_parts[1]["source"]["type"], "base64");
    assert_eq!(claude_parts[1]["source"]["media_type"], "image/png");
    assert_eq!(claude_parts[1]["source"]["data"], "iVBORw0KGgo=");

    // 3. Google Gemini 多模态格式
    let gemini_cfg = AiConfig {
        api_key: "gm-key".to_string(),
        api_url: "https://generativelanguage.googleapis.com".to_string(),
        model_id: "gemini-2.5-flash".to_string(),
    };
    let gemini_req =
        build_ocr_parse_request(&gemini_cfg, std::slice::from_ref(&sample_img), None, None)
            .expect("应能构造 Gemini OCR 请求");
    let gemini_parts = gemini_req.body["contents"][0]["parts"]
        .as_array()
        .expect("Gemini parts 应为多模态数组");
    assert_eq!(gemini_parts[1]["inline_data"]["mime_type"], "image/png");
    assert_eq!(gemini_parts[1]["inline_data"]["data"], "iVBORw0KGgo=");
}

#[test]
fn ai_client_builds_and_normalizes_fill_and_short_grading() {
    let cfg = AiConfig {
        api_key: "sk-grade".to_string(),
        api_url: "https://api.openai.com".to_string(),
        model_id: "gpt-4o-mini".to_string(),
    };

    // 1. 填空题判卷请求构造与结果对齐
    let fill_input = AiGradeAnswerInput {
        question_type: "fill".to_string(),
        question_content: "TCP 的中文全称是 ___，默认属于 OSI 第 ___ 层。".to_string(),
        reference_answer: "传输控制协议|传输".to_string(),
        user_answer: "传输控制协议。|传输层".to_string(),
        user_blanks: Some(vec!["传输控制协议。".to_string(), "传输层".to_string()]),
        reference_blanks: Some(vec!["传输控制协议".to_string(), "传输".to_string()]),
        analysis: Some("TCP 位于传输层".to_string()),
    };
    let fill_req = build_grade_answer_request(&cfg, &fill_input).expect("应能构造填空判卷请求");
    assert!(fill_req.expect_json);
    let user_msg = fill_req.body["messages"][1]["content"].as_str().unwrap();
    assert!(user_msg.contains("第 1 空"));
    assert!(user_msg.contains("第 2 空"));

    let normalized_fill = normalize_grade_answer_result(
        &json!({
            "isCorrect": true,
            "score": 100,
            "feedback": "两空语义与标准答案一致，忽略末尾句号。",
            "blankResults": [true, true]
        }),
        "fill",
        2,
    );
    assert!(normalized_fill.is_correct);
    assert_eq!(normalized_fill.score, 100);
    assert_eq!(normalized_fill.blank_results, vec![true, true]);

    // 填空部分正确时自动以全部空正确为准，并补齐长度
    let partial_fill = normalize_grade_answer_result(
        &json!({
            "isCorrect": true,
            "blankResults": [true],
            "feedback": "第 1 空正确，第 2 空未给出。"
        }),
        "fill",
        2,
    );
    assert!(!partial_fill.is_correct);
    assert_eq!(partial_fill.blank_results, vec![true, false]);
    assert_eq!(partial_fill.score, 50);

    // 2. 简答题判卷结果归一化与分数截断
    let short_res = normalize_grade_answer_result(
        &json!({
            "score": 88,
            "feedback": "要点完整，表述清晰。",
            "matchedPoints": ["SYN 请求", "SYN-ACK 确认", "ACK 建立连接"],
            "missingPoints": []
        }),
        "short",
        0,
    );
    assert!(short_res.is_correct);
    assert_eq!(short_res.score, 88);
    assert_eq!(short_res.matched_points.len(), 3);
    assert!(short_res.blank_results.is_empty());

    // 非填空/简答题型拒绝构造
    let bad_input = AiGradeAnswerInput {
        question_type: "single".to_string(),
        question_content: "单选".to_string(),
        reference_answer: "A".to_string(),
        user_answer: "A".to_string(),
        user_blanks: None,
        reference_blanks: None,
        analysis: None,
    };
    assert!(build_grade_answer_request(&cfg, &bad_input).is_err());
}

#[test]
fn ai_client_deduplicates_content_type_header_and_normalizes_versioned_urls() {
    let base_cases = [
        (
            "https://api.deepseek.com",
            "https://api.deepseek.com/v1/chat/completions",
        ),
        (
            "https://api.deepseek.com/v1",
            "https://api.deepseek.com/v1/chat/completions",
        ),
        (
            "https://open.bigmodel.cn/api/paas/v4",
            "https://open.bigmodel.cn/api/paas/v4/chat/completions",
        ),
        (
            "https://api.example.com/v1/chat/completions",
            "https://api.example.com/v1/chat/completions",
        ),
        (
            "https://api.anthropic.com/v1",
            "https://api.anthropic.com/v1/messages",
        ),
    ];

    for (input_url, expected_url) in base_cases {
        let cfg = AiConfig {
            api_key: "sk-test".to_string(),
            api_url: input_url.to_string(),
            model_id: "deepseek-chat".to_string(),
        };
        let req = build_chat_request(
            &cfg,
            vec![AiMessage {
                role: "user".to_string(),
                content: "hi".to_string(),
                ..Default::default()
            }],
            None,
        )
        .expect("应成功构造请求");
        assert_eq!(req.url, expected_url);

        let header_map = build_reqwest_headers(&req.headers).expect("应成功构建请求头");
        assert_eq!(
            header_map.get_all("content-type").iter().count(),
            1,
            "Content-Type 请求头必须严格只出现一次，防止被 Axum/DeepSeek 网关拒收"
        );
        assert_eq!(
            header_map.get("content-type").and_then(|v| v.to_str().ok()),
            Some("application/json")
        );
    }
}

#[tokio::test]
async fn ai_client_sends_single_content_type_header_on_wire() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("绑定本地回环端口失败");
    let addr = listener.local_addr().unwrap();

    let server = tokio::spawn(async move {
        let (mut socket, _) = listener.accept().await.expect("等待连接失败");
        let mut buf = vec![0u8; 8192];
        let n = socket.read(&mut buf).await.expect("读取 HTTP 请求失败");
        let raw = String::from_utf8_lossy(&buf[..n]).to_string();
        let header_section = raw.split("\r\n\r\n").next().unwrap_or("");
        let ct_lines: Vec<&str> = header_section
            .lines()
            .filter(|line| line.to_ascii_lowercase().starts_with("content-type:"))
            .collect();

        let body = r#"{"choices":[{"message":{"content":"你好！"}}]}"#;
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        socket.write_all(resp.as_bytes()).await.unwrap();
        ct_lines.into_iter().map(str::to_string).collect::<Vec<_>>()
    });

    let cfg = AiConfig {
        api_key: "sk-wire-test".to_string(),
        api_url: format!("http://{addr}"),
        model_id: "deepseek-chat".to_string(),
    };
    let result = test_connection(&cfg).await.expect("连接测试应成功");
    assert_eq!(result["success"], true);

    let ct_lines = server.await.unwrap();
    assert_eq!(
        ct_lines.len(),
        1,
        "实际发出的 HTTP 请求仅应包含 1 个 content-type 头，实际收到：{ct_lines:?}"
    );
    assert_eq!(
        ct_lines[0].to_ascii_lowercase(),
        "content-type: application/json"
    );
}

#[test]
fn ai_client_builds_multimodal_chat_requests_with_images_and_files() {
    let message = AiMessage {
        role: "user".to_string(),
        content: "请总结这个笔记并解释图中的题目".to_string(),
        images: Some(vec![AiImageInput {
            mime_type: "image/png".to_string(),
            data: "data:image/png;base64,iVBORw0KGgo=".to_string(),
            name: Some("problem.png".to_string()),
        }]),
        files: Some(vec![AiFileAttachment {
            name: "os-notes.md".to_string(),
            content: "# 死锁条件\n1. 互斥\n2. 占有并等待".to_string(),
            size: Some(42),
        }]),
    };

    // 1. OpenAI 兼容格式
    let openai_cfg = AiConfig {
        api_key: "sk-test".to_string(),
        api_url: "https://api.openai.com".to_string(),
        model_id: "gpt-4o".to_string(),
    };
    let openai_req = build_chat_request(&openai_cfg, vec![message.clone()], None)
        .expect("应成功构造多模态聊天请求");
    let parts = openai_req.body["messages"][1]["content"]
        .as_array()
        .expect("含图片的聊天消息应为多模态数组");
    assert_eq!(parts.len(), 2);
    let text_part = parts[0]["text"].as_str().unwrap();
    assert!(text_part.contains("请总结这个笔记"));
    assert!(text_part.contains("【附件文件：os-notes.md】"));
    assert!(text_part.contains("占有并等待"));
    assert_eq!(parts[1]["type"], "image_url");

    // 2. Claude 格式
    let claude_cfg = AiConfig {
        api_key: "sk-ant".to_string(),
        api_url: "https://api.anthropic.com".to_string(),
        model_id: "claude-sonnet-4".to_string(),
    };
    let claude_req = build_chat_request(&claude_cfg, vec![message.clone()], None)
        .expect("应成功构造 Claude 多模态聊天请求");
    let claude_parts = claude_req.body["messages"][0]["content"]
        .as_array()
        .expect("Claude 多模态内容应为数组");
    assert_eq!(claude_parts[1]["type"], "image");
    assert_eq!(claude_parts[1]["source"]["data"], "iVBORw0KGgo=");

    // 3. 仅文件无图片时退回纯字符串（兼容纯文本模型如 DeepSeek）
    let text_only_file_msg = AiMessage {
        role: "user".to_string(),
        content: String::new(),
        images: None,
        files: message.files,
    };
    let ds_cfg = AiConfig {
        api_key: "sk-ds".to_string(),
        api_url: "https://api.deepseek.com".to_string(),
        model_id: "deepseek-chat".to_string(),
    };
    let ds_req = build_chat_request(&ds_cfg, vec![text_only_file_msg], None)
        .expect("应成功构造仅含文本文件的对话请求");
    let ds_content = ds_req.body["messages"][1]["content"]
        .as_str()
        .expect("仅文本文件消息应输出字符串而非多模态数组");
    assert!(ds_content.contains("【附件文件：os-notes.md】"));
}
