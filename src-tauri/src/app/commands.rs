//! Commands the window calls. Real values only ever go to this window, never through MCP.

use std::path::PathBuf;
use std::sync::atomic::Ordering;

use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_clipboard_manager::ClipboardExt;
use tauri_plugin_dialog::DialogExt;

use super::{fill, platform, tray, AppState};
use crate::cases::ScratchFile;
use crate::core::{Blankey, Problem, ProfileSave, Target, FILE, FILL, PROFILE_INPUT};
use crate::fieldtypes;
use crate::i18n::{t, tf, tn};
use crate::keychain;
use crate::links::{link_state, LinkDraft, Submission, COLLECTION_LINK, LINK_SUBMISSION};
use crate::pii;
use crate::templates::preview::{self, Preview};
use crate::templates::{docx, TemplateKind};
use crate::vault::{CollectedFile, FieldInput, Link, Request, SubmissionInfo};
use crate::workspaces::{Workspace, Workspaces};

type CmdResult<T> = Result<T, String>;

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

const MIN_PASSWORD: usize = 8;

fn check_password(password: &str) -> CmdResult<()> {
    if password.chars().count() < MIN_PASSWORD {
        // the window translates these messages
        return Err(crate::i18n::mark("The password must be at least 8 characters.").into());
    }
    Ok(())
}

// -- state & lock ------------------------------------------------------------

#[derive(Serialize)]
pub struct Status {
    initialized: bool,
    unlocked: bool,
    pending: i64,
    keyring_enabled: bool,
    biometric: bool,
    data_dir: String,
    mcp_url: String,
    mcp_running: bool,
    field_types: &'static [&'static str],
    /// the UI language, the one picked in Settings (None follows the account), and every language the window can
    /// show as {code: name}
    language: String,
    device_language: Option<String>,
    languages: serde_json::Map<String, Value>,
    /// "wizard" or "case" while a new vault's owner is shown around; None after, and for every older vault
    first_use: Option<String>,
    /// the open workspace's id, and every workspace
    workspace: String,
    workspaces: Vec<Workspace>,
}

// async so it runs off the main thread: the window waits on it before drawing anything
#[tauri::command]
async fn status(state: State<'_, AppState>) -> CmdResult<Status> {
    let app = &state.app;
    let workspaces = Workspaces::load(&app.config.root_dir);
    let vault = app.vault();
    Ok(Status {
        workspace: open_workspace(app, &workspaces),
        workspaces: workspaces.list,
        initialized: vault.initialized(),
        unlocked: vault.unlocked(),
        pending: vault.count_requests("pending").map_err(err)?,
        keyring_enabled: vault.keyring_enabled(),
        biometric: keychain::biometric_available(),
        data_dir: app.config.data_dir.display().to_string(),
        mcp_url: app.config.mcp_url(),
        mcp_running: state.mcp_running.load(Ordering::SeqCst),
        field_types: fieldtypes::TYPES,
        language: app.language(),
        device_language: app.device_language(),
        languages: crate::i18n::languages(),
        first_use: vault.first_use().map_err(err)?,
    })
}

#[tauri::command]
async fn setup(
    handle: AppHandle,
    state: State<'_, AppState>,
    password: String,
    use_keyring: bool,
) -> CmdResult<String> {
    check_password(&password)?;
    let recovery = state.app.vault().initialize(&password, use_keyring).map_err(err)?;
    state.app.vault().set_first_use(Some("wizard")).map_err(err)?;
    state.app.audit("user", "initialize", "");
    tray::refresh(&handle);
    Ok(recovery)
}

#[tauri::command]
async fn unlock(handle: AppHandle, state: State<'_, AppState>, password: String) -> CmdResult<()> {
    state.app.vault().unlock(&password).map_err(|_| crate::i18n::mark("Wrong password.").to_string())?;
    state.app.audit("user", "unlock", "");
    state.touch();
    tray::refresh(&handle);
    super::claim_relay(&handle);
    Ok(())
}

#[tauri::command]
async fn unlock_recovery(
    handle: AppHandle,
    state: State<'_, AppState>,
    recovery_key: String,
    new_password: String,
) -> CmdResult<()> {
    check_password(&new_password)?;
    state
        .app
        .vault()
        .unlock_with_recovery(&recovery_key, &new_password)
        .map_err(|_| crate::i18n::mark("Invalid recovery key.").to_string())?;
    state.app.audit("user", "unlock_recovery", "");
    state.touch();
    tray::refresh(&handle);
    super::claim_relay(&handle);
    Ok(())
}

/// Touch ID / keychain; false when it is not set up or was cancelled.
#[tauri::command]
async fn unlock_quick(handle: AppHandle, reason: Option<String>) -> bool {
    let reason =
        reason.unwrap_or_else(|| crate::i18n::t(&super::state(&handle).app.language(), "unlock the Blankey vault"));
    tauri::async_runtime::spawn_blocking(move || super::quick_unlock(&handle, &reason)).await.unwrap_or(false)
}

#[tauri::command]
fn lock(handle: AppHandle) {
    super::lock(&handle);
}

#[tauri::command]
fn touch(state: State<AppState>) {
    state.touch();
}

#[tauri::command]
fn set_busy(state: State<AppState>, busy: bool) {
    state.busy.store(busy, Ordering::SeqCst);
    state.touch();
}

#[tauri::command]
fn copy_text(handle: AppHandle, text: String) -> CmdResult<()> {
    handle.clipboard().write_text(text).map_err(err)
}

// -- workspaces & local backup -------------------------------------------------

/// The workspace this process has open: workspaces.json names another one from a switch until the relaunch.
fn open_workspace(app: &Blankey, workspaces: &Workspaces) -> String {
    let open = workspaces.list.iter().find(|w| workspaces.dir(&w.id) == app.config.data_dir);
    open.map_or_else(|| workspaces.active.clone(), |w| w.id.clone())
}

/// Names `id` as the open workspace and relaunches into it.
fn open_and_relaunch(handle: &AppHandle, mut workspaces: Workspaces, id: &str) -> CmdResult<()> {
    workspaces.set_active(id)?;
    workspaces.save().map_err(err)?;
    super::relaunch(handle)
}

fn workspace_name(name: &str) -> CmdResult<&str> {
    let name = name.trim();
    if name.is_empty() {
        return Err(crate::i18n::mark("Enter a name for the workspace.").into());
    }
    Ok(name)
}

#[tauri::command]
async fn workspace_switch(handle: AppHandle, state: State<'_, AppState>, id: String) -> CmdResult<()> {
    open_and_relaunch(&handle, Workspaces::load(&state.app.config.root_dir), &id)
}

/// A new, empty workspace; Blankey relaunches into it and asks for its master password.
#[tauri::command]
async fn workspace_create(handle: AppHandle, state: State<'_, AppState>, name: String) -> CmdResult<()> {
    let mut workspaces = Workspaces::load(&state.app.config.root_dir);
    let id = Workspaces::new_id();
    std::fs::create_dir_all(workspaces.dir(&id)).map_err(err)?;
    workspaces.add(&id, workspace_name(&name)?);
    open_and_relaunch(&handle, workspaces, &id)
}

/// A new workspace out of a local backup, opened with the backup's master password.
#[tauri::command]
async fn workspace_restore(
    handle: AppHandle,
    state: State<'_, AppState>,
    path: PathBuf,
    name: String,
    password: String,
) -> CmdResult<()> {
    let name = workspace_name(&name)?;
    let root = state.app.config.root_dir.clone();
    let id = Workspaces::new_id();
    let dir = Workspaces::load(&root).dir(&id);
    tauri::async_runtime::spawn_blocking(move || crate::backup::restore_into(&path, &password, &dir))
        .await
        .map_err(err)??;
    let mut workspaces = Workspaces::load(&root);
    workspaces.add(&id, name);
    open_and_relaunch(&handle, workspaces, &id)
}

/// Deletes the open workspace for good, after its master password; one whose vault was never created has none.
/// Its files go when Blankey starts again, in another workspace.
#[tauri::command]
async fn workspace_delete(
    handle: AppHandle,
    state: State<'_, AppState>,
    relay: RelayState<'_>,
    password: Option<String>,
) -> CmdResult<()> {
    let app = state.app.clone();
    let mut workspaces = Workspaces::load(&app.config.root_dir);
    let id = open_workspace(&app, &workspaces);
    workspaces.remove(&id)?;
    if app.vault().initialized() {
        let (app, password) = (app.clone(), password.unwrap_or_default());
        let known = tauri::async_runtime::spawn_blocking(move || app.vault().verify_password(&password)).await;
        if !known.map_err(err)? {
            return Err(crate::i18n::mark("Wrong password.").into());
        }
    }
    // what the keychain holds for this workspace: the sign-in to Blankey Online and the vault's key
    relay.logout();
    let _ = app.vault().disable_keyring();
    workspaces.save().map_err(err)?;
    super::relaunch(&handle)
}

/// Saves the open workspace as one file, encrypted with its master password; None when no place was picked.
#[tauri::command]
async fn backup_create(handle: AppHandle, state: State<'_, AppState>, password: String) -> CmdResult<Option<String>> {
    let app = state.app.clone();
    if !app.vault().unlocked() {
        return Err(crate::vault::VaultError::Locked.to_string());
    }
    // a large workspace takes a while: no auto-lock meanwhile
    state.busy.store(true, Ordering::SeqCst);
    let saved = save_backup(&handle, app, password).await;
    state.busy.store(false, Ordering::SeqCst);
    state.touch();
    saved
}

