//! Source-owned tool adaptation. No native item keys escape into generic UI logic.
use minipi_domain::session::{
    event::SessionEvent,
    message::{ContentBlock, MessageRole, NormalizedMessage, PayloadCoverage},
};
use serde_json::{Value, json};

pub(crate) fn facts(item: &Value) -> Option<(String, Value, Value, bool)> {
    let failed =
        matches!(item["status"].as_str(), Some("failed" | "declined")) || item["success"] == false;
    let (name,args,result)=match item["type"].as_str()? {
        "commandExecution"=>("shell".into(),json!({"command":item["command"],"cwd":item["cwd"]}),json!({"content":[{"type":"text","text":item["aggregatedOutput"].as_str().unwrap_or("")}],"exitCode":item["exitCode"],"durationMs":item["durationMs"]})),
        "fileChange"=>("apply_patch".into(),json!({"changes":item["changes"]}),json!({"content":[{"type":"text","text":item["changes"].as_array().map(|changes|changes.iter().filter_map(|change|change["diff"].as_str()).collect::<Vec<_>>().join("\n")).unwrap_or_default()}]})),
        "mcpToolCall"=>(item["tool"].as_str()?.into(),json!({"server":item["server"],"arguments":item["arguments"]}),item["result"].as_object().map(|_|item["result"].clone()).unwrap_or_else(||json!({"content":[{"type":"text","text":item["error"]["message"].as_str().unwrap_or("")}]}))),
        "dynamicToolCall"=>(item["tool"].as_str()?.into(),item["arguments"].clone(),json!({"content":item["contentItems"].as_array().map(|items|items.iter().map(|value|if value["type"]=="inputText" {json!({"type":"text","text":value["text"]})}else{value.clone()}).collect::<Vec<_>>()).unwrap_or_default()})),
        "webSearch"=>("web_search".into(),json!({"query":item["query"]}),json!({"content":[{"type":"text","text":serde_json::to_string(&item["results"]).unwrap_or_default()}]})),
        _=>return None,
    };
    Some((name, args, result, failed))
}
pub(crate) fn key(thread: &str, turn: &str, id: &str) -> String {
    serde_json::to_string(&json!([thread, turn, id])).expect("string tuple serializes")
}
pub(crate) fn started(item: &Value, id: &str) -> Option<SessionEvent> {
    facts(item).map(|(tool_name, args, _, _)| SessionEvent::ToolStart {
        tool_call_id: id.into(),
        tool_name,
        args,
    })
}
pub(crate) fn ended(item: &Value, id: &str) -> Option<SessionEvent> {
    facts(item).map(|(tool_name, _, result, is_error)| SessionEvent::ToolEnd {
        tool_call_id: id.into(),
        tool_name,
        result,
        is_error,
        execution_duration: item["durationMs"]
            .as_u64()
            .map(std::time::Duration::from_millis),
        projection: None,
    })
}
pub(crate) fn messages(item: &Value, id: &str) -> Option<Vec<NormalizedMessage>> {
    let (name, args, result, failed) = facts(item)?;
    let mut call = NormalizedMessage::new(
        MessageRole::Assistant,
        vec![ContentBlock::ToolCall {
            id: id.into(),
            name: name.clone(),
            arguments: args,
            argument_buffer: String::new(),
        }],
        item.clone(),
    );
    call.coverage = PayloadCoverage::normalized(vec![]);
    let blocks = result["content"]
        .as_array()
        .map(|content| {
            content
                .iter()
                .map(|block| {
                    if block["type"] == "text" {
                        ContentBlock::Text(block["text"].as_str().unwrap_or("").into())
                    } else {
                        ContentBlock::Unknown(block.clone())
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    let mut response = NormalizedMessage::new(MessageRole::ToolResult, blocks, item.clone());
    response.tool_call_id = Some(id.into());
    response.tool_name = Some(name);
    response.is_error = failed;
    response.reported_duration = item["durationMs"].as_u64().map(|duration| {
        minipi_domain::session::message::MessageDuration::ToolExecution(
            std::time::Duration::from_millis(duration),
        )
    });
    response.coverage = PayloadCoverage::normalized(vec![item.clone()]);
    Some(vec![call, response])
}
