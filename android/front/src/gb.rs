//! GameBanana for the app: a search (or the most downloaded), a mod's page, and a checked
//! download, answered as JSON. The reading of GameBanana's answers, the file checks and the
//! download (its hosts, MD5, size cap) are the desktop launcher's own (`gamebanana.rs`); this
//! adds what Android needs on top: mods rated for adults left out, only zips installable, and
//! downloads that can be followed and cancelled by a job id.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use serde_json::{Value, json};

use crate::gamebanana::{self, Details, File, Page};
use crate::mod_install::{Format, STOPPED};

const API: &str = "https://gamebanana.com/apiv11";
/// As the desktop launcher's: the project's name, nothing of the player or the device.
const USER_AGENT: &str = "Faceship launcher (+https://github.com/tangerineturtle1/Faceship)";
const IMAGE_HOST: &str = "https://images.gamebanana.com/";

/// Why a file cannot be installed on Android, for the app to say in its own words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocker {
    /// A placeholder: the real download is elsewhere.
    Empty,
    Archived,
    NotClean,
    NoMd5,
    /// A 7z or rar: installable on a computer, not here.
    NotZip,
    /// Not an archive at all.
    NotArchive,
}

impl Blocker {
    pub fn key(self) -> &'static str {
        match self {
            Blocker::Empty => "empty",
            Blocker::Archived => "archived",
            Blocker::NotClean => "not_clean",
            Blocker::NoMd5 => "no_md5",
            Blocker::NotZip => "not_zip",
            Blocker::NotArchive => "not_archive",
        }
    }
}

/// In the order of the launcher's [`File::refusal`], then zip only.
pub fn blocker(file: &File) -> Option<Blocker> {
    if !file.has_contents {
        Some(Blocker::Empty)
    } else if file.archived {
        Some(Blocker::Archived)
    } else if file.scan != "clean" {
        Some(Blocker::NotClean)
    } else if file.md5.is_empty() {
        Some(Blocker::NoMd5)
    } else {
        match Format::named(&file.name) {
            Some(Format::Zip) => None,
            Some(_) => Some(Blocker::NotZip),
            None => Some(Blocker::NotArchive),
        }
    }
}

/// Whether GameBanana marks a mod for adults: content ratings, or shown only behind a warning.
pub fn is_nsfw(record: &Value) -> bool {
    let rated = record["_bHasContentRatings"].as_bool() == Some(true)
        || record["_aContentRatings"].as_object().is_some_and(|r| !r.is_empty())
        || record["_aContentRatings"].as_array().is_some_and(|r| !r.is_empty());
    let hidden = matches!(record["_sInitialVisibility"].as_str(), Some("warn" | "hide"));
    rated || hidden || record["_bIsNsfw"].as_bool() == Some(true)
}