async fn save_backup(handle: &AppHandle, app: std::sync::Arc<Blankey>, password: String) -> CmdResult<Option<String>> {
    let keyed = app.clone();
    let key = tauri::async_runtime::spawn_blocking(move || keyed.backup_key(&password)).await.map_err(err)??;
    let workspaces = Workspaces::load(&app.config.root_dir);
    let name = workspaces.get(&open_workspace(&app, &workspaces)).map_or("Blankey", |w| w.name.as_str());
    let name: String = name.chars().map(|c| if matches!(c, '/' | '\\' | ':') { '-' } else { c }).collect();
    let file_name = format!("{name} {}.{}", chrono::Local::now().format("%Y-%m-%d"), crate::backup::EXTENSION);
    let picker = handle.dialog().file().set_title("Local backup").set_file_name(&file_name);
    let target = picker.add_filter("Blankey backup", &[crate::backup::EXTENSION]).blocking_save_file();
    let Some(mut target) = target.and_then(|p| p.into_path().ok()) else { return Ok(None) };
    if target.extension().is_none_or(|e| e != crate::backup::EXTENSION) {
        target.as_mut_os_string().push(format!(".{}", crate::backup::EXTENSION));
    }
    let saved = target.display().to_string();
    tauri::async_runtime::spawn_blocking(move || app.create_backup(&key, &target)).await.map_err(err)??;
    Ok(Some(saved))
}

/// The backup file to restore a workspace from; None when none was picked.
#[tauri::command]
async fn backup_pick(handle: AppHandle) -> CmdResult<Option<String>> {
    let picker = handle.dialog().file().set_title("Restore from backup");
    let picked = picker.add_filter("Blankey backup", &[crate::backup::EXTENSION]).blocking_pick_file();
    Ok(picked.and_then(|p| p.into_path().ok()).map(|p| p.display().to_string()))
}

// -- first use ---------------------------------------------------------------

/// Moves the first use on to the sample case ("case") or ends it (None).
#[tauri::command]
fn first_use_set(state: State<AppState>, stage: Option<String>) -> CmdResult<()> {
    if stage.as_deref().is_some_and(|s| s != "case") {
        return Err(format!("unknown first-use stage {stage:?}"));
    }
    state.app.vault().set_first_use(stage.as_deref()).map_err(err)?;
    state.app.audit("user", "first_use", stage.as_deref().unwrap_or("done"));
    Ok(())
}

/// The sample cases there are to try, described in the UI language.
#[tauri::command]
fn list_samples(state: State<AppState>) -> CmdResult<Vec<crate::sample::SampleInfo>> {
    crate::sample::list_samples(&state.app.language())
}

/// A case made from `sample` (the first one when none is named) in the UI language; it ends the first use.
#[tauri::command]
fn create_sample_case(handle: AppHandle, state: State<AppState>, sample: Option<String>) -> CmdResult<i64> {
    let id = state.app.create_sample_case(sample.as_deref(), &state.app.language())?;
    state.app.audit("user", "create_sample_case", &id.to_string());
    let _ = handle.emit("cases-changed", ());
    Ok(id)
}

/// Takes the guide off a sample case; the case stays.
#[tauri::command]
fn sample_guide_hide(state: State<AppState>, case_id: i64) -> CmdResult<()> {
    let vault = state.app.vault();
    let uuid = vault.get_case(case_id).map_err(err)?.uuid;
    vault.hide_sample_guide(&uuid).map_err(err)?;
    drop(vault);
    state.app.audit("user", "sample_guide_hide", &case_id.to_string());
    Ok(())
}

/// Adds Blankey to Claude Desktop's config, as the tray does; returns the config file's name.
#[tauri::command]
fn connect_claude_desktop() -> CmdResult<String> {
    let path = super::platform::connect_claude_desktop()?;
    Ok(path.file_name().and_then(|n| n.to_str()).unwrap_or("claude_desktop_config.json").to_string())
}

// -- cases -------------------------------------------------------------------

#[derive(Serialize)]
struct CaseRow {
    id: i64,
    title: String,
    updated_at: String,
    profiles: Vec<String>,
    files: i64,
    /// made from a sample
    sample: bool,
}

/// Latest change first, each with the names of its profiles and its file count.
#[tauri::command]
fn list_cases(state: State<AppState>) -> CmdResult<Vec<CaseRow>> {
    let vault = state.app.vault();
    let names: IndexMap<i64, String> =
        vault.list_profiles().map_err(err)?.into_iter().map(|p| (p.id, p.name)).collect();
    let links = vault.case_links().map_err(err)?;
    let files = vault.case_file_counts().map_err(err)?;
    let samples = vault.sample_cases().map_err(err)?;
    Ok(vault
        .list_cases()
        .map_err(err)?
        .into_iter()
        .map(|c| CaseRow {
            profiles: links
                .iter()
                .filter(|l| l.case_id == c.id)
                .filter_map(|l| names.get(&l.profile_id).cloned())
                .collect(),
            files: files.get(&c.id).copied().unwrap_or(0),
            sample: samples.contains_key(&c.uuid),
            id: c.id,
            title: c.title,
            updated_at: c.updated_at,
        })
        .collect())
}

#[tauri::command]
fn create_case(state: State<AppState>, title: String) -> CmdResult<i64> {
    let id = state.app.create_case(&title)?;
    state.app.audit("user", "create_case", &id.to_string());
    Ok(id)
}

#[derive(Serialize)]
struct CaseProfile {
    id: i64,
    name: String,
    kind: String,
    global: bool,
    role: String,
    /// how many cases it is in
    cases: usize,
    /// the name of the known document it was read from, in the UI language; empty for any other profile
    document: String,
}

/// The case with its notes (needs the vault unlocked), its profiles, how much of each kind it holds and, for one made
/// from a sample, its guide.
#[tauri::command]
fn get_case(state: State<AppState>, id: i64) -> CmdResult<Value> {
    let app = &state.app;
    let scope = app.scope(Some(id))?;
    let info = scope.case.clone().ok_or("Unknown case")?;
    let documents = app.profile_document_names()?;
    let profiles: Vec<CaseProfile> = app
        .case_profiles(id)?
        .into_iter()
        .map(|(p, role, cases)| CaseProfile {
            document: documents.get(&p.id).cloned().unwrap_or_default(),
            id: p.id,
            name: p.name,
            kind: p.kind,
            global: p.global,
            role,
            cases,
        })
        .collect();
    let (notes, counts, sample) = {
        let vault = app.vault();
        let sample = vault.sample_cases().map_err(err)?.contains_key(&info.uuid);
        (vault.case_notes(id).map_err(err)?, vault.case_counts(id).map_err(err)?, sample)
    };
    Ok(json!({
        "id": info.id, "title": info.title, "notes": notes, "sample": sample, "guide": app.sample_guide(id)?, "created_at": info.created_at, "updated_at": info.updated_at,
        "counts": {
            "files": counts.files, "profiles": profiles.len(), "templates": app.case_templates(&scope).len(),
            "fill_sets": counts.fill_sets, "documents": counts.documents, "activity": counts.requests,
        },
        "profiles": profiles,
    }))
}

#[tauri::command]
fn update_case(state: State<AppState>, id: i64, title: Option<String>, notes: Option<String>) -> CmdResult<()> {
    state.app.update_case(id, title.as_deref(), notes.as_deref())?;
    state.app.audit("user", "update_case", &id.to_string());
    Ok(())
}

#[tauri::command]
fn delete_case(
    handle: AppHandle,
    state: State<AppState>,
    chat: ChatState,
    id: i64,
) -> CmdResult<crate::cases::DeletedCase> {
    if chat.running().contains(&id) {
        return Err(t(&state.app.language(), "The assistant is working on this case. Stop it first."));
    }
    let deleted = state.app.delete_case(id)?;
    tray::refresh(&handle);
    let _ = handle.emit("requests-changed", ());
    Ok(deleted)
}

/// Files the user picks to import; nothing is imported yet.
#[tauri::command]
async fn pick_files(handle: AppHandle) -> CmdResult<Vec<PathBuf>> {
    let picked = handle.dialog().file().set_title("Import files into the case").blocking_pick_files();
    Ok(picked.unwrap_or_default().into_iter().filter_map(|p| p.into_path().ok()).collect())
}

#[derive(Deserialize)]
struct ImportItem {
    path: PathBuf,
    description: String,
}

/// The media type each picked file really has, by its content, before it is imported: the Import sheet asks before
/// it converts an old Word file. A file that cannot be read is left out.
#[tauri::command]
async fn recognize_files(paths: Vec<PathBuf>) -> CmdResult<Vec<Value>> {
    let recognized = move || {
        let mut files = Vec::new();
        for path in &paths {
            if let Ok(file) = crate::recognize::recognize_file(path) {
                files.push(json!({"path": path, "type": file.kind.media_type()}));
            }
        }
        files
    };
    tauri::async_runtime::spawn_blocking(recognized).await.map_err(err)
}

/// What an import did: how many files it kept and the files as kept, the names of the old Word files (.doc) it kept
/// as the .docx made from them, and of those it could not convert, which the assistant cannot read.
#[derive(Serialize)]
struct Imported {
    count: usize,
    files: Vec<CollectedFile>,
    converted: Vec<String>,
    old_word: Vec<String>,
}

/// Encrypts each file into the case with its description.
#[tauri::command]
async fn import_case_files(state: State<'_, AppState>, case_id: i64, items: Vec<ImportItem>) -> CmdResult<Imported> {
    let app = state.app.clone();
    let files: Vec<(PathBuf, String)> = items.into_iter().map(|i| (i.path, i.description.trim().to_string())).collect();
    tauri::async_runtime::spawn_blocking(move || {
        let ids = app.keep_files(crate::links::FileOwner::Case(case_id), &files)?;
        // a known document among them (an ID card, a registration certificate) becomes a profile of the case
        app.read_new_files(ids.clone());
        let vault = app.vault();
        let kept: Vec<CollectedFile> = ids.iter().filter_map(|id| vault.get_collected_file(*id).ok()).collect();
        // a converted file is kept under a .docx name its source did not have
        let picked = |file: &CollectedFile| {
            files.iter().any(|(path, _)| path.file_name().is_some_and(|n| n == file.name.as_str()))
        };
        let converted = kept.iter().filter(|file| !picked(file)).map(|file| file.name.clone()).collect();
        let old_word =
            kept.iter().filter(|file| crate::cases::is_old_word(file)).map(|file| file.name.clone()).collect();
        Ok(Imported { count: ids.len(), files: kept, converted, old_word })
    })
    .await
    .map_err(err)?
}

