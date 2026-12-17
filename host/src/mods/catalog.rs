use super::*;
use console_host::transfer::fetch_json;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

const API: &str = "https://twilitrealm.dev/api/v1/games/dusklight/mods";
const SORTS: [&str; 6] = ["featured", "downloads", "endorsements", "updated", "newest", "name"];
struct Request {
    result: Receiver<Result<Value>>,
    canceled: Arc<AtomicBool>,
}

impl Drop for Request {
    fn drop(&mut self) {
        self.canceled.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(super) struct Requests {
    pub(super) page: Option<Request>,
    pub(super) detail: Option<Request>,
}

pub(super) fn platform() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("android", "aarch64") => Some("android-aarch64"),
        ("linux", "aarch64") => Some("linux-aarch64"),
        ("linux", "x86_64") => Some("linux-x86_64"),
        ("windows", "x86_64") => Some("windows-amd64"),
        ("windows", "aarch64") => Some("windows-arm64"),
        ("macos", "aarch64") => Some("macos-arm64"),
        ("macos", "x86_64") => Some("macos-x86_64"),
        ("ios", "aarch64") => Some("ios-arm64"),
        _ => None,
    }
}

fn request(id: Option<String>, query: Vec<(String, String)>) -> Request {
    let (send, recv) = channel();
    let canceled = Arc::new(AtomicBool::new(false));
    let flag = canceled.clone();
    std::thread::spawn(move || {
        let _ = send.send(load(id, query, &flag));
    });
    Request { result: recv, canceled }
}

fn load(id: Option<String>, query: Vec<(String, String)>, canceled: &AtomicBool) -> Result<Value> {
    let url = match &id {
        Some(id) => {
            ensure!(valid_mod(id), "Invalid mod ID.");
            format!("{API}/{id}")
        }
        None => API.to_owned(),
    };
    let version = option_env!("DUSK_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));
    let mut value = fetch_json(&url, &query, &[("X-Dusklight-Version", version)], 8 * 1024 * 1024, canceled)?;
    if let Some(id) = id {
        ensure!(value["id"] == id && value["version"].is_string() && value["download"].is_object(),
            "The catalog returned invalid package details.");
        let html = value["description_html"].as_str().unwrap_or_default();
        let fragment = scraper::Html::parse_fragment(html);
        let description = fragment.root_element().text().flat_map(str::split_whitespace).collect::<Vec<_>>().join(" ");
        value["description"] = if description.is_empty() { value["summary"].clone() } else { json!(description) };
    } else {
        ensure!(value["game"]["id"] == "dusklight" && value["categories"].is_array()
            && value["mods"].as_array().is_some_and(|mods| mods.iter().all(|item|
                item["id"].as_str().is_some_and(valid_mod) && item["name"].is_string() && item["version"].is_string())),
            "The catalog returned an invalid mod list.");
        value["page"] = value["pagination"]["page"].clone();
        value["pageCount"] = value["pagination"]["page_count"].clone();
    }
    Ok(value)
}

fn take(slot: &mut Option<Request>) -> Option<Result<Value>> {
    let result = match slot.as_ref()?.result.try_recv() {
        Ok(result) => result,
        Err(TryRecvError::Empty) => return None,
        Err(TryRecvError::Disconnected) => Err(anyhow::anyhow!("Catalog request interrupted.")),
    };
    *slot = None;
    Some(result)
}

impl Host {
    pub(crate) fn close_catalog(&mut self) {
        self.close_detail();
        self.mods.catalog.page = None;
        if self.panel_data.catalog.state == "loading" {
            self.panel_data.catalog.state.clear();
        }
    }

    pub(crate) fn cancel_mod_requests(&mut self) {
        self.close_catalog();
        self.panel_data.mod_queue.cancel_all();
    }

    pub(crate) fn fetch_catalog(&mut self) {
        self.close_detail();
        let catalog = &mut self.panel_data.catalog;
        catalog.search = self.panel_data.search_input.borrow().text.trim().to_owned();
        let sort = SORTS.get(catalog.sort as usize).unwrap_or(&SORTS[0]);
        let mut query = vec![
            ("sort".into(), (*sort).into()),
            ("page".into(), catalog.page_num.max(1).to_string()),
        ];
        if !catalog.search.is_empty() { query.push(("q".into(), catalog.search.clone())); }
        if !catalog.category.is_empty() { query.push(("category".into(), catalog.category.clone())); }
        if let Some(name) = platform() { query.push(("platform".into(), name.into())); }
        if !cfg!(native_mods) { query.push(("include_natives".into(), "false".into())); }
        self.mods.catalog.page = Some(request(None, query));
        catalog.state = "loading".into();
    }

    pub(crate) fn fetch_mod_detail(&mut self, id: String) {
        self.mods.catalog.detail = Some(request(Some(id), Vec::new()));
        self.panel_data.catalog.detail_loading = true;
        self.panel_data.catalog.detail = None;
    }

    pub(crate) fn close_detail(&mut self) {
        self.mods.catalog.detail = None;
        self.panel_data.catalog.detail = None;
        self.panel_data.catalog.detail_loading = false;
    }

    pub(super) fn poll_catalog(&mut self) {
        let catalog = &mut self.panel_data.catalog;
        if let Some(result) = take(&mut self.mods.catalog.page) {
            match result {
                Ok(value) => {
                    catalog.page_num = value["page"].as_i64().unwrap_or(1).clamp(1, i32::MAX as i64) as i32;
                    catalog.page = Some(value);
                    catalog.error.clear();
                    catalog.state = "ready".into();
                }
                Err(error) => {
                    catalog.error = format!("{error:#}");
                    catalog.state = "error".into();
                }
            }
        }
        if let Some(result) = take(&mut self.mods.catalog.detail) {
            catalog.detail_loading = false;
            match result {
                Ok(value) => catalog.detail = Some(value),
                Err(error) => self.notice("Mod Details", format!("{error:#}")),
            }
        }
    }

    pub(crate) fn queue_catalog_mod(&mut self) {
        let Some(info) = self.panel_data.catalog.detail.clone() else { return };
        if let Some(reason) = incompatible(&info) {
            self.notice("Install Mod", reason);
            return;
        }
        let download = &info["download"];
        let source = Source::Download {
            url: download["url"].as_str().unwrap_or_default().to_owned(),
            size: download["size"].as_u64().unwrap_or_default(),
            sha256: download["sha256"].as_str().unwrap_or_default().to_owned(),
        };
        if let Err(error) = self.enqueue_package(&info, source) {
            self.notice("Install Mod", format!("{error:#}"));
        }
    }
}

pub(crate) fn incompatible(info: &Value) -> Option<&'static str> {
    if info["contains_native_code"] == true {
        if !cfg!(native_mods) { return Some("Code mods are unavailable in this build."); }
        if info["mod_abi"].as_u64().is_some_and(|abi| abi != 1) {
            return Some("This mod requires a different mod ABI.");
        }
        if !platform().is_some_and(|os| info["supported_platforms"].as_array()
            .is_some_and(|list| list.iter().any(|item| item == os))) {
            return Some("This mod is unavailable on this platform.");
        }
    }
    None
}
