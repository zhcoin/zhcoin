use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppInfo {
    pub name: String,
    pub path: PathBuf,
    pub icon_path: Option<PathBuf>,
    pub bundle_id: Option<String>,
    pub display_name: Option<String>,
}

impl AppInfo {
    pub fn label(&self) -> &str {
        self.display_name
            .as_deref()
            .unwrap_or(&self.name)
    }
}

#[derive(Debug)]
pub struct AppLibrary {
    pub apps: Vec<AppInfo>,
}

fn scan_apps_in_dir(dir: &Path) -> Vec<AppInfo> {
    let mut apps = Vec::new();
    if !dir.exists() {
        return apps;
    }

    for entry in WalkDir::new(dir)
        .min_depth(1)
        .max_depth(1)
        .into_iter()
        .filter_map(|e| e.ok())
    {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) == Some("app") {
            if let Some(app) = parse_app_bundle(path) {
                apps.push(app);
            }
        }
    }
    apps
}

fn parse_app_bundle(path: &Path) -> Option<AppInfo> {
    let contents_dir = path.join("Contents");
    let info_plist_path = contents_dir.join("Info.plist");
    if !info_plist_path.exists() {
        return None;
    }

    let file_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Untitled")
        .to_string();

    let mut bundle_id: Option<String> = None;
    let mut display_name: Option<String> = None;
    let mut icon_file: Option<String> = None;

    if let Ok(value) = plist::Value::from_file(&info_plist_path) {
        if let plist::Value::Dictionary(dict) = value {
            if let Some(plist::Value::String(v)) = dict.get("CFBundleIdentifier") {
                bundle_id = Some(v.clone());
            }
            if let Some(plist::Value::String(v)) = dict.get("CFBundleDisplayName") {
                display_name = Some(v.clone());
            }
            if let Some(plist::Value::String(v)) = dict.get("CFBundleName") {
                if display_name.is_none() {
                    display_name = Some(v.clone());
                }
            }
            if let Some(plist::Value::String(v)) = dict.get("CFBundleIconFile") {
                icon_file = Some(v.clone());
            }
        }
    }

    let icon_path = icon_file.and_then(|icon| {
        let resources = contents_dir.join("Resources");
        let mut candidate = resources.join(&icon);
        if !candidate.exists() && !candidate.ends_with(".icns") {
            candidate = resources.join(format!("{}.icns", icon));
        }
        if !candidate.exists() {
            let resources_en = resources.join("en.lproj");
            candidate = resources_en.join(format!("{}.icns", icon));
        }
        if candidate.exists() {
            Some(candidate)
        } else {
            None
        }
    });

    Some(AppInfo {
        name: file_name,
        path: path.to_path_buf(),
        icon_path,
        bundle_id,
        display_name,
    })
}

pub fn scan_system_apps() -> Vec<AppInfo> {
    let mut apps = Vec::new();
    apps.extend(scan_apps_in_dir(Path::new("/Applications")));
    apps.extend(scan_apps_in_dir(Path::new("/System/Applications")));
    apps.extend(scan_apps_in_dir(Path::new(
        "/System/Library/CoreServices/Applications",
    )));

    if let Some(home) = dirs_next_user_home() {
        apps.extend(scan_apps_in_dir(&home.join("Applications")));
    }

    apps.sort_by(|a, b| a.label().cmp(b.label()));
    apps.dedup_by(|a, b| a.path == b.path);
    apps
}

fn dirs_next_user_home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

#[cfg(target_os = "macos")]
pub fn launch_app(path: &Path) -> Result<()> {
    use std::process::Command;
    Command::new("open").arg(path).spawn()?;
    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn launch_app(path: &Path) -> Result<()> {
    use std::process::Command;
    Command::new("xdg-open").arg(path).spawn()?;
    Ok(())
}

impl AppLibrary {
    pub fn new() -> Self {
        Self {
            apps: scan_system_apps(),
        }
    }

    pub fn refresh(&mut self) {
        self.apps = scan_system_apps();
    }

    pub fn search(&self, query: &str) -> Vec<usize> {
        let query = query.to_lowercase();
        self.apps
            .iter()
            .enumerate()
            .filter_map(|(i, app)| {
                if app.label().to_lowercase().contains(&query)
                    || app.name.to_lowercase().contains(&query)
                    || app
                        .bundle_id
                        .as_ref()
                        .map(|id| id.to_lowercase().contains(&query))
                        .unwrap_or(false)
                {
                    Some(i)
                } else {
                    None
                }
            })
            .collect()
    }
}