/// Changes a case file's description, its name, or both.
#[tauri::command]
fn update_case_file(
    state: State<AppState>,
    id: i64,
    description: Option<String>,
    name: Option<String>,
) -> CmdResult<()> {
    let vault = state.app.vault();
    if let Some(description) = description {
        vault.set_file_description(id, description.trim()).map_err(err)?;
    }
    if let Some(name) = name.as_deref().map(str::trim).filter(|n| !n.is_empty()) {
        vault.set_file_name(id, name).map_err(err)?;
    }
    drop(vault);
    state.app.audit("user", "update_case_file", &id.to_string());
    Ok(())
}

/// Image types the window can show as they are.
const SHOWN_IMAGES: &[&str] = &["image/png", "image/jpeg", "image/gif", "image/webp"];

/// A case file shown inside Blankey: a Word file as HTML (an old .doc converted first), a PDF as its pages, an
/// image as it is.
fn case_file_preview_of(app: &Blankey, id: i64) -> Result<Preview, String> {
    let file = app.vault().get_collected_file(id).map_err(err)?;
    let content = || app.vault().load_collected_file(id).map(|(_, content)| content).map_err(err);
    Ok(match crate::cases::readable_kind(&file.file_type) {
        Some("pdf") => preview::pdf_view(&content()?),
        Some(_) => preview::docx_view(&review_path(app, &crate::cases::case_file_source(id))?.0),
        None if SHOWN_IMAGES.contains(&file.file_type.as_str()) => Preview::image(&file.file_type, &content()?),
        // an old Word file kept as it is: shown through the .docx made from it, when this computer can make one
        None if crate::cases::is_old_word(&file) => match app.converted(&content()?) {
            Ok(docx) => preview::docx_view(&app.scratch_file("docx", &docx)?),
            Err(_) => Preview::Error { message: t(&app.language(), "Blankey cannot show this kind of file") },
        },
        None => Preview::Error { message: t(&app.language(), "Blankey cannot show this kind of file") },
    })
}

/// A generated document shown inside Blankey, with what its heading says.
#[derive(Serialize)]
struct DocumentView {
    title: String,
    filename: String,
    preview: Preview,
}

fn document_view(app: &Blankey, id: i64) -> Result<DocumentView, String> {
    let (filename, content) = app.vault().load_document(id).map_err(err)?;
    let title = app.vault().list_documents().map_err(err)?.into_iter().find(|d| d.id == id).map(|d| d.title);
    let preview = if filename.to_lowercase().ends_with(".pdf") {
        preview::pdf_view(&content)
    } else {
        preview::docx_view(&app.scratch_file("docx", &content)?)
    };
    Ok(DocumentView { title: title.unwrap_or_else(|| filename.clone()), filename, preview })
}

#[tauri::command]
async fn document_preview(state: State<'_, AppState>, id: i64) -> CmdResult<DocumentView> {
    let app = state.app.clone();
    let view = tauri::async_runtime::spawn_blocking(move || document_view(&app, id)).await.map_err(err)??;
    state.app.audit("user", "open_document", &id.to_string());
    Ok(view)
}

/// The system's print dialog for what the window shows; the print styles leave only the open file or document.
#[tauri::command]
fn print_window(window: tauri::WebviewWindow) -> CmdResult<()> {
    window.print().map_err(err)
}

#[tauri::command]
async fn case_file_preview(state: State<'_, AppState>, id: i64) -> CmdResult<Preview> {
    let app = state.app.clone();
    let preview = tauri::async_runtime::spawn_blocking(move || case_file_preview_of(&app, id)).await.map_err(err)??;
    state.app.audit("user", "open_collected_file", &id.to_string());
    Ok(preview)
}

#[derive(Serialize)]
struct LinkableProfile {
    id: i64,
    name: String,
    kind: String,
    global: bool,
    /// the titles of the cases it is in
    cases: Vec<String>,
}

/// What the case can add: global profiles not in it yet, and the local profiles of other cases.
#[tauri::command]
fn linkable_profiles(state: State<AppState>, case_id: i64) -> CmdResult<Vec<LinkableProfile>> {
    let titles = case_titles(&state.app)?;
    let vault = state.app.vault();
    let links = vault.case_links().map_err(err)?;
    Ok(vault
        .list_profiles()
        .map_err(err)?
        .into_iter()
        .filter(|p| !links.iter().any(|l| l.case_id == case_id && l.profile_id == p.id))
        .filter_map(|p| {
            let cases: Vec<String> =
                links.iter().filter(|l| l.profile_id == p.id).filter_map(|l| titles.get(&l.case_id).cloned()).collect();
            (p.global || !cases.is_empty()).then_some(LinkableProfile {
                id: p.id,
                name: p.name,
                kind: p.kind,
                global: p.global,
                cases,
            })
        })
        .collect())
}

/// Adds the profile to the case, or changes its role there.
#[tauri::command]
fn link_case_profile(state: State<AppState>, case_id: i64, profile_id: i64, role: String) -> CmdResult<()> {
    state.app.link_profile(case_id, profile_id, &role)?;
    state.app.audit("user", "link_profile", &format!("case={case_id} profile={profile_id}"));
    Ok(())
}

/// True when the profile was local to this case only, and so deleted.
#[tauri::command]
fn remove_case_profile(state: State<AppState>, case_id: i64, profile_id: i64) -> CmdResult<bool> {
    let deleted = state.app.remove_case_profile(case_id, profile_id)?;
    let action = if deleted { "delete_profile" } else { "unlink_profile" };
    state.app.audit("user", action, &format!("case={case_id} profile={profile_id}"));
    Ok(deleted)
}

// -- profiles ----------------------------------------------------------------

/// Global profiles; a case's own are listed with the case.
#[tauri::command]
fn list_profiles(state: State<AppState>) -> CmdResult<Vec<crate::vault::Profile>> {
    let app = &state.app;
    app.visible_profiles(&app.scope(None)?)
}

/// In a case: local to it and linked with the role.
#[tauri::command]
fn create_profile(
    state: State<AppState>,
    name: String,
    kind: String,
    case_id: Option<i64>,
    role: Option<String>,
) -> CmdResult<i64> {
    let id = match case_id {
        Some(case) => state.app.create_case_profile(case, &name, &kind, role.as_deref().unwrap_or_default())?,
        None => state.app.vault().create_profile(name.trim(), kind.trim()).map_err(err)?,
    };
    state.app.audit("user", "create_profile", &id.to_string());
    Ok(id)
}

#[tauri::command]
fn make_profile_global(state: State<AppState>, id: i64) -> CmdResult<()> {
    state.app.vault().make_profile_global(id).map_err(err)?;
    state.app.audit("user", "make_profile_global", &id.to_string());
    Ok(())
}

#[tauri::command]
fn update_profile(state: State<AppState>, id: i64, name: String, kind: String) -> CmdResult<()> {
    state.app.vault().update_profile(id, name.trim(), kind.trim()).map_err(err)
}

#[tauri::command]
fn delete_profile(state: State<AppState>, id: i64) -> CmdResult<()> {
    state.app.vault().delete_profile(id).map_err(err)?;
    state.app.audit("user", "delete_profile", &id.to_string());
    Ok(())
}

#[tauri::command]
fn profile_fields(state: State<AppState>, id: i64) -> CmdResult<Vec<crate::vault::Field>> {
    state.app.vault().fields(id).map_err(err)
}

#[derive(Deserialize)]
struct FieldEdit {
    key: String,
    label: String,
    #[serde(rename = "type")]
    field_type: String,
    value: String,
}

/// Validates every row first; returns the problems (labelled by key) without saving when there are any.
#[tauri::command]
fn save_fields(
    state: State<AppState>,
    id: i64,
    fields: Vec<FieldEdit>,
    removed: Vec<String>,
) -> CmdResult<Vec<Problem>> {
    let mut errors = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut inputs = Vec::new();
    for f in &fields {
        let key = f.key.trim();
        if key.is_empty() {
            continue;
        }
        if key.starts_with('.') || key.ends_with('.') || key.contains(char::is_whitespace) {
            errors.push(Problem::new(key, key, crate::i18n::mark("use dotted words without spaces")));
        }
        if !seen.insert(key.to_string()) {
            errors.push(Problem::new(key, key, crate::i18n::mark("duplicate key")));
        }
        let field_type = if fieldtypes::is_type(&f.field_type) { f.field_type.as_str() } else { "text" };
        let value = f.value.trim();
        if let Some(message) = fieldtypes::validate(field_type, value) {
            errors.push(Problem::new(key, key, message));
        }
        inputs.push(FieldInput::new(key, value, f.label.trim(), field_type));
    }
    if !errors.is_empty() {
        return Ok(errors);
    }
    let mut vault = state.app.vault();
    for key in removed.iter().filter(|k| !seen.contains(*k)) {
        vault.delete_field(id, key).map_err(err)?;
    }
    vault.set_values(id, &inputs).map_err(err)?;
    let _ = vault.audit("user", "save_profile", &id.to_string());
    Ok(errors)
}

// -- templates -----------------------------------------------------------------

#[derive(Serialize)]
struct TemplateCard {
    id: String,
    name: String,
    kind: &'static str,
    description: String,
    blanks: usize,
    used_by: Vec<String>,
    /// lib:<id> when made from a library file
    source: Option<String>,
    stale: String,
    /// made in the case the list is for, and not made global since
    local: bool,
}

fn blanks(template: &crate::templates::Template) -> usize {
    match template.kind {
        TemplateKind::Docx => docx::variables(&template.source_path()).map(|v| v.len()).unwrap_or(0),
        _ => template.fields.len(),
    }
}

/// Without a case the global templates; with one its own first, then the global ones.
#[tauri::command]
fn list_templates(state: State<AppState>, case_id: Option<i64>) -> CmdResult<Vec<TemplateCard>> {
    let app = &state.app;
    let scope = app.scope(case_id)?;
    let sets = app.vault().list_fill_sets().map_err(err)?;
    let mut templates = app.visible_templates(&scope);
    templates.sort_by_key(|t| scope.template_case(t).is_none());
    Ok(templates
        .iter()
        .map(|t| TemplateCard {
            id: t.id.clone(),
            name: t.name.clone(),
            kind: t.kind.as_str(),
            description: t.description.clone(),
            blanks: blanks(t),
            used_by: sets.iter().filter(|s| s.templates.contains(&t.id)).map(|s| s.name.clone()).collect(),
            source: t.origin.as_ref().map(|o| o.file.clone()),
            stale: t.stale.clone(),
            local: scope.template_case(t).is_some(),
        })
        .collect())
}

