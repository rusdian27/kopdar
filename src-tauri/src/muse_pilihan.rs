//! Pilihan jawaban dari Muse.
//!
//! Muse menulis `[[hatch_widget:widget-<id>]]` di teks balasan, sedangkan isinya ada di data lain pada giliran yang sama.
//! Bentuk data itu tidak didokumentasikan, jadi pencarian dimulai dari bagian yang memuat id widget lalu melebar
//! ke bagian luarnya sampai daftar pilihan ditemukan. Hasilnya disimpan di teks sebagai `[[pilihan:["A","B"]]]`.

use serde_json::Value;

const AWAL_WIDGET: &str = "[[hatch_widget:";
const AWAL_PILIHAN: &str = "[[pilihan:";
const KUNCI_DAFTAR: [&str; 9] =
  ["options", "choices", "suggestions", "quick_replies", "quickreplies", "replies", "buttons", "chips", "answers"];
const KUNCI_TEKS: [&str; 7] = ["label", "title", "text", "display_text", "name", "prompt", "value"];
const JENIS_TOMBOL: [&str; 5] = ["button", "option", "choice", "chip", "suggestion"];
const MAKS_DALAM: u8 = 24;

pub fn ada_pilihan(teks: &str) -> bool {
  teks.contains(AWAL_WIDGET) || teks.contains(AWAL_PILIHAN)
}

/// Ganti setiap kode widget dengan daftar pilihannya. Kode yang isinya tidak ditemukan dibiarkan apa adanya.
pub fn isi_pilihan(teks: &str, sumber: &[Value]) -> String {
  let mut hasil = String::with_capacity(teks.len());
  let mut sisa = teks;
  while let Some(i) = sisa.find(AWAL_WIDGET) {
    let isi = &sisa[i + AWAL_WIDGET.len()..];
    let Some(n) = isi.find("]]") else { break };
    let id = isi[..n].trim();
    hasil.push_str(&sisa[..i]);
    match cari(id.strip_prefix("widget-").unwrap_or(id), sumber) {
      Some(p) => hasil.push_str(&format!("{AWAL_PILIHAN}{}]]", serde_json::to_string(&p).unwrap_or_default())),
      None => hasil.push_str(&sisa[i..i + AWAL_WIDGET.len() + n + 2]),
    }
    sisa = &isi[n + 2..];
  }
  hasil.push_str(sisa);
  hasil
}

/// Teks tanpa kode, untuk notifikasi dan riwayat yang dikirim ke anggota lain.
pub fn polos(teks: &str) -> String {
  let mut hasil = String::with_capacity(teks.len());
  let mut sisa = teks;
  loop {
    let widget = sisa.find(AWAL_WIDGET).map(|i| (i, false));
    let pilihan = sisa.find(AWAL_PILIHAN).map(|i| (i, true));
    let Some((i, daftar)) = widget.into_iter().chain(pilihan).min() else { break };
    let isi = &sisa[i + if daftar { AWAL_PILIHAN.len() } else { AWAL_WIDGET.len() }..];
    let Some(n) = isi.find(if daftar { "]]]" } else { "]]" }) else { break };
    hasil.push_str(&sisa[..i]);
    if daftar {
      let l: Vec<String> = serde_json::from_str(&isi[..=n]).unwrap_or_default();
      hasil.push_str(&l.iter().map(|p| format!("- {p}")).collect::<Vec<_>>().join("\n"));
    }
    sisa = &isi[n + if daftar { 3 } else { 2 }..];
  }
  hasil.push_str(sisa);
  crate::muse_browser::polos(&hasil)
}

fn cari(id: &str, sumber: &[Value]) -> Option<Vec<String>> {
  if id.len() < 6 {
    return None;
  }
  let mut ketemu = false;
  for v in sumber {
    if let Some(h) = telusuri(v, id, 0) {
      ketemu = true;
      if h.is_some() {
        return h;
      }
    }
  }
  // isi widget kadang ada di kejadian lain pada giliran yang sama, tanpa menyebut id-nya
  if ketemu { sumber.iter().find_map(|v| satu_daftar(v)) } else { None }
}

