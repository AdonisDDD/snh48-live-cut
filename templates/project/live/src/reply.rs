//! One response per invocation. Only explicit public fields enter automation output.
use serde_json::{Value, json};
use std::sync::{Mutex, OnceLock};
static RESPONSE: OnceLock<Mutex<Value>> = OnceLock::new();
pub fn enabled() -> bool {
    RESPONSE.get().is_some()
}
pub fn start(args: &[String]) {
    if let Some(action) = args.first()
        && args.last().is_some_and(|x| x == "--json")
        && (args == ["account", "list", "--json"]
            || matches!(
                action.as_str(),
                "setup"
                    | "preview"
                    | "settings"
                    | "workflow"
                    | "member"
                    | "use"
                    | "color"
                    | "status"
                    | "list"
                    | "download"
                    | "register"
                    | "queue"
                    | "analyze"
                    | "watch"
                    | "watch-profile"
                    | "render"
                    | "export"
                    | "cut"
                    | "job"
                    | "plan"
                    | "batch"
                    | "audit"
                    | "season"
                    | "rejected"
                    | "cleanup"
                    | "posts"
                    | "profile"
            ))
    {
        let _ = RESPONSE.set(Mutex::new(
            json!({"schema":1,"intent":action,"status":"ok","next":"none"}),
        ));
    }
}
pub fn put(fields: Value) {
    if let Some(out) = RESPONSE.get() {
        let mut out = out.lock().unwrap();
        if let Value::Object(o) = fields {
            out.as_object_mut().unwrap().extend(o);
        }
    }
}
pub fn append(key: &str, value: Value) {
    if let Some(out) = RESPONSE.get() {
        let mut out = out.lock().unwrap();
        if out[key].is_null() {
            out[key] = json!([]);
        }
        out[key].as_array_mut().unwrap().push(value);
    }
}
pub fn finish(ok: bool) -> i32 {
    let mut out = RESPONSE.get().unwrap().lock().unwrap();
    if !ok {
        if out["status"] == "ok" {
            out["status"] = json!("blocked");
        }
        if out["error"].is_null() {
            out["error"] = json!("operation_incomplete");
        }
        if out["next"] == "none" {
            out["next"] = json!("check_inputs");
        }
    }
    std::println!("{out}");
    crate::domain::exit_code(
        ok,
        out["status"] == "unknown",
        matches!(
            out["status"].as_str(),
            Some("needs_input" | "needs_authorization")
        ),
    )
}
macro_rules! println {($($t:tt)*)=>{if !$crate::reply::enabled(){std::println!($($t)*)}}}
macro_rules! print {($($t:tt)*)=>{if !$crate::reply::enabled(){std::print!($($t)*)}}}