#[tauri::command]
fn make_template_global(state: State<AppState>, id: String) -> CmdResult<()> {
    state.app.make_template_global(&id)?;
    state.app.audit("user", "make_template_global", &id);
    Ok(())
}

#[tauri::command]
async fn template_preview(state: State<'_, AppState>, id: String) -> CmdResult<Value> {
    let template = state.app.templates.get(&id)?;
    let card_roles = template.roles.clone();
    let fields = template.fields.clone();
    let labels = template.labels.clone();
    let examples = state.app.templates.examples(&id)?;
    let blank_count = blanks(&template);
    let preview = tauri::async_runtime::spawn_blocking(move || preview::preview(&template, None)).await.map_err(err)?;
    Ok(json!({
        "roles": card_roles, "fields": fields, "labels": labels, "examples": examples,
        "blanks": blank_count, "preview": preview,
    }))
}

#[tauri::command]
fn delete_template(state: State<AppState>, id: String) -> CmdResult<()> {
    state.app.templates.delete(&id)?;
    state.app.audit("user", "delete_template", &id);
    Ok(())
}

#[tauri::command]
fn show_template_folder(state: State<AppState>, id: Option<String>) -> CmdResult<()> {
    let path = match id {
        Some(id) => state.app.templates.get(&id)?.directory,
        None => state.app.templates.root().to_path_buf(),
    };
    platform::reveal(&path)
}

// -- library folders -----------------------------------------------------------

#[tauri::command]
fn library_roots(state: State<AppState>) -> CmdResult<Vec<crate::library::Root>> {
    state.app.library.roots()
}

/// Lets the user pick a folder and indexes it; None when the picker was closed.
#[tauri::command]
async fn add_library_root(handle: AppHandle, state: State<'_, AppState>) -> CmdResult<Option<Value>> {
    let picked = handle.dialog().file().set_title("Add a folder of templates").blocking_pick_folder();
    let Some(folder) = picked.and_then(|p| p.into_path().ok()) else { return Ok(None) };
    let app = state.app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let id = app.library.add_root(&folder)?;
        app.audit("user", "add_library_root", &id.to_string());
        let report = app.library.scan_root(id)?;
        Ok(Some(json!({"id": id, "report": report})))
    })
    .await
    .map_err(err)?
}

#[tauri::command]
fn remove_library_root(state: State<AppState>, id: i64) -> CmdResult<()> {
    state.app.library.remove_root(id)?;
    state.app.audit("user", "remove_library_root", &id.to_string());
    Ok(())
}

/// Files of the library folders that no global template was made from yet.
#[tauri::command]
fn library_files(state: State<AppState>) -> CmdResult<Vec<crate::library::LibraryFile>> {
    let app = &state.app;
    let global = app.visible_templates(&app.scope(None)?);
    let used: Vec<String> = global.into_iter().filter_map(|t| t.origin.map(|o| o.file)).collect();
    Ok(state.app.library.files()?.into_iter().filter(|f| !used.contains(&f.source())).collect())
}

#[tauri::command]
async fn rescan_library(state: State<'_, AppState>) -> CmdResult<()> {
    let app = state.app.clone();
    tauri::async_runtime::spawn_blocking(move || app.sync_library(std::time::Duration::ZERO)).await.map_err(err)
}

#[tauri::command]
async fn library_preview(state: State<'_, AppState>, id: i64) -> CmdResult<Preview> {
    let file = state.app.library.file(id)?;
    tauri::async_runtime::spawn_blocking(move || preview::file_preview(&file.path, &file.kind)).await.map_err(err)
}

/// The file a PII review is about: a library file (lib:<id>), a case file (casefile:<id>) or a file picked for a
/// request, by path.
fn review_path(app: &Blankey, source: &str) -> Result<(ScratchFile, String), String> {
    let path = if source.starts_with("lib:") {
        ScratchFile::kept(app.library.path(source)?)
    } else if source.starts_with("casefile:") {
        app.case_file(source)?.0
    } else {
        ScratchFile::kept(PathBuf::from(source))
    };
    let kind = path.extension().and_then(|e| e.to_str()).unwrap_or_default().to_lowercase();
    Ok((path, kind))
}

/// The file as the assistant will read it: the preview with hidden values (and those the user let through)
/// highlighted, and one list of both. `user`: added by the user, so it can be removed.
fn review(app: &Blankey, source: &str) -> Result<Value, String> {
    let (path, kind) = review_path(app, source)?;
    let corrections = app.pii_corrections(source, &path)?;
    let doc = pii::Document::open(&path, &kind, &corrections)?;
    // what the user hid themselves can be removed; a value the user shows that detection would hide cannot
    let added: Vec<String> = corrections.hide.iter().map(|v| review_key(v)).collect();
    let unshown = pii::Corrections { hide: corrections.hide.clone(), ..Default::default() };
    let detected: Vec<String> = pii::Document::open(&path, &kind, &unshown)?
        .hidden()
        .iter()
        .filter_map(|h| h["value"].as_str().map(review_key))
        .filter(|key| !added.contains(key))
        .collect();
    let mut members: Vec<Value> = doc
        .hidden()
        .into_iter()
        .map(|mut h| {
            h["hidden"] = json!(true);
            h["user"] = json!(added.contains(&review_key(h["value"].as_str().unwrap_or_default())));
            h
        })
        .collect();
    for (i, value) in corrections.show.iter().enumerate() {
        members.push(json!({"id": format!("shown:{i}"), "value": value, "occurrences": doc.count(value),
                            "hidden": false, "user": !detected.contains(&review_key(value)), "first": doc.first(value)}));
    }
    Ok(json!({"preview": review_preview(&doc, &path, &kind, &corrections)?, "items": review_rows(members)}))
}

/// The form a value is grouped by in the review: case, quotes and spacing aside.
fn review_key(value: &str) -> String {
    value
        .replace(['„', '“', '”', '"', '«', '»'], "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(|c: char| c.is_ascii_punctuation())
        .to_lowercase()
}

/// One row per value („ПРИМЕР“ ЕООД with and without quotes, a hidden spelling and a shown one), in document
/// order, so showing or hiding never moves a row. A row is hidden while any of its members is.
fn review_rows(members: Vec<Value>) -> Vec<Value> {
    let place = |m: &Value| m["first"].as_array().map(|f| (f[0].as_u64().unwrap_or(0), f[1].as_u64().unwrap_or(0)));
    let mut rows: IndexMap<String, Vec<Value>> = IndexMap::new();
    let mut sorted = members;
    sorted.sort_by_key(|m| (place(m).is_none(), place(m)));
    for m in sorted {
        rows.entry(review_key(m["value"].as_str().unwrap_or_default())).or_default().push(m);
    }
    rows.into_iter()
        .map(|(key, members)| {
            json!({
                "key": key,
                "value": members[0]["value"],
                "hidden": members.iter().any(|m| m["hidden"] == true),
                "user": members.iter().any(|m| m["user"] == true),
                "occurrences": members.iter().filter_map(|m| m["occurrences"].as_u64()).sum::<u64>(),
                "ids": members.iter().map(|m| m["id"].clone()).collect::<Vec<_>>(),
                "members": members,
            })
        })
        .collect()
}

fn review_preview(
    doc: &pii::Document,
    path: &std::path::Path,
    kind: &str,
    corrections: &pii::Corrections,
) -> Result<Preview, String> {
    Ok(match kind {
        "docx" => Preview::Html { html: doc.html(&corrections.show)?, names: Vec::new() },
        _ => {
            let bytes = std::fs::read(path).map_err(err)?;
            let mut boxes = doc.places();
            let needles: IndexMap<String, String> =
                corrections.show.iter().enumerate().map(|(i, v)| (format!("shown:{i}"), v.clone())).collect();
            boxes.extend(crate::render::preview::find_text(&bytes, &needles)?);
            Preview::Pages { pages: preview::pages(&bytes, &boxes, preview::FILE_PAGES)?, names: Vec::new() }
        }
    })
}

#[tauri::command]
async fn pii_review(state: State<'_, AppState>, source: String) -> CmdResult<Value> {
    let app = state.app.clone();
    tauri::async_runtime::spawn_blocking(move || review(&app, &source)).await.map_err(err)?
}

/// A change to what the assistant sees of a file. `action`: hide, show, forget (a value the user added), dismiss
/// (a detected value that is not personal) or remove (whichever of the two applies). The values are `texts`, every
/// spelling of hidden `entities`, or a selection in the docx preview (UTF-16 offsets `start`..`end` in `block`).
#[derive(Deserialize)]
struct Correction {
    action: String,
    #[serde(default)]
    texts: Vec<String>,
    #[serde(default)]
    entities: Vec<String>,
    block: Option<usize>,
    start: Option<usize>,
    end: Option<usize>,
}

/// Applies a correction and returns the new review.
#[tauri::command]
async fn pii_correct(state: State<'_, AppState>, source: String, correction: Correction) -> CmdResult<Value> {
    let app = state.app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let (path, kind) = review_path(&app, &source)?;
        let mut corrections = app.pii_corrections(&source, &path)?;
        let doc = pii::Document::open(&path, &kind, &corrections)?;
        let Correction { action, texts, entities, block, start, end } = correction;
        let mut values = texts;
        values.extend(entities.iter().flat_map(|e| doc.surfaces(e)));
        if let (Some(block), Some(start), Some(end)) = (block, start, end) {
            values.extend(doc.selection(block, start, end));
        }
        for value in &values {
            match action.as_str() {
                "hide" => {
                    corrections.hide(value, false);
                    let still_shown = pii::Document::open(&path, &kind, &corrections)?
                        .hidden()
                        .iter()
                        .all(|h| h["value"].as_str().map(str::to_lowercase) != Some(value.to_lowercase()));
                    corrections.hide(value, still_shown);
                }
                "show" => corrections.show(value),
                "forget" => corrections.forget(value),
                "dismiss" => corrections.dismiss(value),
                "remove" => corrections.remove(value),
                other => return Err(format!("Unknown action {other}")),
            }
        }
        if !values.is_empty() {
            app.set_pii_corrections(&source, &path, &corrections)?;
        }
        review(&app, &source)
    })
    .await
    .map_err(err)?
}

