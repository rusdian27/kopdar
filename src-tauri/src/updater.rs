// Pembaruan Kopdar dari GitHub Releases milik repositori ini.
// Komunitas penulis asli tetap dinonaktifkan; tipe publiknya dipertahankan agar modul lain kompatibel.

use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use url::Url;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResult {
  pub current_version: String,
  pub latest_version: String,
  pub has_update: bool,
  pub release_notes: String,
  pub pub_date: Option<String>,
  pub download_url: Option<String>,
  pub sha256: Option<String>,
  pub filename: Option<String>,
  pub size: Option<u64>,
  pub release_page_url: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallUpdateRequest {
  pub version: String,
  pub download_url: String,
  pub sha256: Option<String>,
  pub filename: Option<String>,
  /// `false` berarti hanya mengunduh; pemasangan dibuka lewat permintaan kedua.
  #[serde(default = "pasang_bawaan")]
  pub install: bool,
}

fn pasang_bawaan() -> bool {
  true
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallUpdateOutcome {
  pub status: String,
  pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressEvent {
  pub stage: String,
  pub downloaded: u64,
  pub total: Option<u64>,
  pub percent: Option<u8>,
  pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommunityQrInfo {
  pub title: String,
  pub subtitle: String,
  pub qr_data_url: Option<String>,
  pub wechat_qr_data_url: Option<String>,
  pub wechat_id: String,
  pub telegram_url: String,
  pub group_tip: String,
  pub github_url: String,
  pub updated_at: Option<String>,
  pub source: String,
}

/// Repositori tempat APK resmi diterbitkan.
const REPO: &str = "rusdian27/kopdar";

#[derive(Debug, Deserialize)]
struct Rilis {
  tag_name: String,
  #[serde(default)]
  body: Option<String>,
  #[serde(default)]
  published_at: Option<String>,
  html_url: String,
  #[serde(default)]
  assets: Vec<Berkas>,
}

#[derive(Debug, Deserialize)]
struct Berkas {
  name: String,
  size: u64,
  browser_download_url: String,
  #[serde(default)]
  digest: Option<String>,
}

fn angka_versi(v: &str) -> Option<(u32, u32, u32)> {
  let inti = v.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next()?;
  let mut bagian = inti.split('.').map(|x| x.parse::<u32>().ok());
  let hasil = (bagian.next()??, bagian.next().unwrap_or(Some(0))?, bagian.next().unwrap_or(Some(0))?);
  bagian.next().is_none().then_some(hasil)
}

fn unduhan_resmi(url: &str) -> bool {
  url.starts_with(&format!("https://github.com/{REPO}/releases/download/"))
}

fn dari_rilis(kini: &str, r: Rilis) -> UpdateCheckResult {
  let apk = r.assets.into_iter().find(|a| {
    let n = a.name.to_ascii_lowercase();
    n.ends_with(".apk") && !n.contains("debug") && unduhan_resmi(&a.browser_download_url)
  });
  let lebih_baru = matches!((angka_versi(&r.tag_name), angka_versi(kini)), (Some(b), Some(k)) if b > k);
  let ada = lebih_baru && apk.is_some();
  let (download_url, sha256, filename, size) = match apk {
    Some(a) => (
      Some(a.browser_download_url),
      a.digest.and_then(|d| d.strip_prefix("sha256:").map(str::to_string)),
      Some(a.name),
      Some(a.size),
    ),
    None => (None, None, None, None),
  };
  UpdateCheckResult {
    current_version: kini.to_string(),
    latest_version: if ada { r.tag_name.trim_start_matches(['v', 'V']).to_string() } else { kini.to_string() },
    has_update: ada,
    release_notes: r.body.unwrap_or_default(),
    pub_date: r.published_at,
    download_url,
    sha256,
    filename,
    size,
    release_page_url: r.html_url,
  }
}

pub async fn check_for_updates(app: &AppHandle) -> Result<UpdateCheckResult, String> {
  let kini = app.package_info().version.to_string();
  // Klien reqwest bawaan berhenti mendadak di Android karena pemeriksa sertifikat sistemnya
  // belum disiapkan. Pakai pembuat klien bersama yang membawa sertifikatnya sendiri.
  let klien = crate::platform::new_reqwest_client_builder()
    .user_agent(format!("Kopdar/{kini}"))
    .timeout(std::time::Duration::from_secs(20))
    .build()
    .map_err(|e| e.to_string())?;
  let balasan = klien
    .get(format!("https://api.github.com/repos/{REPO}/releases/latest"))
    .header("Accept", "application/vnd.github+json")
    .send()
    .await
    .map_err(|_| "Periksa koneksi internet.".to_string())?;
  // 404 berarti belum ada versi yang diterbitkan.
  if balasan.status().as_u16() == 404 {
    return Ok(dari_rilis(&kini, Rilis {
      tag_name: kini.clone(), body: Some("__belum_ada_rilis_stabil__".to_string()), published_at: None, html_url: String::new(), assets: Vec::new(),
    }));
  }
  if !balasan.status().is_success() {
    return Err(format!("Server pembaruan tidak merespons ({}).", balasan.status().as_u16()));
  }
  let rilis = balasan.json::<Rilis>().await.map_err(|_| "Informasi versi tidak terbaca.".to_string())?;
  Ok(dari_rilis(&kini, rilis))
}

pub async fn download_and_install_update(
  app: &AppHandle,
  req: InstallUpdateRequest,
) -> Result<InstallUpdateOutcome, String> {
  if !unduhan_resmi(&req.download_url) || angka_versi(&req.version).is_none() {
    return Err("Alamat unduhan tidak dikenal.".to_string());
  }
  #[cfg(target_os = "android")]
  {
    let kini = app.package_info().version.to_string();
    let nama = req.filename.unwrap_or_else(|| format!("kopdar-{}.apk", req.version));
    let hasil = crate::platform::mobile::download_and_install_apk(
      app, &req.download_url, req.sha256.as_deref(), &nama, &format!("Kopdar/{kini}"), req.install,
    )
    .await?;
    Ok(InstallUpdateOutcome { status: hasil.status, message: hasil.message })
  }
  #[cfg(not(target_os = "android"))]
  {
    let _ = (app, req.sha256, req.filename, req.install);
    Err("Pembaruan otomatis hanya tersedia di Android.".to_string())
  }
}

pub async fn open_external_url(app: &AppHandle, raw_url: &str) -> Result<(), String> {
  let parsed = Url::parse(raw_url.trim()).map_err(|_| "Alamat tautan tidak valid".to_string())?;
  if parsed.scheme() != "https" && parsed.scheme() != "http" {
    return Err("Hanya tautan HTTP dan HTTPS yang dapat dibuka".to_string());
  }

  #[cfg(desktop)]
  {
    let _ = app;
    crate::platform::open_external_browser(parsed.as_str())
  }

  #[cfg(mobile)]
  {
    crate::platform::mobile::open_external_url(app, parsed.as_str()).await
  }
}

pub async fn fetch_community_qr(force: bool) -> Result<CommunityQrInfo, String> {
  let _ = force;
  Err("Komunitas dinonaktifkan di Kopdar".to_string())
}

#[cfg(test)]
mod tests {
  use super::*;

  fn rilis(tag: &str, nama: &str, url: &str) -> Rilis {
    Rilis {
      tag_name: tag.into(), body: None, published_at: None, html_url: String::new(),
      assets: vec![Berkas { name: nama.into(), size: 9, browser_download_url: url.into(), digest: Some("sha256:ab".into()) }],
    }
  }

  /// Satu klien biasa saja cukup untuk membuat perintahnya menggantung di Android.
  #[test]
  fn tidak_ada_klien_jaringan_biasa() {
    let nama = concat!("reqwest::Client::", "builder()");
    let mut antre = vec![std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/src"))];
    while let Some(p) = antre.pop() {
      if p.is_dir() {
        antre.extend(std::fs::read_dir(&p).unwrap().map(|x| x.unwrap().path()));
      } else if p.extension().is_some_and(|x| x == "rs") && !p.ends_with("platform.rs") {
        assert!(!std::fs::read_to_string(&p).unwrap().contains(nama), "{p:?} memakai klien jaringan biasa");
      }
    }
  }

  #[test]
  fn hanya_versi_lebih_baru_dari_repositori_resmi() {
    let resmi = "https://github.com/rusdian27/kopdar/releases/download/v1.1.0/kopdar.apk";
    let r = dari_rilis("1.0.0", rilis("v1.1.0", "kopdar.apk", resmi));
    assert!(r.has_update && r.latest_version == "1.1.0" && r.sha256.as_deref() == Some("ab"));
    assert!(!dari_rilis("1.1.0", rilis("v1.1.0", "kopdar.apk", resmi)).has_update);
    assert!(!dari_rilis("1.10.0", rilis("v1.9.0", "kopdar.apk", resmi)).has_update);
    assert!(!dari_rilis("1.0.0", rilis("v1.1.0", "kopdar-debug.apk", resmi)).has_update);
    assert!(!dari_rilis("1.0.0", rilis("v1.1.0", "kopdar.apk", "https://example.com/kopdar.apk")).has_update);
    assert_eq!(angka_versi("besok"), None);
  }
}
