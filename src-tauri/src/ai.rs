use crate::db::{now_ts, AiSuggestion, FileRecord};

const MODEL_NAME: &str = "qwen2.5:1.5b-instruct";
const PROMPT_VERSION: &str = "lingshu-mvp-v1";

pub fn suggest_for_file(file: &FileRecord) -> AiSuggestion {
    let excerpt = file.excerpt.as_deref().unwrap_or_default();
    let category = infer_category(&file.extension, excerpt);
    let summary = summarize(&file.original_name, excerpt, &category);
    let suggested_name = suggest_name(&file.original_name, &file.extension, &category, excerpt);

    AiSuggestion {
        file_id: file.id,
        summary,
        category,
        suggested_name,
        model_name: format!("{MODEL_NAME} (rule-fallback)"),
        prompt_version: PROMPT_VERSION.to_string(),
        generated_at: now_ts(),
    }
}

pub fn answer_question(question: &str, files: &[FileRecord]) -> String {
    if files.is_empty() {
        return "暂时没有检索到相关文件。你可以换一个关键词，或先选择并扫描工作区。".to_string();
    }

    let mut answer = format!(
        "基于本地索引，我找到了 {} 个可能相关的文件。当前 MVP 先使用规则检索，后续会接入 Qwen 做更自然的综合回答。\n\n",
        files.len()
    );
    answer.push_str(&format!("你的问题：{}\n\n", question.trim()));
    answer.push_str("相关线索：");

    for file in files.iter().take(5) {
        let summary = file
            .summary
            .as_deref()
            .or(file.excerpt.as_deref())
            .unwrap_or("暂无摘要");
        answer.push_str(&format!(
            "\n- {}：{}",
            file.relative_path,
            compact(summary, 120)
        ));
    }

    answer
}

fn infer_category(extension: &str, excerpt: &str) -> String {
    let ext = extension.to_ascii_lowercase();
    match ext.as_str() {
        "md" | "txt" => "文档资料",
        "json" | "csv" | "toml" | "yaml" | "yml" => "结构化数据",
        "rs" | "ts" | "tsx" | "js" | "jsx" | "py" | "go" | "java" => "代码文件",
        "png" | "jpg" | "jpeg" | "gif" | "webp" => "图片素材",
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" => "办公文档",
        _ if excerpt.contains("会议") || excerpt.contains("纪要") => "会议记录",
        _ if excerpt.contains("合同") || excerpt.contains("协议") => "合同资料",
        _ if excerpt.contains("发票") || excerpt.contains("报销") => "财务资料",
        _ => "未分类文件",
    }
    .to_string()
}

fn summarize(original_name: &str, excerpt: &str, category: &str) -> String {
    let first_line = excerpt
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("");

    if first_line.is_empty() {
        format!("根据文件名判断，这是一个可能属于“{category}”的文件。")
    } else {
        format!(
            "根据文件内容初步判断，这是一个“{category}”文件。开头内容：{}",
            compact(first_line, 160)
        )
    }
    .replace(original_name, "")
}

fn suggest_name(original_name: &str, extension: &str, category: &str, excerpt: &str) -> String {
    let stem = original_name
        .rsplit_once('.')
        .map(|(stem, _)| stem)
        .unwrap_or(original_name)
        .trim();
    let hint = excerpt
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map(|line| sanitize_filename(&compact(line, 24)))
        .filter(|line| !line.is_empty())
        .unwrap_or_else(|| sanitize_filename(stem));

    if extension.is_empty() {
        format!("{category}_{hint}")
    } else {
        format!("{category}_{hint}.{extension}")
    }
}

fn compact(text: &str, max_chars: usize) -> String {
    let trimmed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if trimmed.chars().count() <= max_chars {
        return trimmed;
    }

    let mut value = trimmed.chars().take(max_chars).collect::<String>();
    value.push_str("...");
    value
}

fn sanitize_filename(text: &str) -> String {
    text.chars()
        .map(|ch| match ch {
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => ch,
        })
        .collect::<String>()
        .trim()
        .trim_matches('.')
        .to_string()
}