fn id_of(record: &Value) -> Option<u64> {
    match &record["_idRow"] {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// A picture for a card: the 530 wide copy where GameBanana made one, on its image host only.
fn card_picture(record: &Value) -> Option<String> {
    let image = record["_aPreviewMedia"]["_aImages"].as_array()?.first()?;
    let base = image["_sBaseUrl"].as_str()?.trim().trim_end_matches('/');
    let file = ["_sFile530", "_sFile220", "_sFile800", "_sFile", "_sFile100"]
        .iter()
        .filter_map(|k| image[*k].as_str())
        .map(str::trim)
        .find(|f| !f.is_empty() && !f.contains(['/', '\\', '?', '#']))?;
    let url = format!("{base}/{file}");
    url.starts_with(IMAGE_HOST).then_some(url)
}

/// `{"mods": [...], "total": n, "complete": bool}` from a list or search page: the launcher's
/// reading of it, with each mod's card picture, and the mods rated for adults left out.
pub fn shape_list(json: &str) -> Result<Value, String> {
    let Page { listed, total, complete } = gamebanana::parse_list(json)?;
    let raw: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let records: HashMap<u64, &Value> = raw["_aRecords"].as_array().into_iter().flatten().filter_map(|r| Some((id_of(r)?, r))).collect();
    let mods: Vec<Value> = listed
        .into_iter()
        .filter_map(|l| {
            let record = records.get(&l.id)?;
            if is_nsfw(record) {
                return None;
            }
            Some(json!({
                "id": l.id,
                "name": l.name,
                "author": l.author,
                "category": l.category,
                "version": l.version,
                "thumbnail": card_picture(record),
                "likes": l.likes,
                "views": l.views,
                "updated": l.updated.unwrap_or(l.added),
            }))
        })
        .collect();
    Ok(json!({ "mods": mods, "total": total, "complete": complete }))
}

fn file_json(file: &File) -> Value {
    let blocker = blocker(file);
    json!({
        "id": file.id,
        "name": file.name,
        "size": file.size,
        "md5": file.md5,
        "format": Format::named(&file.name).map(Format::name),
        "description": file.description,
        "downloads": file.downloads,
        "added": file.added,
        "installable": blocker.is_none(),
        "blocker": blocker.map(Blocker::key),
    })
}

/// A mod's page as the launcher reads it, refused when GameBanana marks it for adults or took it
/// down.
pub fn parse_details(json: &str) -> Result<Details, String> {
    let details = gamebanana::parse_profile(json)?;
    let raw: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    if is_nsfw(&raw) {
        return Err("this mod is rated for adults".into());
    }
    if ["_bIsTrashed", "_bIsWithheld", "_bIsPrivate"].iter().any(|k| raw[*k].as_bool() == Some(true)) {
        return Err("this mod is not public on GameBanana".into());
    }
    Ok(details)
}

pub fn shape_details(details: &Details) -> Value {
    json!({
        "id": details.id,
        "name": details.name,
        "author": details.author,
        "category": details.category,
        "version": details.version,
        "summary": details.description,
        "description": details.text,
        "downloads": details.downloads,
        "likes": details.likes,
        "views": details.views,
        "updated": details.updated.unwrap_or(details.added),
        "screenshots": details.pictures.iter().map(|p| json!({ "small": p.small, "large": p.large, "caption": p.caption })).collect::<Vec<_>>(),
        "files": details.files.iter().map(file_json).collect::<Vec<_>>(),
        "elsewhere": details.elsewhere,
        "pageUrl": gamebanana::page_url(details.id),
    })
}

/// `text` as it goes in a URL's query.
fn url_encoded(text: &str) -> String {
    text.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// The URL of a page of mods: GameBanana's search for `query`, or when it is empty the most
/// downloaded (the newest with `newest`). A query too short for GameBanana's search is an error.
pub fn list_url(query: &str, page: u32, newest: bool) -> Result<String, String> {
    let query: String = query.trim().chars().take(gamebanana::SEARCH_MOST).collect();
    let (game, per_page, page) = (gamebanana::GAME, gamebanana::PER_PAGE, page.max(1));
    if query.is_empty() {
        let sort = if newest { "Generic_Newest" } else { "Generic_MostDownloaded" };
        return Ok(format!("{API}/Mod/Index?_aFilters%5BGeneric_Game%5D={game}&_sSort={sort}&_nPage={page}&_nPerpage={per_page}"));
    }
    if query.chars().count() < gamebanana::SEARCH_LEAST {
        return Err(format!("a search needs at least {} letters", gamebanana::SEARCH_LEAST));
    }
    Ok(format!(
        "{API}/Util/Search/Results?_sModelName=Mod&_sOrder=best_match&_idGameRow={game}&_sSearchString={}&_nPage={page}&_nPerpage={per_page}",
        url_encoded(&query)
    ))
}

/// An API answer, whole within two minutes: as the launcher's own requests.
fn get_text(url: &str) -> Result<String, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .timeout_resolve(Some(Duration::from_secs(20)))
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_global(Some(Duration::from_secs(120)))
        .build()
        .into();
    agent.get(url).call().map_err(|e| format!("GameBanana: {e}"))?.body_mut().read_to_string().map_err(|e| format!("GameBanana: {e}"))
}

pub fn search(query: &str, page: u32, newest: bool) -> Result<Value, String> {
    shape_list(&get_text(&list_url(query, page, newest)?)?)
}

fn profile(mod_id: u64) -> Result<Details, String> {
    parse_details(&get_text(&format!("{API}/Mod/{mod_id}/ProfilePage"))?)
}

pub fn details(mod_id: u64) -> Result<Value, String> {
    profile(mod_id).map(|d| shape_details(&d))
}

/// A download in progress: the bytes had, and whether the app asked to stop.
#[derive(Default)]
struct Job {
    done: AtomicU64,
    total: AtomicU64,
    cancelled: AtomicBool,
}

fn jobs() -> &'static Mutex<HashMap<i64, Arc<Job>>> {
    static JOBS: OnceLock<Mutex<HashMap<i64, Arc<Job>>>> = OnceLock::new();
    JOBS.get_or_init(Default::default)
}

fn job(id: i64) -> Arc<Job> {
    jobs().lock().unwrap_or_else(|p| p.into_inner()).entry(id).or_default().clone()
}

/// `{"done": n, "total": n}`; zeros for a job not (or no longer) running.
pub fn progress(job_id: i64) -> Value {
    let job = jobs().lock().unwrap_or_else(|p| p.into_inner()).get(&job_id).cloned();
    let (done, total) = job.map_or((0, 0), |j| (j.done.load(Ordering::Relaxed), j.total.load(Ordering::Relaxed)));
    json!({ "done": done, "total": total })
}

/// Asks the job to stop; also before it starts (it then stops at once).
pub fn cancel(job_id: i64) {
    job(job_id).cancelled.store(true, Ordering::Relaxed);
}

/// Downloads file `file_id` of mod `mod_id` into `folder`, checked as the launcher checks it
/// (its page read again here, so the MD5 and URL are GameBanana's, not the caller's). Zips only.
/// `{"path": "..."}`, or STOPPED when cancelled.
pub fn download(job_id: i64, mod_id: u64, file_id: u64, folder: &Path) -> Result<Value, String> {
    let job = job(job_id);
    let result = (|| {
        if job.cancelled.load(Ordering::Relaxed) {
            return Err(STOPPED.to_string());
        }
        let details = profile(mod_id)?;
        let file = details.files.iter().find(|f| f.id == file_id).ok_or_else(|| format!("mod {mod_id} has no file {file_id}"))?;
        if let Some(why) = blocker(file) {
            return Err(format!("{} cannot be installed here ({})", file.name, why.key()));
        }
        job.total.store(file.size, Ordering::Relaxed);
        let path = gamebanana::download(file, folder, &|done| {
            job.done.store(done, Ordering::Relaxed);
            !job.cancelled.load(Ordering::Relaxed)
        })?;
        Ok(json!({ "path": path.to_string_lossy() }))
    })();
    jobs().lock().unwrap_or_else(|p| p.into_inner()).remove(&job_id);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"{"_aMetadata":{"_nRecordCount":4,"_bIsComplete":true},"_aRecords":[
        {"_idRow":1,"_sModelName":"Mod","_sName":"Luigi","_aGame":{"_idRow":6867},"_aSubmitter":{"_sName":"someone"},"_aRootCategory":{"_sName":"Skins"},
         "_sVersion":"1.1a","_tsDateAdded":100,"_tsDateUpdated":200,"_nLikeCount":5,"_nViewCount":900,"_sInitialVisibility":"show","_bHasContentRatings":false,
         "_aPreviewMedia":{"_aImages":[{"_sBaseUrl":"https://images.gamebanana.com/img/ss/mods","_sFile":"a.jpg","_sFile220":"220-90_a.jpg","_sFile530":"530-90_a.jpg"}]}},
        {"_idRow":"2","_sModelName":"Mod","_sName":"Rated","_aGame":{"_idRow":6867},"_bHasContentRatings":true},
        {"_idRow":3,"_sModelName":"Mod","_sName":"Warned","_aGame":{"_idRow":6867},"_sInitialVisibility":"warn"},
        {"_idRow":4,"_sModelName":"Mod","_sName":"Old","_tsDateAdded":50,
         "_aPreviewMedia":{"_aImages":[{"_sBaseUrl":"https://evil.example/img","_sFile":"b.jpg"}]}}]}"#;

    #[test]
    fn a_list_is_shaped_for_cards_and_adult_mods_left_out() {
        let page = shape_list(LIST).unwrap();
        let mods = page["mods"].as_array().unwrap();
        assert_eq!(mods.iter().map(|m| m["id"].as_u64().unwrap()).collect::<Vec<_>>(), [1, 4]);
        assert_eq!(mods[0]["thumbnail"], "https://images.gamebanana.com/img/ss/mods/530-90_a.jpg");
        assert_eq!((mods[0]["author"].as_str(), mods[0]["likes"].as_u64(), mods[0]["updated"].as_u64()), (Some("someone"), Some(5), Some(200)));
        // Never updated: when it was put up. A picture off GameBanana's host: none.
        assert_eq!(mods[1]["updated"], 50);
        assert!(mods[1]["thumbnail"].is_null());
        assert_eq!((page["total"].as_u64(), page["complete"].as_bool()), (Some(4), Some(true)));
        assert!(shape_list(r#"{"_sErrorCode":"X"}"#).is_err());
    }

    fn profile_json(extra: &str) -> String {
        format!(
            r#"{{"_idRow":9,"_sName":"Starshine","_aGame":{{"_idRow":6867}},"_aSubmitter":{{"_sName":"SPG64"}},"_sDescription":"Return to the isle!",
            "_sText":"Hello<br><b>there</b>","_nDownloadCount":"30","_tsDateAdded":5,{extra}
            "_aPreviewMedia":{{"_aImages":[{{"_sBaseUrl":"https://images.gamebanana.com/img/ss/mods","_sFile":"x.jpg","_sFile220":"220-90_x.jpg","_sFile800":"800-90_x.jpg"}}]}},
            "_aFiles":[{{"_idRow":7,"_sFile":"s.zip","_nFilesize":100,"_sMd5Checksum":"ABC","_sAvResult":"clean","_sDownloadUrl":"https://gamebanana.com/dl/7"}},
                {{"_idRow":8,"_sFile":"s.rar","_nFilesize":90,"_sMd5Checksum":"d","_sAvResult":"clean"}},
                {{"_idRow":10,"_sFile":"s.zip","_sMd5Checksum":"e","_sAvResult":"suspicious"}}]}}"#
        )
    }

    #[test]
    fn details_are_shaped_with_only_zips_installable() {
        let d = shape_details(&parse_details(&profile_json("")).unwrap());
        assert_eq!((d["summary"].as_str(), d["description"].as_str()), (Some("Return to the isle!"), Some("Hello\nthere")));
        assert_eq!((d["downloads"].as_u64(), d["updated"].as_u64()), (Some(30), Some(5)));
        assert_eq!(d["screenshots"][0]["large"], "https://images.gamebanana.com/img/ss/mods/800-90_x.jpg");
        assert_eq!(d["pageUrl"], "https://gamebanana.com/mods/9");
        let files = d["files"].as_array().unwrap();
        assert_eq!((files[0]["md5"].as_str(), files[0]["format"].as_str(), files[0]["installable"].as_bool()), (Some("abc"), Some("zip"), Some(true)));
        assert!(files[0]["blocker"].is_null());
        assert_eq!((files[1]["format"].as_str(), files[1]["blocker"].as_str()), (Some("rar"), Some("not_zip")));
        assert_eq!(files[2]["blocker"], "not_clean");
    }

    #[test]
    fn adult_or_withdrawn_mods_are_refused() {
        assert!(parse_details(&profile_json(r#""_sInitialVisibility":"hide","#)).is_err());
        assert!(parse_details(&profile_json(r#""_aContentRatings":{"st":"Sexual Themes"},"#)).is_err());
        assert!(parse_details(&profile_json(r#""_bIsTrashed":true,"#)).is_err());
        assert!(parse_details(&profile_json(r#""_aContentRatings":[],"_sInitialVisibility":"show","#)).is_ok());
        assert!(parse_details(&profile_json("").replace("6867", "297")).is_err());
    }

    #[test]
    fn blockers_follow_the_launchers_refusals() {
        let good = File { name: "a.zip".into(), md5: "x".into(), scan: "clean".into(), has_contents: true, ..File::default() };
        assert_eq!(blocker(&good), None);
        assert_eq!(good.refusal(), None);
        assert_eq!(blocker(&File { name: "a.7z".into(), ..good.clone() }), Some(Blocker::NotZip));
        assert_eq!(blocker(&File { name: "a.exe".into(), ..good.clone() }), Some(Blocker::NotArchive));
        assert_eq!(blocker(&File { md5: String::new(), ..good.clone() }), Some(Blocker::NoMd5));
        assert_eq!(blocker(&File { archived: true, ..good.clone() }), Some(Blocker::Archived));
        assert_eq!(blocker(&File { has_contents: false, ..good.clone() }), Some(Blocker::Empty));
        // Every file the launcher refuses is blocked here too.
        for f in [File { scan: "infected".into(), ..good.clone() }, File { md5: String::new(), ..good.clone() }, File { name: "a".into(), ..good.clone() }] {
            assert!(f.refusal().is_some() && blocker(&f).is_some());
        }
    }

    #[test]
    fn list_urls() {
        assert!(list_url("", 0, false).unwrap().contains("/Mod/Index?") && list_url("", 0, false).unwrap().contains("_nPage=1"));
        assert!(list_url("", 1, false).unwrap().contains("_sSort=Generic_MostDownloaded"));
        assert!(list_url("", 1, true).unwrap().contains("_sSort=Generic_Newest"));
        assert!(list_url("ab", 1, true).is_err());
        let url = list_url("  mario & 2/é ", 2, true).unwrap();
        assert!(url.contains("_sSearchString=mario%20%26%202%2F%C3%A9&_nPage=2"));
        assert!(url.contains("_idGameRow=6867"));
    }

    #[test]
    fn a_job_cancelled_before_it_starts_stops_at_once_and_is_forgotten() {
        cancel(-7);
        let at = std::env::temp_dir().join("faceship-front-gb-never");
        assert_eq!(download(-7, 1, 1, &at), Err(STOPPED.to_string()));
        assert!(!jobs().lock().unwrap().contains_key(&-7));
        assert_eq!(progress(-7), json!({ "done": 0, "total": 0 }));
        assert!(!at.exists());
    }

    /// `cargo test -- --ignored`: GameBanana over rustls on ring.
    #[test]
    #[ignore = "needs the network"]
    fn smoke_search_and_details_over_the_network() {
        let page = search("mario", 1, false).unwrap();
        let first = page["mods"][0]["id"].as_u64().expect("a mod found");
        let details = details(first).unwrap();
        eprintln!("{} mods; first: {} with {} files", page["mods"].as_array().unwrap().len(), details["name"], details["files"].as_array().unwrap().len());
        assert!(search("", 1, false).unwrap()["mods"].as_array().is_some_and(|m| !m.is_empty()));
        assert!(search("", 1, true).unwrap()["mods"].as_array().is_some_and(|m| !m.is_empty()));
    }
}