/// Opens the user's own file in its default app; edits there are picked up by the next scan.
#[tauri::command]
fn open_library_file(state: State<AppState>, id: i64) -> CmdResult<()> {
    open::that_detached(state.app.library.path(&format!("lib:{id}"))?).map_err(err)
}

#[tauri::command]
fn show_library_file(state: State<AppState>, id: i64) -> CmdResult<()> {
    platform::reveal(&state.app.library.file(id)?.path)
}

// -- documents -----------------------------------------------------------------

/// A row of a global list, with the title of the case it is in.
#[derive(Serialize)]
struct InCase<T> {
    #[serde(flatten)]
    row: T,
    case_title: Option<String>,
}

/// case id -> title
fn case_titles(app: &Blankey) -> CmdResult<IndexMap<i64, String>> {
    Ok(app.vault().list_cases().map_err(err)?.into_iter().map(|c| (c.id, c.title)).collect())
}

/// Without a case: every row, each with its case's title. With one: that case's rows.
fn in_case<T>(
    rows: Vec<T>,
    case_id: Option<i64>,
    titles: &IndexMap<i64, String>,
    case_of: impl Fn(&T) -> Option<i64>,
) -> Vec<InCase<T>> {
    rows.into_iter()
        .filter(|row| case_id.is_none() || case_of(row) == case_id)
        .map(|row| InCase { case_title: case_of(&row).and_then(|id| titles.get(&id).cloned()), row })
        .collect()
}

#[tauri::command]
fn list_documents(state: State<AppState>, case_id: Option<i64>) -> CmdResult<Vec<InCase<crate::vault::DocumentInfo>>> {
    let titles = case_titles(&state.app)?;
    let documents = state.app.vault().list_documents().map_err(err)?;
    Ok(in_case(documents, case_id, &titles, |d| d.case_id))
}

#[tauri::command]
fn open_documents(state: State<AppState>, ids: Vec<i64>) -> CmdResult<()> {
    for id in ids {
        let (filename, content) = state.app.vault().load_document(id).map_err(err)?;
        platform::open_document(&filename, &content)?;
        state.app.audit("user", "open_document", &id.to_string());
    }
    Ok(())
}

#[tauri::command]
async fn export_document(handle: AppHandle, state: State<'_, AppState>, id: i64) -> CmdResult<Option<String>> {
    let (filename, content) = state.app.vault().load_document(id).map_err(err)?;
    let target = handle.dialog().file().set_title("Export").set_file_name(&filename).blocking_save_file();
    let Some(target) = target.and_then(|p| p.into_path().ok()) else { return Ok(None) };
    std::fs::write(&target, content).map_err(err)?;
    state.app.audit("user", "export_document", &id.to_string());
    Ok(Some(target.display().to_string()))
}

#[tauri::command]
fn delete_documents(state: State<AppState>, ids: Vec<i64>) -> CmdResult<()> {
    let vault = state.app.vault();
    for id in ids {
        vault.delete_document(id).map_err(err)?;
        let _ = vault.audit("user", "delete_document", &id.to_string());
    }
    Ok(())
}

#[derive(Serialize)]
struct CollectedRow {
    #[serde(flatten)]
    file: CollectedFile,
    link_title: String,
    profile_name: Option<String>,
    /// the name of the known document the file was read as, in the UI language; empty for any other file
    document: String,
    /// it is being read right now
    reading: bool,
}

/// A recognized case file beside the profile it became: what the profile holds, what the document says, and where.
#[tauri::command]
async fn check_document(state: State<'_, AppState>, id: i64) -> CmdResult<crate::known::DocumentCheck> {
    let app = state.app.clone();
    let check = move || {
        let check = app.check_document(id)?;
        // read before readings were kept: read again behind the sheet, for the boxes the next time it opens
        if check.unread {
            app.keep_reading(id);
        }
        Ok(check)
    };
    tauri::async_runtime::spawn_blocking(check).await.map_err(err)?
}

/// Reads a case file again as a known document, in the background: for a file imported before documents were
/// read, or one that did not read the first time.
#[tauri::command]
fn read_case_file(state: State<AppState>, id: i64) -> CmdResult<()> {
    state.app.read_new_files(vec![id]);
    Ok(())
}

/// Saves the values checked against the document into its profile; the problems when one is not valid.
#[tauri::command]
fn save_document_check(state: State<AppState>, id: i64, values: IndexMap<String, String>) -> CmdResult<Vec<Problem>> {
    state.app.save_document_check(id, &values)
}

/// Files kept with profiles (from collection links or added by hand) and imported into cases; with a case only its
/// own.
#[tauri::command]
fn list_collected_files(state: State<AppState>, case_id: Option<i64>) -> CmdResult<Vec<CollectedRow>> {
    let vault = state.app.vault();
    let titles: IndexMap<String, String> =
        vault.list_links().map_err(err)?.into_iter().map(|l| (l.link_id, l.title)).collect();
    let names: IndexMap<i64, String> =
        vault.list_profiles().map_err(err)?.into_iter().map(|p| (p.id, p.name)).collect();
    let (reading, language) = (state.app.files_being_read(), state.app.language());
    Ok(vault
        .list_collected_files()
        .map_err(err)?
        .into_iter()
        .filter(|file| case_id.is_none() || file.case_id == case_id)
        .map(|file| CollectedRow {
            link_title: titles.get(&file.link_id).cloned().unwrap_or_default(),
            profile_name: file.profile_id.and_then(|id| names.get(&id).cloned()),
            document: crate::known::document_name(&file, &language),
            reading: reading.contains(&file.id),
            file,
        })
        .collect())
}

#[tauri::command]
fn open_collected_files(state: State<AppState>, ids: Vec<i64>) -> CmdResult<()> {
    for id in ids {
        let (file, content) = state.app.vault().load_collected_file(id).map_err(err)?;
        platform::open_document(&file.name, &content)?;
        state.app.audit("user", "open_collected_file", &id.to_string());
    }
    Ok(())
}

#[tauri::command]
async fn export_collected_file(handle: AppHandle, state: State<'_, AppState>, id: i64) -> CmdResult<Option<String>> {
    let name = state.app.vault().load_collected_file(id).map_err(err)?.0.name;
    let target = handle.dialog().file().set_title("Export").set_file_name(&name).blocking_save_file();
    let Some(target) = target.and_then(|p| p.into_path().ok()) else { return Ok(None) };
    state.app.export_collected_file(id, &target)?;
    Ok(Some(target.display().to_string()))
}

/// Files the user picks to keep with a profile; the number added.
#[tauri::command]
async fn add_profile_files(handle: AppHandle, state: State<'_, AppState>, profile_id: i64) -> CmdResult<usize> {
    let picked = handle.dialog().file().set_title("Add files to the profile").blocking_pick_files();
    let paths: Vec<PathBuf> = picked.unwrap_or_default().into_iter().filter_map(|p| p.into_path().ok()).collect();
    state.app.add_profile_files(profile_id, &paths)
}

#[tauri::command]
fn delete_collected_files(state: State<AppState>, ids: Vec<i64>) -> CmdResult<()> {
    {
        let vault = state.app.vault();
        for id in ids {
            vault.delete_collected_file(id).map_err(err)?;
            let _ = vault.audit("user", "delete_collected_file", &id.to_string());
        }
    }
    state.app.clear_scratch();
    Ok(())
}

// -- fill sets -----------------------------------------------------------------

#[derive(Serialize)]
struct FillSetRow {
    id: i64,
    name: String,
    templates: Vec<String>,
    profiles: Vec<String>,
    updated_at: String,
    case_id: Option<i64>,
}

#[tauri::command]
fn list_fill_sets(state: State<AppState>, case_id: Option<i64>) -> CmdResult<Vec<InCase<FillSetRow>>> {
    let titles = case_titles(&state.app)?;
    let vault = state.app.vault();
    let names: IndexMap<i64, String> =
        vault.list_profiles().map_err(err)?.into_iter().map(|p| (p.id, p.name)).collect();
    let rows = vault
        .list_fill_sets()
        .map_err(err)?
        .into_iter()
        .map(|info| FillSetRow {
            id: info.id,
            name: info.name,
            templates: info.templates,
            profiles: info
                .profiles
                .values()
                .map(|id| names.get(id).cloned().unwrap_or_else(|| format!("#{id}")))
                .collect(),
            updated_at: info.updated_at,
            case_id: info.case_id,
        })
        .collect();
    Ok(in_case(rows, case_id, &titles, |row| row.case_id))
}

#[tauri::command]
async fn generate_fill_set(state: State<'_, AppState>, id: i64) -> CmdResult<Vec<i64>> {
    let app = state.app.clone();
    tauri::async_runtime::spawn_blocking(move || app.generate_fill(id)).await.map_err(err)?.map_err(err)
}

#[tauri::command]
fn delete_fill_set(state: State<AppState>, id: i64) -> CmdResult<()> {
    state.app.vault().delete_fill_set(id).map_err(err)?;
    state.app.audit("user", "delete_fill_set", &id.to_string());
    Ok(())
}

// -- requests from AI assistants --------------------------------------------------------

fn request_label(lang: &str, kind: &str) -> String {
    let label = match kind {
        PROFILE_INPUT => "Profile data",
        "generate" => "Generate document",
        FILL => "Fill documents",
        FILE => "File",
        LINK_SUBMISSION => "Submission",
        COLLECTION_LINK => "Collection link",
        other => return other.to_string(),
    };
    t(lang, label)
}

