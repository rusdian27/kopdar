//! Kartu browser Muse: judul pekerjaan dan tangkapan layar terakhir.
//!
//! Bentuk datanya tidak didokumentasikan. Yang dibaca hanya bagian yang nama alat atau jenisnya menyebut "browser",
//! supaya tulisan "browser" di isi percakapan tidak ikut dianggap kartu.

use serde_json::Value;

const AWAL: &str = "[[browser:";
const KUNCI_JENIS: [&str; 9] =
  ["name", "tool", "tool_name", "toolName", "type", "kind", "component", "namespace", "agent_type"];
const KUNCI_JUDUL: [&str; 8] =
  ["title", "display_title", "task_title", "heading", "status_subtitle", "subtitle", "task", "summary"];
const KUNCI_GAMBAR: [&str; 6] = ["screenshot", "thumbnail", "preview", "snapshot", "frame", "image"];
const KUNCI_ALAMAT: [&str; 11] =
  ["url", "uri", "src", "href", "data_url", "path", "file_path", "data", "base64", "data_base64", "original"];
const MAKS_DALAM: u8 = 24;

/// Nama lampiran untuk tangkapan layar, dipakai tampilan untuk menaruhnya di dalam kartu.
pub const NAMA_GAMBAR: &str = "Browser";

#[derive(Debug, Default, PartialEq)]
pub struct Kartu {
  pub judul: Option<String>,
  pub gambar: Option<String>,
  peringkat: Option<usize>,
}

pub fn baca(sumber: &[Value]) -> Option<Kartu> {
  let mut k = Kartu::default();
  let mut ada = false;
  for v in sumber {
    telusuri(v, false, 0, &mut k, &mut ada);
  }
  (ada && (k.judul.is_some() || k.gambar.is_some())).then_some(k)
}

/// Kode ditaruh di awal, karena baris terakhir dipakai estafet untuk membaca giliran berikutnya.
pub fn tandai(teks: &str, judul: Option<&str>) -> String {
  let judul = judul.unwrap_or_default().replace("]]", "] ]");
  format!("{AWAL}{}]]\n\n{}", serde_json::to_string(&judul).unwrap_or_default(), teks.trim())
}

/// Teks tanpa kode kartu.
pub fn polos(teks: &str) -> String {
  let mut hasil = teks.to_string();
  while let Some(i) = hasil.find(AWAL) {
    let Some(n) = hasil[i..].find("]]") else { break };
    hasil.replace_range(i..i + n + 2, "");
  }
  hasil.trim().to_string()
}

fn telusuri(v: &Value, dalam_browser: bool, dalam: u8, k: &mut Kartu, ada: &mut bool) {
  if dalam > MAKS_DALAM {
    return;
  }
  match v {
    Value::String(s) if s.trim_start().starts_with(['{', '[']) && s.len() < 3_000_000 => {
      if let Ok(v) = serde_json::from_str::<Value>(s) {
        telusuri(&v, dalam_browser, dalam + 1, k, ada);
      }
    }
    Value::Array(l) => l.iter().for_each(|x| telusuri(x, dalam_browser, dalam + 1, k, ada)),
    Value::Object(m) => {
      let browser = dalam_browser
        || KUNCI_JENIS.iter().filter_map(|j| m.get(*j)?.as_str()).any(|s| s.len() <= 60 && s.to_ascii_lowercase().contains("browser"));
      if browser {
        *ada = true;
        let judul = KUNCI_JUDUL.iter().enumerate().find_map(|(i, j)| {
          let s = m.get(*j)?.as_str()?.trim();
          let layak = !s.is_empty() && s.chars().count() <= 120 && !s.starts_with(['{', '[']) && !s.eq_ignore_ascii_case("browser");
          layak.then(|| (i, s.to_string()))
        });
        if let Some((i, s)) = judul.filter(|(i, _)| k.peringkat.is_none_or(|p| *i <= p)) {
          k.peringkat = Some(i);
          k.judul = Some(s);
        }
        for (nama, x) in m {
          let nama = nama.to_ascii_lowercase();
          if KUNCI_GAMBAR.iter().any(|g| nama.contains(g)) {
            if let Some(g) = gambar(x, 0) {
              k.gambar = Some(g);
            }
          }
        }
        if m.get("mime_type").or_else(|| m.get("media_type")).and_then(Value::as_str).is_some_and(|t| t.starts_with("image")) {
          if let Some(g) = gambar(v, 0) {
            k.gambar = Some(g);
          }
        }
      }
      m.values().for_each(|x| telusuri(x, browser, dalam + 1, k, ada));
    }
    _ => {}
  }
}

