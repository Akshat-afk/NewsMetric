//! What the phone apps call. Every answer is JSON text; {"error": "..."} when something went wrong.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value, json};

use crate::api::Api;
use crate::embed::{Failure, PHONE};
use crate::pipeline::Pipeline;
use crate::settings::Settings;
use crate::store::Store;

/// Two refreshes at once would fetch every feed twice.
static BUSY: Mutex<()> = Mutex::new(());

fn answer(work: impl FnOnce() -> Result<Value, Failure>) -> String {
    let result = catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| Err("The engine stopped".into()));
    result.unwrap_or_else(|e| json!({"error": e.to_string()})).to_string()
}

/// Fetches the feeds and ranks them. Gives the seconds of each step.
fn refresh(db: &str) -> String {
    answer(|| {
        let Ok(_one) = BUSY.try_lock() else { return Err("Already refreshing".into()) };
        rayon::ThreadPoolBuilder::new().num_threads(PHONE.1).build_global().ok(); // fails harmlessly the second time
        let steps = Pipeline::new(Settings::phone()).refresh(&mut Store::open(Path::new(db))?)?;
        Ok(steps.into_iter().map(|(name, seconds)| (name, json!(seconds))).collect::<Map<_, _>>().into())
    })
}

/// Answers what the pages would ask a server: {"status", "body"}. An empty `body` means there is none.
fn request(db: &str, path: &str, body: &str) -> String {
    static OPEN: Mutex<Option<(String, Arc<Api>)>> = Mutex::new(None);
    let mut found = None;
    let failed = answer(|| {
        let api = {
            let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
            if open.as_ref().is_none_or(|(path, _)| path != db) {
                *open = Some((db.into(), Arc::new(Api::open(Path::new(db))?)));
            }
            open.as_ref().map(|(_, api)| api.clone()).ok_or("the database is not open")?
        };
        let reply = api.answer(path, (!body.is_empty()).then_some(body.as_bytes()), "");
        let content = if reply.body.is_empty() { "null".into() } else { String::from_utf8_lossy(&reply.body) };
        found = Some(format!(r#"{{"status":{},"body":{content}}}"#, reply.status));
        Ok(Value::Null)
    });
    found.unwrap_or(failed)
}

#[cfg(target_os = "ios")]
mod ios {
    use std::ffi::{CStr, CString, c_char};

    unsafe fn text(value: *const c_char) -> String {
        if value.is_null() { String::new() } else { unsafe { CStr::from_ptr(value) }.to_string_lossy().into_owned() }
    }

    fn give(answer: String) -> *mut c_char {
        CString::new(answer).unwrap_or_default().into_raw() // JSON text never holds a zero byte
    }

    /// # Safety
    /// `db` must be a text that ends with a zero byte. Give the answer back to newsmetric_free.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn newsmetric_refresh(db: *const c_char) -> *mut c_char {
        give(super::refresh(&unsafe { text(db) }))
    }

    /// # Safety
    /// As newsmetric_refresh. `body` may be empty.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn newsmetric_request(db: *const c_char, path: *const c_char, body: *const c_char) -> *mut c_char {
        let [db, path, body] = [db, path, body].map(|t| unsafe { text(t) });
        give(super::request(&db, &path, &body))
    }

    /// # Safety
    /// `text` must come from one of the functions above, and be given back once.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn newsmetric_free(text: *mut c_char) {
        drop(unsafe { CString::from_raw(text) });
    }
}

#[cfg(target_os = "android")]
mod android {
    use jni::JNIEnv;
    use jni::objects::{JClass, JString};
    use jni::sys::jstring;

    fn text(env: &mut JNIEnv, value: &JString) -> String {
        if value.is_null() { String::new() } else { env.get_string(value).map(String::from).unwrap_or_default() }
    }

    fn give(env: &JNIEnv, answer: String) -> jstring {
        env.new_string(answer).map_or(std::ptr::null_mut(), |text| text.into_raw())
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_io_github_akshatafk_newsmetric_EnginePlugin_runRefresh(mut env: JNIEnv, _: JClass, db: JString) -> jstring {
        let db = text(&mut env, &db);
        give(&env, super::refresh(&db))
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_io_github_akshatafk_newsmetric_EnginePlugin_runRequest(mut env: JNIEnv, _: JClass, db: JString, path: JString, body: JString) -> jstring {
        let [db, path, body] = [db, path, body].map(|t| text(&mut env, &t));
        give(&env, super::request(&db, &path, &body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_phone_answers_like_a_server() {
        let db = std::env::temp_dir().join(format!("newsmetric-test-phone-{}.db", std::process::id()));
        let ask = |path: &str, body: &str| -> Value { serde_json::from_str(&request(db.to_str().unwrap(), path, body)).unwrap() };
        assert_eq!(ask("/api/digest", "")["status"], 202);
        assert_eq!(ask("/api/evolution", "")["body"]["active"]["version"], 1);
        assert_eq!((ask("/api/stories/x", "")["status"].as_i64(), ask("/api/votes", "{}")["status"].as_i64()), (Some(404), Some(422)));
        assert!(serde_json::from_str::<Value>(&request("/no/such/folder/news.db", "/api/digest", "")).unwrap()["error"].is_string());
        for end in ["", "-wal", "-shm"] { std::fs::remove_file(format!("{}{end}", db.display())).ok(); }
    }
}