/// One-line outcome of a request, from its metadata-only result.
fn request_outcome(lang: &str, request: &Request) -> String {
    let result = request.result.clone().unwrap_or_else(|| json!({}));
    let outcome = result.get("outcome").and_then(Value::as_str).unwrap_or("");
    if request.status == "pending" {
        return t(lang, "Waiting for you");
    }
    match (request.kind.as_str(), outcome) {
        (LINK_SUBMISSION, "revoked") => return t(lang, "Dropped: the link was revoked"),
        (LINK_SUBMISSION, "damaged") => return t(lang, "Dropped: could not be opened"),
        (LINK_SUBMISSION, "discarded") => return t(lang, "Discarded"),
        _ => {}
    }
    if request.status == "cancelled" || outcome == "cancelled" {
        return t(lang, "Cancelled");
    }
    let count = |name: &str| result.get(name).and_then(Value::as_array).map_or(0, Vec::len);
    let saved_fields = || {
        let fields = result.get("fields").and_then(Value::as_array).into_iter().flatten();
        fields.filter(|f| f.get("status").and_then(Value::as_str) == Some("saved")).count()
    };
    match request.kind.as_str() {
        PROFILE_INPUT => {
            let saved = saved_fields();
            let fields = tn(lang, saved, "{n} field", "{n} fields");
            match count("fields") - saved {
                0 => tf(lang, "Saved {fields}", &[("fields", &fields)]),
                skipped => tf(lang, "Saved {fields}, {skipped} skipped", &[("fields", &fields), ("skipped", &skipped)]),
            }
        }
        "generate" => t(lang, "Document generated"),
        FILL => {
            let documents = count("document_ids");
            let text = match documents {
                0 => t(lang, "Fill set saved"),
                n => tn(lang, n, "{n} document generated", "{n} documents generated"),
            };
            match count("empty") {
                0 => text,
                empty => tf(lang, "{text}, {empty} empty", &[("text", &text), ("empty", &empty)]),
            }
        }
        FILE => match result.get("name").and_then(Value::as_str) {
            Some(name) => tf(lang, "Shared {name}", &[("name", &name)]),
            None => t(lang, "Shared a file"),
        },
        LINK_SUBMISSION => {
            let fields = tn(lang, saved_fields(), "{n} field", "{n} fields");
            let files = tn(lang, count("files"), "{n} file", "{n} files");
            tf(lang, "Saved {fields}, {files}", &[("fields", &fields), ("files", &files)])
        }
        COLLECTION_LINK => t(lang, "Link created"),
        _ => {
            if outcome.is_empty() {
                request.status.clone()
            } else {
                outcome.to_string()
            }
        }
    }
}

fn request_details(
    lang: &str,
    request: &Request,
    names: &IndexMap<String, String>,
    links: &IndexMap<String, String>,
) -> String {
    let payload = &request.payload;
    if request.kind == LINK_SUBMISSION {
        let title = payload.get("link_id").and_then(Value::as_str).and_then(|id| links.get(id));
        return match title {
            Some(title) => tf(lang, "Submission for {title}", &[("title", title)]),
            None => String::new(),
        };
    }
    if let Some(reason) = payload.get("reason").and_then(Value::as_str).filter(|r| !r.is_empty()) {
        return reason.to_string();
    }
    match request.kind.as_str() {
        PROFILE_INPUT => {
            tn(lang, payload.get("fields").and_then(Value::as_array).map_or(0, Vec::len), "{n} field", "{n} fields")
        }
        FILL => {
            let templates: Vec<String> = payload
                .get("templates")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|t| names.get(t).cloned().unwrap_or_else(|| t.to_string()))
                .collect();
            format!("{} · {}", templates.join(", "), payload.get("name").and_then(Value::as_str).unwrap_or(""))
        }
        _ => String::new(),
    }
}

#[derive(Serialize)]
struct ActivityRow {
    id: i64,
    kind: String,
    label: String,
    details: String,
    outcome: String,
    time: String,
    status: String,
    fill_set_id: Option<i64>,
    document_ids: Vec<i64>,
    case_id: Option<i64>,
}

/// Everything the assistant asked for, waiting requests first; with a case only its requests. Metadata only.
#[tauri::command]
fn list_activity(state: State<AppState>, case_id: Option<i64>) -> CmdResult<Vec<InCase<ActivityRow>>> {
    let titles = case_titles(&state.app)?;
    let names: IndexMap<String, String> = state.app.templates.all().into_iter().map(|t| (t.id, t.name)).collect();
    let lang = state.app.language();
    let vault = state.app.vault();
    let links: IndexMap<String, String> =
        vault.list_links().map_err(err)?.into_iter().map(|l| (l.link_id, l.title)).collect();
    let fill_sets: Vec<i64> = vault.list_fill_sets().map_err(err)?.iter().map(|f| f.id).collect();
    let documents: Vec<i64> = vault.list_documents().map_err(err)?.iter().map(|d| d.id).collect();
    let mut requests = vault.list_requests(None).map_err(err)?;
    requests.sort_by_key(|r| (r.status != "pending", -r.id));
    let rows = requests
        .iter()
        .map(|r| {
            let result = r.result.clone().unwrap_or_default();
            let fill_set_id = result.get("fill_set_id").and_then(Value::as_i64).filter(|id| fill_sets.contains(id));
            let mut document_ids: Vec<i64> = result
                .get("document_ids")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_i64)
                .collect();
            document_ids.extend(result.get("document_id").and_then(Value::as_i64));
            document_ids.retain(|id| documents.contains(id));
            ActivityRow {
                id: r.id,
                kind: r.kind.clone(),
                label: request_label(&lang, &r.kind),
                details: request_details(&lang, r, &names, &links),
                outcome: request_outcome(&lang, r),
                time: r.resolved_at.clone().unwrap_or_else(|| r.created_at.clone()),
                status: r.status.clone(),
                fill_set_id,
                document_ids,
                case_id: r.case_id,
            }
        })
        .collect();
    Ok(in_case(rows, case_id, &titles, |row| row.case_id))
}

#[derive(Serialize)]
struct RequestDetail {
    request: Request,
    profile_name: Option<String>,
    /// key -> current value of the target profile
    existing: IndexMap<String, String>,
}

/// The oldest pending request with its payload (needs the vault unlocked); None when nothing waits.
#[tauri::command]
fn next_request(state: State<AppState>) -> CmdResult<Option<RequestDetail>> {
    let vault = state.app.vault();
    let pending = vault.list_requests(Some("pending")).map_err(err)?;
    let Some(request) = pending.into_iter().next() else { return Ok(None) };
    if request.hidden {
        return Err("Vault is locked".into());
    }
    if request.kind == "generate" {
        // retired: documents are generated from fill sets only
        drop(vault);
        state.app.vault().resolve_request(request.id, "cancelled", json!({"outcome": "cancelled"})).map_err(err)?;
        return next_request(state);
    }
    let profile_id = request.payload.get("profile_id").and_then(Value::as_i64);
    let profile_name = profile_id.and_then(|id| vault.get_profile(id).ok()).map(|p| p.name);
    let existing = match profile_id {
        Some(id) if request.kind == PROFILE_INPUT => {
            vault.get_values(id).map_err(err)?.into_iter().map(|(key, (_, value))| (key, value)).collect()
        }
        _ => IndexMap::new(),
    };
    Ok(Some(RequestDetail { request, profile_name, existing }))
}

#[tauri::command]
fn cancel_request(handle: AppHandle, state: State<AppState>, id: i64) -> CmdResult<()> {
    if state.app.vault().get_request(id).map_err(err)?.kind == LINK_SUBMISSION {
        let sid = state.app.submission_of(id)?;
        state.app.discard_submission(&sid)?;
    } else {
        state.app.vault().resolve_request(id, "cancelled", json!({"outcome": "cancelled"})).map_err(err)?;
    }
    tray::refresh(&handle);
    Ok(())
}

/// Saves what the user typed for a profile_input request. Returns problems without saving when there are any.
#[tauri::command]
fn resolve_profile_input(
    handle: AppHandle,
    state: State<AppState>,
    id: i64,
    profile_name: Option<String>,
    values: IndexMap<String, String>,
) -> CmdResult<Vec<Problem>> {
    let app = &state.app;
    let request = app.vault().get_request(id).map_err(err)?;
    let specs = request.payload.get("fields").and_then(Value::as_array).cloned().unwrap_or_default();
    let new_name = profile_name.unwrap_or_default();
    let kind = request.payload.get("new_profile").and_then(|p| p.get("kind")).and_then(Value::as_str).unwrap_or("");
    let role = request.payload.get("role").and_then(Value::as_str).unwrap_or_default();
    let case = request.case_id.map(|case_id| (case_id, role));
    let target = match request.payload.get("profile_id").and_then(Value::as_i64) {
        Some(id) => Target::Existing(id),
        None => Target::New { name: &new_name, kind, case },
    };
    let (profile_id, statuses) = match app.save_profile_values(&specs, &values, target)? {
        ProfileSave::Problems(problems) => return Ok(problems),
        ProfileSave::Saved { profile_id, fields } => (profile_id, fields),
    };
    let mut vault = app.vault();
    vault
        .resolve_request(id, "done", json!({"outcome": "saved", "profile_id": profile_id, "fields": statuses}))
        .map_err(err)?;
    let _ = vault.audit("user", "profile_input", &format!("request={id} profile={profile_id}"));
    drop(vault);
    tray::refresh(&handle);
    let _ = handle.emit("requests-changed", ());
    Ok(Vec::new())
}

/// Picks the file for a `file` request without sharing it yet, so the user can check its personal data first.
#[tauri::command]
async fn pick_request_file(handle: AppHandle, state: State<'_, AppState>, id: i64) -> CmdResult<Option<Value>> {
    let request = state.app.vault().get_request(id).map_err(err)?;
    let kind = request.payload.get("kind").and_then(Value::as_str).unwrap_or_default().to_string();
    let picked = handle
        .dialog()
        .file()
        .set_title("Choose a file for your AI assistant")
        .add_filter(kind.to_uppercase(), &[kind.as_str()])
        .blocking_pick_file();
    let Some(path) = picked.and_then(|p| p.into_path().ok()) else { return Ok(None) };
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
    Ok(Some(json!({"path": path, "name": name})))
}