fn urai(s: &str) -> Option<Value> {
  let t = s.trim();
  (t.len() < 200_000 && (t.starts_with('{') || t.starts_with('['))).then(|| serde_json::from_str(t).ok()).flatten()
}

/// `None` jika id tidak ada di bagian ini. `Some(None)` jika id ada tetapi pilihannya belum ditemukan.
fn telusuri(v: &Value, id: &str, dalam: u8) -> Option<Option<Vec<String>>> {
  if dalam > MAKS_DALAM {
    return None;
  }
  let mut ada = false;
  match v {
    Value::String(s) => {
      if !s.contains(id) {
        return None;
      }
      return Some(urai(s).and_then(|v| telusuri(&v, id, dalam + 1)).flatten());
    }
    Value::Array(l) => {
      for x in l {
        if let Some(h) = telusuri(x, id, dalam + 1) {
          if h.is_some() {
            return Some(h);
          }
          ada = true;
        }
      }
    }
    Value::Object(m) => {
      for (k, x) in m {
        if k.contains(id) {
          ada = true;
          if let Some(p) = satu_daftar(x) {
            return Some(Some(p));
          }
        }
        if let Some(h) = telusuri(x, id, dalam + 1) {
          if h.is_some() {
            return Some(h);
          }
          ada = true;
        }
      }
    }
    _ => {}
  }
  ada.then(|| satu_daftar(v))
}

/// Daftar pilihan di dalam bagian ini. Lebih dari satu daftar berarti formulir, yang tidak bisa dijawab dengan satu ketukan.
fn satu_daftar(v: &Value) -> Option<Vec<String>> {
  let (mut daftar, mut tombol, mut html) = (Vec::new(), Vec::new(), Vec::new());
  kumpulkan(v, 0, &mut daftar, &mut tombol, &mut html);
  for l in [&mut tombol, &mut html] {
    let l = rapikan(std::mem::take(l));
    if daftar.is_empty() && !l.is_empty() {
      daftar.push(l);
    }
  }
  (daftar.len() == 1).then(|| daftar.remove(0))
}

fn rapikan(l: Vec<String>) -> Vec<String> {
  let mut hasil: Vec<String> = Vec::new();
  for s in l {
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ").replace("]]", "] ]");
    if !s.is_empty() && s.chars().count() <= 200 && !hasil.contains(&s) {
      hasil.push(s);
    }
  }
  if hasil.len() > 12 { Vec::new() } else { hasil }
}

fn teks_pilihan(v: &Value) -> Option<String> {
  match v {
    Value::String(s) => Some(s.clone()),
    Value::Object(m) => KUNCI_TEKS.iter().find_map(|k| m.get(*k).and_then(Value::as_str)).map(str::to_string),
    _ => None,
  }
}

fn kumpulkan(v: &Value, dalam: u8, daftar: &mut Vec<Vec<String>>, tombol: &mut Vec<String>, html: &mut Vec<String>) {
  if dalam > MAKS_DALAM {
    return;
  }
  match v {
    Value::String(s) => {
      if let Some(v) = urai(s) {
        kumpulkan(&v, dalam + 1, daftar, tombol, html);
      } else if s.contains("<button") {
        html.extend(tombol_html(s));
      }
    }
    Value::Array(l) => l.iter().for_each(|x| kumpulkan(x, dalam + 1, daftar, tombol, html)),
    Value::Object(m) => {
      let jenis = ["type", "kind", "component"].iter().find_map(|k| m.get(*k)?.as_str()).unwrap_or("").to_ascii_lowercase();
      if JENIS_TOMBOL.iter().any(|j| jenis.contains(j)) {
        tombol.extend(teks_pilihan(v));
      }
      for (k, x) in m {
        let urut = x.as_str().and_then(urai);
        let l = urut.as_ref().unwrap_or(x).as_array();
        if let Some(l) = l.filter(|_| KUNCI_DAFTAR.contains(&k.to_ascii_lowercase().as_str())) {
          let l = rapikan(l.iter().filter_map(teks_pilihan).collect());
          if !l.is_empty() {
            if !daftar.contains(&l) {
              daftar.push(l);
            }
            continue;
          }
        }
        kumpulkan(x, dalam + 1, daftar, tombol, html);
      }
    }
    _ => {}
  }
}