fn gambar(v: &Value, dalam: u8) -> Option<String> {
  match v {
    Value::String(s) => {
      let s = s.trim();
      let low: String = s.chars().take(400).collect::<String>().to_ascii_lowercase();
      let ujung = low.split(['?', '#']).next().unwrap_or("");
      if low.starts_with("data:image/") || low.starts_with("https://") || low.starts_with("sandbox://") {
        Some(s.to_string())
      } else if [".png", ".jpg", ".jpeg", ".webp"].iter().any(|e| ujung.ends_with(e)) && !s.contains(char::is_whitespace) {
        Some(s.to_string())
      } else if s.len() > 800 && ["iVBOR", "/9j/", "UklGR"].iter().any(|a| s.starts_with(a)) {
        let jenis = if s.starts_with("iVBOR") { "png" } else if s.starts_with('/') { "jpeg" } else { "webp" };
        Some(format!("data:image/{jenis};base64,{s}"))
      } else {
        None
      }
    }
    Value::Array(l) if dalam < 4 => l.iter().rev().find_map(|x| gambar(x, dalam + 1)),
    Value::Object(m) if dalam < 4 => KUNCI_ALAMAT
      .iter()
      .find_map(|k| gambar(m.get(*k)?, dalam + 1))
      .or_else(|| ["variants", "media", "source"].iter().find_map(|k| gambar(m.get(*k)?, dalam + 1))),
    _ => None,
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use serde_json::json;

  #[test]
  fn kartu_dibaca_dari_berbagai_bentuk() {
    for (data, gambar) in [
      (json!({ "event": "tool.updated", "payload": { "tool_name": "browser", "title": "Open YouTube", "screenshot": { "url": "https://x.metaaivm.com/a" } } }), "https://x.metaaivm.com/a"),
      (json!({ "transcript": "{\"content\":[{\"type\":\"tool_call\",\"name\":\"browser_task\",\"arguments\":{\"title\":\"Open YouTube\"},\"result\":{\"screenshots\":[\"workspace/a.png\",\"workspace/b.png\"]}}]}" }), "workspace/b.png"),
      (json!({ "payload": { "kind": "browser_session", "title": "Open YouTube", "resources": [{ "mime_type": "image/webp", "uri": "sandbox://workspace/s" }] } }), "sandbox://workspace/s"),
    ] {
      let k = baca(&[data]).unwrap();
      assert_eq!((k.judul.as_deref(), k.gambar.as_deref()), (Some("Open YouTube"), Some(gambar)));
    }
    let maju = [json!({ "name": "browser", "title": "Open YouTube" }), json!({ "name": "browser", "title": "Search songs" })];
    assert_eq!(baca(&maju).unwrap().judul.as_deref(), Some("Search songs"));
  }

  #[test]
  fn percakapan_tentang_browser_bukan_kartu() {
    let pesan = json!({ "event": "message.assistant", "payload": { "title": "x", "content": "YouTube terbuka di browserku", "image": "https://a/b.png" } });
    assert_eq!(baca(&[pesan]), None);
    assert_eq!(baca(&[json!({ "tool_name": "browser", "id": "1" })]), None);
  }

  #[test]
  fn kode_kartu_hilang_dari_teks_polos() {
    let t = tandai("Sudah terbuka.", Some("Buka \"A\""));
    assert_eq!(t, "[[browser:\"Buka \\\"A\\\"\"]]\n\nSudah terbuka.");
    assert_eq!(polos(&t), "Sudah terbuka.");
  }
}