/// Shares the picked file with the agent: Blankey keeps a copy, and the corrections made for it go along. In a case
/// the file is imported into it, with the description.
#[tauri::command]
fn share_upload(
    handle: AppHandle,
    state: State<AppState>,
    id: i64,
    path: PathBuf,
    description: Option<String>,
) -> CmdResult<Value> {
    let result = state.app.store_upload(id, &path, description.as_deref())?;
    tray::refresh(&handle);
    let _ = handle.emit("requests-changed", ());
    Ok(result)
}

/// The user lets the agent read the library or case file a `file` request names.
#[tauri::command]
fn share_library_request(handle: AppHandle, state: State<AppState>, id: i64) -> CmdResult<Value> {
    let result = state.app.share_source(id)?;
    tray::refresh(&handle);
    let _ = handle.emit("requests-changed", ());
    Ok(result)
}

// -- collection links --------------------------------------------------------------

#[derive(Serialize)]
struct LinkRow {
    #[serde(flatten)]
    link: Link,
    /// open, expired, revoked or full; from the relay when it answers
    state: String,
    submissions: i64,
    /// received here and not handled yet
    pending: usize,
    last_received: Option<String>,
    fields: Vec<String>,
    profile_name: Option<String>,
}

/// The links made on this computer, with the relay's counts when it can be reached.
#[tauri::command]
async fn list_links(state: State<'_, AppState>, relay: RelayState<'_>) -> CmdResult<Vec<LinkRow>> {
    let (links, names, received) = {
        let vault = state.app.vault();
        let names: IndexMap<i64, String> =
            vault.list_profiles().map_err(err)?.into_iter().map(|p| (p.id, p.name)).collect();
        (vault.list_links().map_err(err)?, names, vault.list_submissions(None).map_err(err)?)
    };
    let remote = match relay.signed_in() && !links.is_empty() {
        true => relay.remote_links().await.unwrap_or_default(),
        false => Vec::new(),
    };
    Ok(links
        .into_iter()
        .map(|link| {
            let counted = remote.iter().find(|r| r.id == link.link_id && link.relay_url == relay.url());
            let fields = link.spec["fields"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|f| f.get("label").and_then(Value::as_str).map(str::to_string))
                .collect();
            let mine = received.iter().filter(|r| r.link_id == link.link_id);
            LinkRow {
                state: counted.map_or_else(|| link_state(&link).to_string(), |r| r.state.clone()),
                submissions: counted.map_or(link.received, |r| r.submissions),
                pending: mine.clone().filter(|r| r.status == "pending").count(),
                last_received: mine.map(|r| r.received_at.clone()).max(),
                fields,
                profile_name: link.profile_id.and_then(|id| names.get(&id).cloned()).or(link.new_profile.clone()),
                link,
            }
        })
        .collect())
}

/// With request_id: the user confirmed a link an agent drafted, which gets the URL as the request's result.
#[tauri::command]
async fn create_link(
    handle: AppHandle,
    state: State<'_, AppState>,
    relay: RelayState<'_>,
    draft: LinkDraft,
    request_id: Option<i64>,
) -> CmdResult<Link> {
    let link = relay.create_link(&draft).await?;
    if let Some(id) = request_id {
        let result = json!({"outcome": "created", "link_id": link.link_id, "url": link.url});
        state.app.vault().resolve_request(id, "done", result).map_err(err)?;
        tray::refresh(&handle);
        let _ = handle.emit("requests-changed", ());
    }
    Ok(link)
}

#[tauri::command]
async fn revoke_link(relay: RelayState<'_>, link_id: String) -> CmdResult<()> {
    relay.revoke_link(&link_id).await
}

#[tauri::command]
async fn delete_link(handle: AppHandle, relay: RelayState<'_>, link_id: String) -> CmdResult<()> {
    relay.delete_link(&link_id).await?;
    tray::refresh(&handle);
    let _ = handle.emit("requests-changed", ());
    Ok(())
}

#[derive(Serialize)]
struct SubmissionRow {
    #[serde(flatten)]
    info: SubmissionInfo,
    profile_name: Option<String>,
}

/// Submissions received for a link, newest first; metadata only.
#[tauri::command]
fn list_submissions(state: State<AppState>, link_id: String) -> CmdResult<Vec<SubmissionRow>> {
    let vault = state.app.vault();
    let names: IndexMap<i64, String> =
        vault.list_profiles().map_err(err)?.into_iter().map(|p| (p.id, p.name)).collect();
    Ok(vault
        .list_submissions(Some(&link_id))
        .map_err(err)?
        .into_iter()
        .map(|info| SubmissionRow { profile_name: info.profile_id.and_then(|id| names.get(&id).cloned()), info })
        .collect())
}

/// By request id (a waiting request) or by sid (from the Collection links page).
#[tauri::command]
async fn open_submission(state: State<'_, AppState>, id: Option<i64>, sid: Option<String>) -> CmdResult<Submission> {
    let app = state.app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let sid = match (sid, id) {
            (Some(sid), _) => sid,
            (None, Some(id)) => app.submission_of(id)?,
            (None, None) => return Err("Pass a submission".to_string()),
        };
        app.open_submission(&sid)
    })
    .await
    .map_err(err)?
}

/// Saves a submission into an existing profile (profile_id) or a new one (profile_name), keeping the files at the
/// `keep` indexes. Returns problems without saving when there are any.
#[tauri::command]
async fn resolve_submission(
    handle: AppHandle,
    state: State<'_, AppState>,
    sid: String,
    profile_id: Option<i64>,
    profile_name: Option<String>,
    values: IndexMap<String, String>,
    keep: Vec<usize>,
) -> CmdResult<Vec<Problem>> {
    let app = state.app.clone();
    let problems = tauri::async_runtime::spawn_blocking(move || {
        let name = profile_name.unwrap_or_default();
        let target = match profile_id {
            Some(id) => Target::Existing(id),
            None => Target::New { name: &name, kind: "person", case: None },
        };
        app.resolve_submission(&sid, target, &values, &keep)
    })
    .await
    .map_err(err)??;
    if problems.is_empty() {
        tray::refresh(&handle);
        let _ = handle.emit("requests-changed", ());
    }
    Ok(problems)
}

#[tauri::command]
fn discard_submission(handle: AppHandle, state: State<AppState>, sid: String) -> CmdResult<()> {
    state.app.discard_submission(&sid)?;
    tray::refresh(&handle);
    let _ = handle.emit("requests-changed", ());
    Ok(())
}

/// Opens one submitted file with the default app, from a private temp folder cleared on lock.
#[tauri::command]
async fn open_submission_file(state: State<'_, AppState>, sid: String, index: usize) -> CmdResult<()> {
    let app = state.app.clone();
    let (name, content) =
        tauri::async_runtime::spawn_blocking(move || app.submission_file(&sid, index)).await.map_err(err)??;
    platform::open_document(&name, &content)
}

#[tauri::command]
async fn export_submission_file(
    handle: AppHandle,
    state: State<'_, AppState>,
    sid: String,
    index: usize,
) -> CmdResult<Option<String>> {
    let app = state.app.clone();
    let (name, content) =
        tauri::async_runtime::spawn_blocking(move || app.submission_file(&sid, index)).await.map_err(err)??;
    let target = handle.dialog().file().set_title("Export").set_file_name(&name).blocking_save_file();
    let Some(target) = target.and_then(|p| p.into_path().ok()) else { return Ok(None) };
    std::fs::write(&target, content).map_err(err)?;
    Ok(Some(target.display().to_string()))
}

// -- fill form -------------------------------------------------------------------

#[tauri::command]
async fn fill_open(state: State<'_, AppState>, args: fill::OpenArgs) -> CmdResult<fill::Session> {
    let app = state.app.clone();
    tauri::async_runtime::spawn_blocking(move || fill::open(&app, args)).await.map_err(err)?
}

#[derive(Deserialize)]
struct FillState {
    templates: Vec<String>,
    profiles: crate::vault::Profiles,
    bindings: serde_json::Map<String, Value>,
}

#[tauri::command]
async fn fill_evaluate(state: State<'_, AppState>, args: FillState) -> CmdResult<fill::Evaluation> {
    let app = state.app.clone();
    tauri::async_runtime::spawn_blocking(move || fill::evaluate(&app, &args.templates, &args.profiles, &args.bindings))
        .await
        .map_err(err)?
}

#[tauri::command]
async fn fill_preview(state: State<'_, AppState>, args: FillState) -> CmdResult<IndexMap<String, Preview>> {
    let app = state.app.clone();
    tauri::async_runtime::spawn_blocking(move || fill::previews(&app, &args.templates, &args.profiles, &args.bindings))
        .await
        .map_err(err)?
}

#[tauri::command]
fn fill_profile_entries(state: State<AppState>, profile_id: i64) -> CmdResult<Vec<fill::SourceEntry>> {
    fill::profile_entries(&state.app, profile_id)
}

#[tauri::command]
async fn fill_save(handle: AppHandle, state: State<'_, AppState>, args: fill::SaveArgs) -> CmdResult<fill::Saved> {
    let app = state.app.clone();
    let saved = tauri::async_runtime::spawn_blocking(move || fill::save(&app, args)).await.map_err(err)??;
    tray::refresh(&handle);
    let _ = handle.emit("requests-changed", ());
    Ok(saved)
}

#[tauri::command]
fn fill_close(handle: AppHandle, state: State<AppState>, args: fill::CloseArgs) -> CmdResult<()> {
    fill::close(&state.app, args)?;
    tray::refresh(&handle);
    let _ = handle.emit("requests-changed", ());
    Ok(())
}

// -- relay -------------------------------------------------------------------

type RelayState<'a> = State<'a, std::sync::Arc<crate::relay::Relay>>;
type TelemetryState<'a> = State<'a, std::sync::Arc<crate::telemetry::Telemetry>>;
type ChatState<'a> = State<'a, std::sync::Arc<crate::chat::Chat>>;

#[tauri::command]
fn telemetry_status(telemetry: TelemetryState) -> bool {
    telemetry.enabled()
}