fn tombol_html(s: &str) -> Vec<String> {
  s.split("<button")
    .skip(1)
    .filter_map(|b| {
      let isi = b.split_once('>')?.1.split_once("</button")?.0;
      let (mut t, mut tag) = (String::new(), false);
      for c in isi.chars() {
        match c {
          '<' => tag = true,
          '>' => { tag = false; t.push(' '); }
          _ if !tag => t.push(c),
          _ => {}
        }
      }
      Some(t.replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'").replace("&lt;", "<").replace("&gt;", ">"))
    })
    .collect()
}

/// Susunan data dengan teks dipotong, untuk mencari tahu bentuk widget yang belum dikenal.
pub fn bentuk(v: &Value) -> Value {
  match v {
    Value::String(s) => match urai(s) {
      Some(v) => bentuk(&v),
      None if s.chars().count() > 80 => Value::String(s.chars().take(80).collect::<String>() + "…"),
      None => v.clone(),
    },
    Value::Array(l) => Value::Array(l.iter().take(12).map(bentuk).collect()),
    Value::Object(m) => Value::Object(
      m.iter()
        .filter(|(k, _)| !["token", "grant", "cookie", "auth", "secret"].iter().any(|r| k.to_ascii_lowercase().contains(r)))
        .map(|(k, x)| (k.clone(), bentuk(x)))
        .collect(),
    ),
    _ => v.clone(),
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  use serde_json::json;

  const ID: &str = "f3a21383-3267-450f-96cb-75419d84624d";

  #[test]
  fn pilihan_ditemukan_dalam_berbagai_bentuk() {
    let teks = format!("Yang mana?\n\n[[hatch_widget:widget-{ID}]]");
    let mau = "Yang mana?\n\n[[pilihan:[\"Gambar tadi\",\"Latihan tadi\"]]]";
    let w = format!("widget-{ID}");
    let sebut = json!({ "event": "message.assistant", "payload": { "display_text": teks } });
    for data in [
      json!({ "widgets": [{ "id": w, "spec": { "options": ["Gambar tadi", "Latihan tadi"] } }] }),
      json!({ "widgets": { &w: { "choices": [{ "label": "Gambar tadi" }, { "label": "Latihan tadi" }] } } }),
      json!({ "tool_call": { "arguments": "{\"question\":\"Yang mana?\",\"options\":[\"Gambar tadi\",\"Latihan tadi\"]}", "result": { "widget_id": w } } }),
      json!({ "resources": [{ "uri": w, "metadata": "{\"children\":[{\"type\":\"Button\",\"text\":\"Gambar tadi\"},{\"type\":\"Button\",\"text\":\"Latihan tadi\"}]}" }] }),
      json!({ "resources": [{ "id": w, "html": "<div><button class=a>Gambar <b>tadi</b></button><button>Latihan tadi</button></div>" }] }),
      json!({ "event": "tool.result", "payload": { "options": ["Gambar tadi", "Latihan tadi"] } }),
    ] {
      assert_eq!(isi_pilihan(&teks, &[sebut.clone(), data.clone()]), mau, "{data}");
    }
  }

  #[test]
  fn formulir_dan_widget_asing_tidak_ditebak() {
    let teks = format!("Isi ini [[hatch_widget:widget-{ID}]]");
    let formulir = json!({ "id": ID, "questions": [{ "options": ["a", "b"] }, { "options": ["c", "d"] }] });
    assert_eq!(isi_pilihan(&teks, &[formulir]), teks);
    assert_eq!(isi_pilihan(&teks, &[json!({ "id": "lain-lain", "options": ["a"] })]), teks);
    assert_eq!(isi_pilihan("tanpa widget [[a]]", &[]), "tanpa widget [[a]]");
  }

  #[test]
  fn teks_polos_tanpa_kode() {
    assert_eq!(polos("Pilih:\n[[pilihan:[\"A\",\"B [1]\"]]]"), "Pilih:\n- A\n- B [1]");
    assert_eq!(polos(&format!("Pilih\n[[hatch_widget:widget-{ID}]]")), "Pilih");
    assert!(ada_pilihan("[[pilihan:[\"A\"]]]") && !ada_pilihan("biasa"));
  }
}
