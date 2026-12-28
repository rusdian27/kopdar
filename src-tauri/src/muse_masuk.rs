//! Pesan yang masuk dari luar Kopdar: percakapan di aplikasi Muse dan tindak lanjut yang dikirim Muse sendiri.
//!
//! Semua pesan Kopdar, termasuk estafet dan otomasi, memakai percakapan utama Muse yang sama. Setiap kiriman diberi
//! `node_id`, dan tanda itu dicatat di sini supaya isinya tidak diambil lagi sebagai pesan baru. Hasilnya hanya
//! dimasukkan ke chat pribadi akun yang bersangkutan.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::protocol_muse::{history_entry_role, is_muse_subagent_event, muse_field, muse_origin, teks_riwayat};

const BATAS_KIRIMAN: usize = 600;
const BATAS_DIKENAL: usize = 2000;

tokio::task_local! {
  /// Nama grup yang sedang mengirim pesan.
  pub static DARI_GRUP: String;
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Posisi {
  /// Nomor urut terakhir yang sudah diperiksa.
  #[serde(default)]
  pub seq: i64,
  /// Dipakai jika riwayatnya tidak bernomor.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub id: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Catatan {
  /// Pesan yang dikirim Kopdar, beserta nama grupnya jika berasal dari grup.
  #[serde(default)]
  pub kiriman: VecDeque<(String, Option<String>)>,
  /// Id balasan yang sudah diterima langsung oleh Kopdar.
  #[serde(default)]
  pub dikenal: VecDeque<String>,
  #[serde(default)]
  pub posisi: HashMap<String, Posisi>,
}

#[derive(Default)]
struct Isi {
  berkas: Option<PathBuf>,
  data: Catatan,
}

fn isi() -> std::sync::MutexGuard<'static, Isi> {
  static ISI: OnceLock<Mutex<Isi>> = OnceLock::new();
  ISI.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner())
}

fn ubah(f: impl FnOnce(&mut Catatan)) {
  let mut isi = isi();
  f(&mut isi.data);
  if let Some(berkas) = &isi.berkas {
    let sementara = berkas.with_extension("tmp");
    let hasil = serde_json::to_vec(&isi.data)
      .map_err(|e| e.to_string())
      .and_then(|b| std::fs::write(&sementara, b).map_err(|e| e.to_string()))
      .and_then(|()| std::fs::rename(&sementara, berkas).map_err(|e| e.to_string()));
    if let Err(e) = hasil {
      eprintln!("catatan pesan masuk gagal disimpan: {e}");
    }
  }
}

pub fn mulai(folder: &Path) {
  let berkas = folder.join("kopdar-masuk.json");
  let data = std::fs::read(&berkas).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
  *isi() = Isi { berkas: Some(berkas), data };
}

pub fn catatan() -> Catatan {
  isi().data.clone()
}

/// Dipanggil tepat sebelum pesan dikirim ke Muse.
pub fn catat_kiriman(node: &str) {
  let grup = DARI_GRUP.try_with(|g| g.clone()).ok();
  ubah(|c| {
    c.kiriman.push_back((node.to_string(), grup));
    while c.kiriman.len() > BATAS_KIRIMAN {
      c.kiriman.pop_front();
    }
  });
}

/// Dipanggil setelah balasan diterima lengkap.
pub fn catat_balasan(id: &HashSet<String>) {
  if id.is_empty() {
    return;
  }
  ubah(|c| {
    for i in id {
      if !c.dikenal.contains(i) {
        c.dikenal.push_back(i.clone());
      }
    }
    while c.dikenal.len() > BATAS_DIKENAL {
      c.dikenal.pop_front();
    }
  });
}

pub fn simpan_posisi(uuid: &str, posisi: Posisi) {
  ubah(|c| {
    c.posisi.insert(uuid.to_string(), posisi);
  });
}

