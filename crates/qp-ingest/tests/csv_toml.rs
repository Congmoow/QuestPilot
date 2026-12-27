use qp_domain::Question;
use qp_ingest::{export_questions_to_csv, parse_csv_content, parse_toml_content};
use serde_json::json;

#[test]
fn csv_fill_parser_ignores_identifier_underscores_and_main_call() {
    let content = [
        "题型,题干,选项A,选项B,选项C,选项D,选项E,选项F,答案,解析",
        "填空题,变量 user_id 和 __init__ 以及 main() 不算空栏，真正空栏是___,,,,,,,答案,",
    ]
    .join("\n");

    let result = parse_csv_content(&content).expect("CSV 应能解析");

    assert_eq!(result.valid.len(), 1);
    assert!(result.errors.is_empty());
    assert_eq!(result.valid[0].r#type, "fill");
}

#[test]
fn toml_fill_parser_ignores_identifier_underscores_and_main_call() {
    let content = r#"
[[questions]]
type = "填空"
content = "变量 user_id 和 __init__ 以及 main() 不算空栏，真正空栏是___"
answer = "答案"
"#;

    let result = parse_toml_content(content).expect("TOML 应能解析");

    assert_eq!(result.valid.len(), 1);
    assert!(result.errors.is_empty());
    assert_eq!(result.valid[0].r#type, "fill");
}

#[test]
fn csv_and_toml_share_the_same_question_type_aliases() {
    let csv = parse_csv_content(
        "题型,题干,选项A,选项B,选项C,选项D,选项E,选项F,答案,解析\n单选,题干,A,B,,,,,A,",
    )
    .expect("CSV 应兼容单选别名");
    let toml = parse_toml_content(
        r#"
[[questions]]
type = "单选"
content = "题干"
options = ["A. A", "B. B"]
answer = "A"
"#,
    )
    .expect("TOML 应兼容单选别名");

    assert_eq!(csv.valid[0].r#type, "single");
    assert_eq!(toml.valid[0].r#type, "single");
}

#[test]
fn csv_export_keeps_formula_injection_protection_after_migration() {
    let csv = export_questions_to_csv(&[Question {
        id: 1,
        bank_id: 1,
        r#type: "short".to_string(),
        content: "=SUM(1)".to_string(),
        options: Some(json!([])),
        answer: "+1+1".to_string(),
        analysis: Some("@SUM(A1:A2)".to_string()),
        created_at: String::new(),
        updated_at: String::new(),
    }])
    .expect("CSV 应能导出");

    assert!(csv.contains("\"'=SUM(1)\""));
    assert!(csv.contains("\"'+1+1\""));
    assert!(csv.contains("\"'@SUM(A1:A2)\""));
}