#[tauri::command]
async fn telemetry_set(telemetry: TelemetryState<'_>, enabled: bool) -> CmdResult<()> {
    telemetry.set_enabled(enabled).await
}

type MixpanelState<'a> = State<'a, std::sync::Arc<crate::mixpanel::Mixpanel>>;

/// Whether the beta usage events are on.
#[tauri::command]
fn beta_data_status(mixpanel: MixpanelState) -> bool {
    mixpanel.enabled()
}

/// "Disable BETA data collection" in Settings, inverted.
#[tauri::command]
fn beta_data_set(mixpanel: MixpanelState, enabled: bool) -> CmdResult<()> {
    mixpanel.set_enabled(enabled)
}

/// The page the user opened, for the beta usage events, and the session replay the UI records it in.
#[tauri::command]
fn beta_page_view(mixpanel: MixpanelState, page: String, replay: Option<String>) {
    mixpanel.set_replay(replay.filter(|id| id.len() <= 64));
    if page.len() <= 32 && page.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
        mixpanel.track("Page Viewed", serde_json::json!({ "page": page }));
    }
}

/// What the UI records session replays with; null while nothing is collected.
#[tauri::command]
fn beta_replay_config(mixpanel: MixpanelState) -> Option<serde_json::Value> {
    mixpanel.replay_config()
}

type UpdatesState<'a> = State<'a, std::sync::Arc<super::updates::Updates>>;

#[tauri::command]
fn update_status(updates: UpdatesState) -> super::updates::Info {
    updates.info()
}

#[tauri::command]
async fn update_check(updates: UpdatesState<'_>) -> CmdResult<super::updates::Info> {
    updates.check().await;
    Ok(updates.info())
}

#[tauri::command]
fn update_install(updates: UpdatesState) -> CmdResult<()> {
    updates.install()
}

#[tauri::command]
fn update_auto_set(updates: UpdatesState, enabled: bool) -> CmdResult<()> {
    updates.set_auto(enabled)
}

#[tauri::command]
async fn relay_status(relay: RelayState<'_>) -> CmdResult<crate::relay::Info> {
    Ok(relay.info().await)
}

/// A script error in the window, for the app's log.
#[tauri::command]
fn log_error(message: String) {
    eprintln!("window: {message}");
}

#[tauri::command]
fn catalog(language: String) -> serde_json::Map<String, Value> {
    crate::i18n::catalog(&language)
}

/// The language picked in Settings, kept in config.toml; None follows the account's and the computer's again.
#[tauri::command]
fn language_set(
    handle: AppHandle,
    state: State<AppState>,
    relay: RelayState,
    language: Option<String>,
) -> CmdResult<()> {
    if language.as_deref().is_some_and(|code| !crate::i18n::is_supported(code)) {
        return Err(format!("unknown language {language:?}"));
    }
    let app = &state.app;
    // as it is on disk now, so other settings changed since launch stay
    let mut config = app.config.reload().map_err(err)?;
    config.language = language.clone();
    config.save().map_err(err)?;
    app.set_device_language(language);
    super::online::refresh_language(&handle, app, relay.language().as_deref());
    Ok(())
}

/// The window gained focus: the account's language may have changed on the relay meanwhile.
#[tauri::command]
fn focused(relay: RelayState) {
    let relay = relay.inner().clone();
    tauri::async_runtime::spawn(async move { relay.refresh_profile().await });
}

#[tauri::command]
fn relay_summary(relay: RelayState) -> crate::relay::Summary {
    relay.summary()
}

/// The case's chat thread as stored, and whether a turn is running.
#[tauri::command]
fn case_chat(chat: ChatState, case_id: i64) -> CmdResult<crate::chat::Thread> {
    chat.thread(case_id)
}

/// Starts a turn of the case's chat; its progress arrives as `chat-event`s. `files`: case files sent with the message.
#[tauri::command]
fn send_chat_message(chat: ChatState, case_id: i64, text: String, files: Option<Vec<i64>>) -> CmdResult<String> {
    chat.send(case_id, &text, &files.unwrap_or_default())
}

/// Stops the case's running turn.
#[tauri::command]
async fn stop_chat(chat: ChatState<'_>, case_id: i64) -> CmdResult<()> {
    chat.stop(case_id).await
}

/// The cases whose chat turn is running.
#[tauri::command]
fn chat_running(chat: ChatState) -> Vec<i64> {
    chat.running()
}

#[tauri::command]
fn relay_login(relay: RelayState) {
    relay.login();
}

#[tauri::command]
fn relay_logout(relay: RelayState) {
    relay.logout();
}

/// Asks the relay to email a sign-in code to `email`.
#[tauri::command]
async fn relay_email_start(relay: RelayState<'_>, email: String) -> CmdResult<()> {
    relay.email_start(&email).await
}

/// Signs in with the emailed code; the connection's progress arrives as `relay-status`.
#[tauri::command]
async fn relay_email_verify(relay: RelayState<'_>, email: String, code: String) -> CmdResult<()> {
    let code: String = code.chars().filter(char::is_ascii_digit).collect();
    relay.email_verify(&email, &code).await
}

/// Opens the relay's terms (`page` "terms") or privacy policy ("privacy") in the browser.
#[tauri::command]
async fn relay_open_terms(relay: RelayState<'_>, page: String) -> CmdResult<()> {
    relay.open_terms(&page).await
}

/// The document config set this app holds: whether it is in use, and how many documents it reads with it.
#[tauri::command]
fn doc_configs_status(state: State<AppState>) -> crate::docsets::DocConfigsStatus {
    state.app.doc_configs_status()
}

/// Asks the relay for the current document config set now.
#[tauri::command]
async fn refresh_doc_configs(
    state: State<'_, AppState>,
    relay: RelayState<'_>,
) -> CmdResult<crate::docsets::DocConfigsStatus> {
    relay.refresh_doc_configs().await?;
    Ok(state.app.doc_configs_status())
}

#[tauri::command]
async fn relay_revoke(relay: RelayState<'_>, grant_id: String) -> CmdResult<()> {
    relay.revoke(&grant_id).await
}

/// No url: back to the official relay.
#[tauri::command]
async fn relay_set_url(relay: RelayState<'_>, url: Option<String>) -> CmdResult<()> {
    relay.set_url(url.as_deref()).await
}

#[tauri::command]
async fn relay_open_account(relay: RelayState<'_>) -> CmdResult<()> {
    let url = relay.account_url().await.ok_or("The online server cannot be reached.")?;
    open::that(url).map_err(err)
}

pub fn handlers() -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        status,
        setup,
        unlock,
        unlock_recovery,
        unlock_quick,
        lock,
        touch,
        set_busy,
        copy_text,
        first_use_set,
        list_samples,
        create_sample_case,
        sample_guide_hide,
        connect_claude_desktop,
        list_cases,
        create_case,
        get_case,
        update_case,
        delete_case,
        pick_files,
        import_case_files,
        recognize_files,
        update_case_file,
        case_file_preview,
        document_preview,
        print_window,
        linkable_profiles,
        link_case_profile,
        remove_case_profile,
        list_profiles,
        create_profile,
        make_profile_global,
        update_profile,
        delete_profile,
        profile_fields,
        save_fields,
        list_templates,
        make_template_global,
        template_preview,
        delete_template,
        show_template_folder,
        library_roots,
        add_library_root,
        remove_library_root,
        library_files,
        rescan_library,
        show_library_file,
        open_library_file,
        library_preview,
        pii_review,
        pii_correct,
        list_documents,
        open_documents,
        export_document,
        delete_documents,
        list_collected_files,
        check_document,
        read_case_file,
        save_document_check,
        open_collected_files,
        export_collected_file,
        delete_collected_files,
        add_profile_files,
        list_fill_sets,
        generate_fill_set,
        delete_fill_set,
        list_activity,
        next_request,
        cancel_request,
        resolve_profile_input,
        pick_request_file,
        share_upload,
        share_library_request,
        list_links,
        create_link,
        revoke_link,
        delete_link,
        list_submissions,
        open_submission,
        resolve_submission,
        discard_submission,
        open_submission_file,
        export_submission_file,
        fill_open,
        fill_evaluate,
        fill_preview,
        fill_profile_entries,
        fill_save,
        fill_close,
        relay_status,
        relay_summary,
        case_chat,
        send_chat_message,
        stop_chat,
        chat_running,
        focused,
        catalog,
        language_set,
        log_error,
        relay_login,
        relay_logout,
        relay_email_start,
        relay_email_verify,
        relay_open_terms,
        workspace_switch,
        workspace_create,
        workspace_restore,
        workspace_delete,
        backup_create,
        backup_pick,
        doc_configs_status,
        refresh_doc_configs,
        relay_revoke,
        relay_set_url,
        relay_open_account,
        telemetry_status,
        telemetry_set,
        beta_data_status,
        beta_data_set,
        beta_page_view,
        beta_replay_config,
        update_status,
        update_check,
        update_install,
        update_auto_set,
    ]
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    fn scripts(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .flatten()
            .flat_map(|entry| match entry.path() {
                path if path.is_dir() => scripts(&path),
                path if path.extension().is_some_and(|e| e == "js") => vec![std::fs::read_to_string(path).unwrap()],
                _ => Vec::new(),
            })
            .collect()
    }

    /// The window and the app ship together: a command the window calls that the app lacks is an error on screen.
    #[test]
    fn every_command_the_window_calls_is_registered() {
        let source = include_str!("commands.rs");
        let list = &source[source.find("tauri::generate_handler![").unwrap()..];
        let registered: Vec<&str> = list[..list.find(']').unwrap()]
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .filter(|word| !word.is_empty())
            .collect();
        let called = regex::Regex::new(r#"\b(?:call|invoke)\(\s*"([a-z_]+)""#).unwrap();
        let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/js");
        let mut missing: Vec<String> = scripts(&ui)
            .iter()
            .flat_map(|script| called.captures_iter(script).map(|c| c[1].to_string()).collect::<Vec<_>>())
            .filter(|command| !registered.contains(&command.as_str()))
            .collect();
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "the window calls commands the app does not register: {missing:?}");
    }
}