pub fn hapus_posisi(uuid: &str) {
  if isi().data.posisi.contains_key(uuid) {
    ubah(|c| {
      c.posisi.remove(uuid);
    });
  }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asal {
  /// Percakapan yang dilakukan di aplikasi Muse.
  Muse,
  /// Pesan yang dikirim Muse tanpa ditanya, dengan nama grup jika menyusul tugas grup.
  TindakLanjut(Option<String>),
}

impl Asal {
  /// Tersimpan di `stage_label` dan dibaca oleh tampilan.
  pub fn label(&self) -> String {
    match self {
      Asal::Muse => "masuk:muse".to_string(),
      Asal::TindakLanjut(None) => "masuk:susulan".to_string(),
      Asal::TindakLanjut(Some(g)) => format!("masuk:susulan:{g}"),
    }
  }
}

#[derive(Debug, Clone)]
pub struct Masuk {
  pub id: String,
  pub pengguna: bool,
  pub teks: String,
  pub waktu_ms: Option<u64>,
  pub asal: Asal,
  pub mentah: Value,
}

#[derive(Debug, Default)]
pub struct Hasil {
  pub baru: Vec<Masuk>,
  /// Balasan yang saat diambil sebelumnya belum selesai ditulis.
  pub perbarui: Vec<(String, String)>,
  pub posisi: Posisi,
}

fn rapat(t: &str) -> String {
  t.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn waktu(e: &Value) -> Option<u64> {
  let isi = e.get("payload").unwrap_or(&Value::Null);
  for sumber in [e, isi] {
    for k in ["created_at_ms", "timestamp_ms", "created_at", "createdAt", "timestamp", "ts", "time"] {
      let ms = match sumber.get(k) {
        Some(Value::Number(n)) => n.as_f64().map(|n| if n < 100_000_000_000.0 { n * 1000.0 } else { n } as u64),
        Some(Value::String(s)) => chrono::DateTime::parse_from_rfc3339(s.trim()).ok().map(|t| t.timestamp_millis().max(0) as u64),
        _ => None,
      };
      // di luar 2020 sampai 2100 berarti satuannya lain
      if let Some(ms) = ms.filter(|m| (1_577_836_800_000..4_102_444_800_000).contains(m)) {
        return Some(ms);
      }
    }
  }
  None
}

fn id_pesan(e: &Value) -> Option<&str> {
  muse_field(e, "message_id").or_else(|| muse_field(e, "id")).or_else(|| muse_field(e, "node_id"))
}

fn seq(e: &Value) -> i64 {
  e.get("seq").and_then(Value::as_i64).unwrap_or(0)
}

/// Pilih pesan yang belum ada di Kopdar.
///
/// `tersimpan`: isi pesan di chat pribadi menurut id Muse. `teks_kopdar`: balasan terakhir akun ini di chat pribadi dan
/// semua grup, sebagai pengaman jika id balasannya tidak tercatat.
pub fn pilih(riwayat: &[Value], posisi: Option<&Posisi>, c: &Catatan, tersimpan: &HashMap<String, String>, teks_kopdar: &[String]) -> Hasil {
  let mut urut: Vec<&Value> = riwayat.iter().collect();
  urut.sort_by_key(|e| seq(e));
  let tertinggi = urut.iter().map(|e| seq(e)).max().unwrap_or(0);
  let id_semua: Vec<String> = urut.iter().filter_map(|e| id_pesan(e)).map(ToString::to_string).collect();
  let mut hasil = Hasil { posisi: Posisi { seq: tertinggi, id: if tertinggi > 0 { Vec::new() } else { id_semua } }, ..Default::default() };
  // Pertama kali, atau percakapan Muse dimulai ulang: tandai posisinya saja. Isi lama tidak bisa dipastikan asalnya.
  let Some(posisi) = posisi.filter(|p| p.seq <= tertinggi && (p.seq > 0) == (tertinggi > 0)) else {
    return hasil;
  };
  if urut.is_empty() {
    hasil.posisi = posisi.clone();
    return hasil;
  }
  let kiriman: HashMap<&str, &Option<String>> = c.kiriman.iter().map(|(n, g)| (n.as_str(), g)).collect();
  let dikenal: HashSet<&str> = c.dikenal.iter().map(String::as_str).collect();
  let teks_kopdar: Vec<String> = teks_kopdar.iter().map(|t| rapat(t)).collect();
  let dari_kopdar = |e: &Value| -> Option<Option<String>> {
    [muse_field(e, "node_id"), muse_origin(e), muse_field(e, "message_id"), muse_field(e, "id")]
      .into_iter().flatten().find_map(|n| kiriman.get(n).map(|g| (*g).clone()))
  };
  let sudah_ada = |e: &Value, teks: &str| {
    let t = rapat(teks);
    id_pesan(e).is_some_and(|i| dikenal.contains(i)) || (!t.is_empty() && teks_kopdar.iter().any(|k| k.contains(&t)))
  };
  let batas_id = posisi.id.last().and_then(|l| urut.iter().rposition(|e| id_pesan(e) == Some(l)));

  enum Giliran {
    /// Pemicunya di luar jangkauan riwayat yang diambil.
    TidakJelas,
    Muse,
    /// Dikirim Kopdar. `selesai`: balasannya sudah dikenali, jadi pesan berikutnya adalah tindak lanjut.
    Kopdar { grup: Option<String>, selesai: bool },
  }
  let mut giliran = Giliran::TidakJelas;
  let mut dipakai = HashSet::new();
  for (i, e) in urut.iter().enumerate() {
    let peran = history_entry_role(e);
    let pengguna = peran == "user";
    if (!pengguna && peran != "assistant") || is_muse_subagent_event(e, e.get("payload").unwrap_or(e)) {
      continue;
    }
    let baru = if tertinggi > 0 { seq(e) > posisi.seq } else { batas_id.is_none_or(|b| i > b) && !id_pesan(e).is_some_and(|x| posisi.id.iter().any(|p| p == x)) };
    let teks = teks_riwayat(e).unwrap_or_default();
    if pengguna {
      if let Some(grup) = dari_kopdar(e) {
        giliran = Giliran::Kopdar { grup, selesai: false };
        continue;
      }
      giliran = Giliran::Muse;
    } else if let Some(id) = id_pesan(e) {
      if let Some(lama) = tersimpan.get(id) {
        if teks.chars().count() > lama.chars().count() && teks.starts_with(lama.as_str()) {
          hasil.perbarui.push((id.to_string(), teks));
        }
        continue;
      }
    }
    let asal = if pengguna {
      Asal::Muse
    } else {
      // balasan untuk kiriman Kopdar yang datang setelah pengguna menulis lagi di aplikasi Muse
      if dari_kopdar(e).is_some() || id_pesan(e).is_some_and(|i| dikenal.contains(i)) {
        if let Giliran::Kopdar { selesai, .. } = &mut giliran {
          *selesai = true;
        }
        continue;
      }
      match &mut giliran {
        Giliran::Muse => Asal::Muse,
        Giliran::TidakJelas if sudah_ada(e, &teks) => continue,
        Giliran::TidakJelas => Asal::TindakLanjut(None),
        Giliran::Kopdar { selesai, .. } if sudah_ada(e, &teks) => {
          *selesai = true;
          continue;
        }
        Giliran::Kopdar { selesai: false, .. } => continue,
        Giliran::Kopdar { grup, .. } => Asal::TindakLanjut(grup.clone()),
      }
    };
    let Some(id) = id_pesan(e) else { continue };
    if baru && dipakai.insert(id.to_string()) && !tersimpan.contains_key(id) {
      hasil.baru.push(Masuk { id: id.to_string(), pengguna, teks, waktu_ms: waktu(e), asal, mentah: (*e).clone() });
    }
  }
  hasil
}

#[cfg(test)]
mod tests {
  use super::*;
  use serde_json::json;

  fn u(seq: i64, node: &str, teks: &str) -> Value {
    json!({ "seq": seq, "role": "user", "node_id": node, "message_id": format!("m{seq}"), "display_text": teks })
  }
  fn a(seq: i64, teks: &str) -> Value {
    json!({ "seq": seq, "role": "assistant", "message_id": format!("m{seq}"), "display_text": teks, "created_at": "2026-12-28T12:00:00Z" })
  }
  fn catatan() -> Catatan {
    Catatan {
      kiriman: [("k-grup".to_string(), Some("Tim Riset".to_string())), ("k-dm".to_string(), None)].into(),
      dikenal: ["m2".to_string(), "m4".to_string()].into(),
      posisi: HashMap::new(),
    }
  }
  fn jalan(r: &[Value], dari: i64) -> Vec<(String, bool, Asal)> {
    pilih(r, Some(&Posisi { seq: dari, id: vec![] }), &catatan(), &HashMap::new(), &["Balasan **panjang** estafet".to_string()])
      .baru.into_iter().map(|m| (m.teks, m.pengguna, m.asal)).collect()
  }

  #[test]
  fn estafet_dan_chat_kopdar_tidak_diambil_lagi() {
    let r = [u(1, "k-grup", "instruksi estafet"), a(2, "hasil estafet"), u(3, "k-dm", "hai"), a(4, "halo")];
    assert!(jalan(&r, 0).is_empty());
    // posisi awal belum ada: hanya ditandai
    let h = pilih(&r, None, &catatan(), &HashMap::new(), &[]);
    assert!(h.baru.is_empty());
    assert_eq!(h.posisi.seq, 4);
  }

  #[test]
  fn percakapan_di_muse_dan_tindak_lanjut_diambil() {
    let r = [
      u(1, "k-grup", "instruksi estafet"), a(2, "hasil estafet"), a(3, "Tambahan data sudah ketemu."),
      u(5, "dari-muse", "cek cuaca"), a(6, "Cerah."), a(7, "Sore nanti hujan."),
    ];
    let hasil = jalan(&r, 1);
    assert_eq!(hasil, vec![
      ("Tambahan data sudah ketemu.".into(), false, Asal::TindakLanjut(Some("Tim Riset".into()))),
      ("cek cuaca".into(), true, Asal::Muse),
      ("Cerah.".into(), false, Asal::Muse),
      ("Sore nanti hujan.".into(), false, Asal::Muse),
    ]);
    // sudah diperiksa sampai 6: hanya yang terbaru, walau yang lama dihapus di Kopdar
    assert_eq!(jalan(&r, 6).len(), 1);
    assert!(jalan(&r, 7).is_empty());
    let m = pilih(&r, Some(&Posisi { seq: 5, id: vec![] }), &catatan(), &HashMap::new(), &[]);
    assert_eq!(m.baru[0].waktu_ms, Some(1_798_459_200_000));
  }

  #[test]
  fn balasan_grup_yang_meragukan_dilewati() {
    // Kopdar terputus sebelum menerima balasan estafet: tidak boleh muncul di chat pribadi
    let r = [u(8, "k-grup", "instruksi"), a(9, "balasan yang belum diterima"), a(10, "lanjutannya")];
    assert!(jalan(&r, 1).is_empty());
    // id berbeda dengan yang diterima langsung, isinya sama
    let r = [u(8, "k-grup", "instruksi"), a(9, "Balasan panjang"), a(10, "Kabar baru.")];
    assert_eq!(jalan(&r, 1), vec![("Kabar baru.".into(), false, Asal::TindakLanjut(Some("Tim Riset".into())))]);
    // pengguna menulis di Muse saat estafet masih berjalan
    let mut milik_grup = a(10, "hasil estafet terlambat");
    milik_grup["payload"] = json!({ "chat_context": { "device_id": "k-grup" } });
    let r = [u(8, "k-grup", "instruksi"), u(9, "dari-muse", "hai"), milik_grup, a(11, "hai juga")];
    assert_eq!(jalan(&r, 1).iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["hai", "hai juga"]);
  }

  #[test]
  fn balasan_yang_belum_selesai_diperbarui() {
    let r = [u(5, "x", "cerita"), a(6, "Pada suatu hari, ada kancil.")];
    let ada = HashMap::from([("m5".to_string(), "cerita".to_string()), ("m6".to_string(), "Pada suatu".to_string())]);
    let h = pilih(&r, Some(&Posisi { seq: 6, id: vec![] }), &catatan(), &ada, &[]);
    assert!(h.baru.is_empty());
    assert_eq!(h.perbarui, vec![("m6".to_string(), "Pada suatu hari, ada kancil.".to_string())]);
  }

  #[test]
  fn riwayat_tanpa_nomor_memakai_id() {
    let tanpa = |v: Value| { let mut v = v; v.as_object_mut().unwrap().remove("seq"); v };
    let r: Vec<Value> = [u(5, "x", "satu"), a(6, "dua"), u(7, "y", "tiga")].into_iter().map(tanpa).collect();
    let awal = pilih(&r[..2], None, &catatan(), &HashMap::new(), &[]).posisi;
    let h = pilih(&r, Some(&awal), &catatan(), &HashMap::new(), &[]);
    assert_eq!(h.baru.iter().map(|m| m.teks.as_str()).collect::<Vec<_>>(), ["tiga"]);
    // percakapan dimulai ulang di Muse
    assert!(pilih(&[a(2, "baru")], Some(&Posisi { seq: 90, id: vec![] }), &catatan(), &HashMap::new(), &[]).baru.is_empty());
  }
}
