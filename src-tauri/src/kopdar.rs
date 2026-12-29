//! Fitur khusus Kopdar: otomasi terjadwal, nada notifikasi, galeri, dan pencarian seluruh riwayat.
//! Data disimpan terpisah di `kopdar.json` supaya basis data akun tidak ikut berubah.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use base64::Engine as _;
use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, TimeZone};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, State};

use crate::session_manager::{ManagerSnapshot, SessionManager};
use crate::storage::{now_ms, GroupChatMessage, GroupMediaAttachment, GroupReplyStatus};

/// Batas kirim susulan setelah jadwal terlewat.
const SUSULAN: TimeDelta = TimeDelta::hours(2);
/// Kelonggaran untuk jadwal tanpa susulan, misalnya saat balasan sebelumnya belum selesai.
const LONGGAR: TimeDelta = TimeDelta::minutes(10);
const NADA: &[&str] = &["Bell", "Wood", "Door", "Horn", "Swipe", "Ball", "ponsel", "kustom"];

fn benar() -> bool {
  true
}

fn nada_bawaan() -> String {
  "Bell".to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Tujuan {
  Direct,
  Group,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hasil {
  Menunggu,
  Terkirim,
  Gagal,
  Terlewat,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
  pub hasil: Hasil,
  pub waktu_ms: u64,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub alasan: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Jadwal {
  #[serde(default)]
  pub id: String,
  pub prompt: String,
  /// "HH:MM" menurut jam ponsel.
  pub jam: String,
  /// 0 = Senin sampai 6 = Minggu.
  pub hari: Vec<u8>,
  pub jenis: Tujuan,
  pub tujuan: String,
  #[serde(default = "benar")]
  pub susul: bool,
  #[serde(default = "benar")]
  pub aktif: bool,
  /// Jadwal sebelum waktu ini tidak dianggap terlewat.
  #[serde(default)]
  pub mulai_ms: u64,
  /// Jadwal terakhir yang sudah diproses, "YYYY-MM-DD HH:MM".
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub terakhir: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub status: Option<Status>,
  /// Id pesan yang dikirim otomatis, untuk tanda "Otomatis" di chat.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub pesan: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Simpanan {
  #[serde(default = "nada_bawaan")]
  pub nada: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub nada_nama: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub nada_berkas: Option<String>,
  #[serde(default = "benar")]
  pub status_akun: bool,
  #[serde(default)]
  pub latar: bool,
  #[serde(default)]
  pub otomasi: Vec<Jadwal>,
  /// Berdasarkan UUID akun.
  #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
  pub penanda: BTreeMap<String, Penanda>,
}

/// Tanda pengenal akun Muse yang tidak ikut berubah saat namanya diganti, untuk mengenali akun yang masuk dua kali.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Penanda {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub email: Option<String>,
  /// Id komputer awan milik akun di Muse.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub vm: Option<String>,
  /// Waktu kuota mingguan diatur ulang, dalam detik.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reset: Option<u64>,
  #[serde(default)]
  pub dicek: bool,
}

impl Penanda {
  /// Email menentukan jika keduanya diketahui.
  pub fn sama(&self, lain: &Penanda) -> bool {
    match (&self.email, &lain.email) {
      (Some(a), Some(b)) => a == b,
      _ => (self.vm.is_some() && self.vm == lain.vm) || (self.reset.is_some() && self.reset == lain.reset),
    }
  }
}

impl Default for Simpanan {
  fn default() -> Self {
    Self {
      nada: nada_bawaan(), nada_nama: None, nada_berkas: None, status_akun: true, latar: false,
      otomasi: Vec::new(), penanda: BTreeMap::new(),
    }
  }
}

struct Isi {
  berkas: Option<PathBuf>,
  data: Simpanan,
}

static ISI: OnceLock<Mutex<Isi>> = OnceLock::new();
static TERLIHAT: AtomicBool = AtomicBool::new(false);
/// Bawaan `true`: layanan latar bisa mengirim notifikasi sebelum tampilan sempat mengatur bahasa.
static INDONESIA: AtomicBool = AtomicBool::new(true);

fn isi() -> std::sync::MutexGuard<'static, Isi> {
  ISI
    .get_or_init(|| Mutex::new(Isi { berkas: None, data: Simpanan::default() }))
    .lock()
    .unwrap_or_else(|e| e.into_inner())
}

fn tulis(path: &Path, data: &Simpanan) -> Result<(), String> {
  let gagal = |e: std::io::Error| format!("Pengaturan gagal disimpan: {e}");
  let sementara = path.with_extension("json.tmp");
  std::fs::write(&sementara, serde_json::to_vec_pretty(data).map_err(|e| e.to_string())?).map_err(gagal)?;
  std::fs::rename(&sementara, path).map_err(gagal)
}

/// Ubah simpanan lalu tulis ke berkas. Jika gagal ditulis, nilai lama dipakai kembali.
fn ubah<T>(f: impl FnOnce(&mut Simpanan) -> Result<T, String>) -> Result<T, String> {
  let mut isi = isi();
  let lama = isi.data.clone();
  let hasil = f(&mut isi.data).and_then(|nilai| match &isi.berkas {
    Some(path) => tulis(path, &isi.data).map(|()| nilai),
    None => Ok(nilai),
  });
  if hasil.is_err() {
    isi.data = lama;
  }
  hasil
}

pub fn simpanan() -> Simpanan {
  isi().data.clone()
}

pub fn atur_bahasa(indonesia: bool) {
  INDONESIA.store(indonesia, Ordering::Relaxed);
}

pub fn bahasa_indonesia() -> bool {
  INDONESIA.load(Ordering::Relaxed)
}

/// Nama bawaan dari backend untuk akun yang belum punya nama sendiri.
pub fn nama_sementara(nama: &str) -> bool {
  matches!(nama.trim(), "待登录账号" | "已登录账号" | "自定义账号")
}

/// Nama akun untuk notifikasi dan instruksi. Akun tanpa nama memakai "Muse 1", "Muse 2", sama seperti di tampilan.
pub fn nama_akun(semua: &[crate::storage::AccountRecord], akun: &crate::storage::AccountRecord) -> String {
  if !nama_sementara(&akun.alias) {
    return akun.alias.clone();
  }
  let label = crate::providers::resolve_provider(&akun.provider_id)
    .map(|s| s.info.short_name)
    .unwrap_or_else(|| "Akun".to_string());
  let urutan = semua.iter().filter(|a| a.provider_id == akun.provider_id).position(|a| a.uuid == akun.uuid).unwrap_or(0) + 1;
  format!("{label} {urutan}")
}

/// Nama pengirim yang tersimpan di pesan lama, tanpa nama bawaan backend.
pub fn nama_pengirim(nama: &str) -> String {
  if nama_sementara(nama) { "Muse".to_string() } else { nama.trim().to_string() }
}

/// `@「Nama」` dari versi lama menjadi `@Nama`.
pub fn rapikan_sebutan(teks: &str) -> String {
  let mut hasil = String::with_capacity(teks.len());
  let mut sisa = teks;
  while let Some(i) = sisa.find('@') {
    hasil.push_str(&sisa[..=i]);
    sisa = &sisa[i + 1..];
    for (buka, tutup) in [('「', '」'), ('『', '』')] {
      let Some((nama, lanjut)) = sisa.strip_prefix(buka).and_then(|s| s.split_once(tutup)) else {
        continue;
      };
      if !nama.contains('\n') {
        hasil.push_str(nama);
        sisa = lanjut;
      }
    }
  }
  hasil.push_str(sisa);
  hasil
}

/// Baris penutup yang ditulis Muse di mode estafet saat seluruh permintaan sudah selesai.
pub const TANDA_SELESAI: &str = "[SELESAI]";

/// Pisahkan isi jawaban dari baris penutup estafet. `true` berarti permintaan sudah selesai.
pub fn pisah_selesai(teks: &str) -> (&str, bool) {
  let rapi = teks.trim_end();
  let baris = rapi.rfind('\n').map_or(rapi, |i| &rapi[i + 1..]);
  if baris.trim().trim_matches(['*', '`', '_', '.']).eq_ignore_ascii_case(TANDA_SELESAI) {
    return (rapi[..rapi.len() - baris.len()].trim_end(), true);
  }
  for akhir in [TANDA_SELESAI, "**[SELESAI]**", "`[SELESAI]`"] {
    if let Some(isi) = rapi.strip_suffix(akhir) {
      return (isi.trim_end(), true);
    }
  }
  (teks, false)
}

/// Simpan susunan widget Muse yang belum dikenal di ponsel, supaya pengguna bisa menyalinnya untuk diperiksa.
pub fn simpan_data_pilihan(sumber: &[serde_json::Value]) {
  let Some(berkas) = isi().berkas.as_ref().map(|p| p.with_file_name("kopdar-widget.json")) else { return };
  let data: Vec<_> = sumber.iter().map(crate::muse_pilihan::bentuk).collect();
  let teks: String = serde_json::to_string(&data).unwrap_or_default().chars().take(24_000).collect();
  let _ = std::fs::write(berkas, teks);
}

/// Alasan kegagalan untuk disertakan dalam instruksi ke Muse. Rincian teknis dari backend tidak ikut dikirim.
pub fn alasan_gagal(galat: &str) -> String {
  if galat.trim().is_empty() || galat.chars().any(|c| ('\u{3400}'..='\u{9fff}').contains(&c)) {
    "balasan tidak diterima".to_string()
  } else {
    galat.trim().to_string()
  }
}

/// Teks notifikasi dalam bahasa Indonesia. Kuncinya teks Inggris dari backend.
pub fn teks_notifikasi(inggris: &'static str) -> &'static str {
  match inggris {
    "Your session has expired. Sign in again or switch to another account." => "Sesi berakhir. Masuk lagi untuk melanjutkan.",
    "This account has reached its usage limit. Switch to another account." => "Kuota akun ini sudah habis.",
    "Your cookies have expired. Refresh or sign in again." => "Sesi berakhir. Masuk lagi untuk melanjutkan.",
    "Your cookies expire within 24 hours." => "Sesi akun ini berakhir dalam 24 jam.",
    "Kopdar · Test notification" => "Kopdar",
    "AI reply notifications are enabled." => "Notifikasi balasan aktif.",
    "Allow notifications for Kopdar in your system settings." => "Izinkan notifikasi Kopdar di pengaturan ponsel.",
    "Failed to send test notification" => "Notifikasi uji gagal dikirim",
    "Notification task failed" => "Notifikasi gagal dikirim",
    "New reply in the web session" => "Balasan baru di halaman Muse",
    "Approval or additional information is required." => "Tindakan ini memerlukan persetujuan Anda.",
    " (approval required)" => " (menunggu persetujuan)",
    "Enable system notifications or a notification sound." => "Aktifkan notifikasi atau nada terlebih dahulu.",
    lain => lain,
  }
}

/// `true` jika notifikasi sistem perlu tampil. Saat Kopdar terbuka, pemberitahuan ditampilkan di dalam aplikasi.
pub fn perlu_notifikasi_sistem(kind: &str) -> bool {
  if kind == "alert" && !isi().data.status_akun {
    return false;
  }
  !(cfg!(target_os = "android") && TERLIHAT.load(Ordering::SeqCst))
}

pub fn status_akun_aktif() -> bool {
  isi().data.status_akun
}

// ---------------------------------------------------------------- jadwal

fn baca_jam(jam: &str) -> Option<NaiveTime> {
  NaiveTime::parse_from_str(jam.trim(), "%H:%M").ok()
}

fn hari_ke(tanggal: NaiveDate) -> u8 {
  tanggal.weekday().num_days_from_monday() as u8
}

/// Jadwal terakhir yang waktunya sudah lewat, dilihat dari hari ini dan kemarin.
fn jadwal_lewat(j: &Jadwal, kini: NaiveDateTime) -> Option<NaiveDateTime> {
  let jam = baca_jam(&j.jam)?;
  [Some(kini.date()), kini.date().pred_opt()]
    .into_iter()
    .flatten()
    .filter(|t| j.hari.contains(&hari_ke(*t)))
    .map(|t| t.and_time(jam))
    .find(|w| *w <= kini)
}

fn kunci(w: NaiveDateTime) -> String {
  w.format("%Y-%m-%d %H:%M").to_string()
}

fn ke_lokal(ms: u64) -> NaiveDateTime {
  Local.timestamp_millis_opt(ms as i64).single().map(|t| t.naive_local()).unwrap_or_default()
}

#[derive(Debug, PartialEq, Eq)]
enum Langkah {
  Diam,
  Kirim(String),
  Lewat(String),
}

/// Tentukan apa yang harus dilakukan untuk satu jadwal pada saat ini.
fn langkah(j: &Jadwal, kini: NaiveDateTime) -> Langkah {
  if !j.aktif {
    return Langkah::Diam;
  }
  let Some(waktu) = jadwal_lewat(j, kini) else {
    return Langkah::Diam;
  };
  let slot = kunci(waktu);
  if j.terakhir.as_deref().is_some_and(|t| t >= slot.as_str()) || waktu < ke_lokal(j.mulai_ms) {
    return Langkah::Diam;
  }
  if kini - waktu <= if j.susul { SUSULAN } else { LONGGAR } {
    Langkah::Kirim(slot)
  } else {
    Langkah::Lewat(slot)
  }
}

fn periksa(mut j: Jadwal) -> Result<Jadwal, String> {
  j.prompt = j.prompt.trim().chars().take(20_000).collect();
  if j.prompt.is_empty() {
    return Err("Prompt wajib diisi.".to_string());
  }
  let jam = baca_jam(&j.jam).ok_or("Jam tidak valid.")?;
  j.jam = jam.format("%H:%M").to_string();
  j.hari.retain(|h| *h < 7);
  j.hari.sort_unstable();
  j.hari.dedup();
  if j.hari.is_empty() {
    return Err("Pilih minimal satu hari.".to_string());
  }
  Ok(j)
}

fn sibuk(pesan: &[GroupChatMessage]) -> bool {
  pesan.iter().any(|m| {
    matches!(
      m.status,
      GroupReplyStatus::Queued | GroupReplyStatus::Sending | GroupReplyStatus::Streaming | GroupReplyStatus::WaitingApproval
    )
  })
}

fn pesan_tujuan<'a>(snap: &'a ManagerSnapshot, j: &Jadwal) -> Result<&'a [GroupChatMessage], String> {
  match j.jenis {
    Tujuan::Group => snap
      .group_chats
      .iter()
      .find(|g| g.id == j.tujuan)
      .map(|g| g.messages.as_slice())
      .ok_or_else(|| "Tujuan sudah dihapus".to_string()),
    Tujuan::Direct => {
      if !snap.accounts.iter().any(|a| a.provider_id.is_muse() && a.uuid == j.tujuan) {
        return Err("Tujuan sudah dihapus".to_string());
      }
      Ok(
        snap
          .cue_direct_chats
          .iter()
          .find(|c| c.provider_id.as_ref().is_some_and(|p| p.is_muse()) && c.account_uuid == j.tujuan)
          .map(|c| c.messages.as_slice())
          .unwrap_or_default(),
      )
    }
  }
}

enum Kirim {
  Terkirim(String),
  Tunda(String),
  Gagal(String),
}

async fn ada_internet() -> bool {
  let coba = tokio::net::TcpStream::connect(("muse.ai", 443));
  matches!(tokio::time::timeout(Duration::from_secs(8), coba).await, Ok(Ok(_)))
}

async fn kirim(app: &AppHandle, mgr: &Arc<SessionManager>, j: &Jadwal) -> Kirim {
  let snap = mgr.get_snapshot().await;
  match pesan_tujuan(&snap, j) {
    Err(e) => return Kirim::Gagal(e),
    Ok(p) if sibuk(p) => return Kirim::Tunda("Menunggu balasan sebelumnya selesai".to_string()),
    Ok(_) => {}
  }
  // Akun dengan proxy tidak bisa diuji lewat koneksi langsung, jadi pemeriksaan dilewati.
  let proxy = snap.accounts.iter().any(|a| a.proxy_url.is_some() || a.proxy_pool_id.is_some());
  if !proxy && !ada_internet().await {
    return Kirim::Tunda("Tidak ada koneksi internet".to_string());
  }
  let hasil = match j.jenis {
    Tujuan::Direct => mgr.send_direct_message(app, "muse", &j.tujuan, &j.prompt, None).await,
    Tujuan::Group => {
      mgr
        .send_group_message(app, j.tujuan.clone(), j.prompt.clone(), None, None, None, None, None)
        .await
    }
  };
  match hasil {
    Ok(snap) => {
      let id = pesan_tujuan(&snap, j)
        .ok()
        .and_then(|p| p.iter().rev().find(|m| m.role == "user"))
        .map(|m| m.id.clone())
        .unwrap_or_default();
      Kirim::Terkirim(id)
    }
    Err(e) => Kirim::Gagal(e),
  }
}

fn catat(id: &str, slot: Option<String>, status: Status, pesan: Option<String>) {
  let hasil = ubah(|d| {
    if let Some(j) = d.otomasi.iter_mut().find(|j| j.id == id) {
      if slot.is_some() {
        j.terakhir = slot;
      }
      j.status = Some(status);
      if let Some(p) = pesan.filter(|p| !p.is_empty()) {
        j.pesan.push(p);
        let lebih = j.pesan.len().saturating_sub(60);
        j.pesan.drain(..lebih);
      }
    }
    Ok(())
  });
  if let Err(e) = hasil {
    eprintln!("otomasi: {e}");
  }
}

/// Catat email dan komputer awan sebuah akun. Email yang berbeda berarti akunnya sudah diganti, jadi catatan lama dibuang.
fn gabung_penanda(p: &mut Penanda, baru: &Penanda) {
  if let Some(e) = baru.email.as_deref().map(|e| e.trim().to_lowercase()).filter(|e| e.contains('@') && !e.contains(char::is_whitespace)) {
    if p.email.as_ref().is_some_and(|lama| *lama != e) {
      p.vm = None;
      p.reset = None;
    }
    p.email = Some(e);
  }
  p.reset = baru.reset.or(p.reset);
  p.dicek |= baru.dicek;
  if let Some(v) = baru.vm.as_deref().map(str::trim).filter(|v| !v.is_empty()) {
    p.vm = Some(v.to_string());
  }
}

pub fn catat_penanda(app: &AppHandle, uuid: &str, tambahan: &Penanda) {
  let lama = simpanan().penanda.get(uuid).cloned().unwrap_or_default();
  let mut baru = lama.clone();
  gabung_penanda(&mut baru, tambahan);
  if baru == lama {
    return;
  }
  if ubah(|d| { d.penanda.insert(uuid.to_string(), baru); Ok(()) }).is_ok() {
    umumkan(app);
  }
}

/// Dipanggil saat akun keluar atau dihapus.
pub fn hapus_penanda(app: &AppHandle, uuid: &str) {
  if simpanan().penanda.contains_key(uuid) && ubah(|d| { d.penanda.remove(uuid); Ok(()) }).is_ok() {
    umumkan(app);
  }
}

pub fn perlu_dikenali(uuid: &str) -> bool {
  simpanan().penanda.get(uuid).is_none_or(|p| !p.dicek || p.vm.is_none())
}

/// Akun lain yang ternyata akun Muse yang sama dengan `uuid`, dari catatan yang sudah ada.
fn kembaran(uuid: &str, lain: &[String]) -> Option<String> {
  let semua = simpanan().penanda;
  let ini = semua.get(uuid)?;
  lain.iter().find(|u| u.as_str() != uuid && semua.get(*u).is_some_and(|p| p.sama(ini))).cloned()
}

fn status(hasil: Hasil, alasan: Option<String>) -> Status {
  Status { hasil, waktu_ms: now_ms(), alasan }
}

fn umumkan(app: &AppHandle) {
  let _ = app.emit("kopdar-berubah", simpanan());
}

/// Periksa semua jadwal sekali. Dipanggil berkala selama Kopdar berjalan.
async fn putaran(app: &AppHandle, mgr: &Arc<SessionManager>) {
  for j in simpanan().otomasi {
    let kini = Local::now().naive_local();
    match langkah(&j, kini) {
      Langkah::Diam => {}
      Langkah::Lewat(slot) => {
        let alasan = j.status.as_ref().filter(|s| s.hasil == Hasil::Menunggu).and_then(|s| s.alasan.clone());
        catat(&j.id, Some(slot), status(Hasil::Terlewat, alasan), None);
        umumkan(app);
      }
      Langkah::Kirim(slot) => {
        match kirim(app, mgr, &j).await {
          Kirim::Terkirim(p) => catat(&j.id, Some(slot), status(Hasil::Terkirim, None), Some(p)),
          Kirim::Gagal(e) => catat(&j.id, Some(slot), status(Hasil::Gagal, Some(e)), None),
          Kirim::Tunda(e) => {
            if j.status.as_ref().is_some_and(|s| s.hasil == Hasil::Menunggu && s.alasan.as_deref() == Some(&e)) {
              continue;
            }
            catat(&j.id, None, status(Hasil::Menunggu, Some(e)), None);
          }
        }
        umumkan(app);
      }
    }
  }
}

/// Muat pengaturan dan jalankan penjadwal. Dipanggil sekali saat aplikasi dibuka.
pub fn mulai(app: &AppHandle, mgr: &Arc<SessionManager>, folder: PathBuf) {
  {
    let mut isi = isi();
    crate::muse_masuk::mulai(&folder);
    let path = folder.join("kopdar.json");
    if let Ok(mentah) = std::fs::read(&path) {
      match serde_json::from_slice(&mentah) {
        Ok(data) => isi.data = data,
        Err(e) => {
          // Simpan berkas yang rusak supaya tidak tertimpa.
          eprintln!("kopdar.json tidak terbaca: {e}");
          let _ = std::fs::rename(&path, folder.join("kopdar.rusak.json"));
        }
      }
    }
    isi.berkas = Some(path);
  }
  let (app, mgr) = (app.clone(), Arc::clone(mgr));
  tauri::async_runtime::spawn(async move {
    pasang_latar(&app).await;
    let mut pesan = Local::now().timestamp();
    loop {
      tokio::time::sleep(Duration::from_secs(15)).await;
      // Dihitung dengan jam ponsel, karena penghitung waktu proses berhenti selama ponsel tidur.
      let kini = Local::now().timestamp();
      if TERLIHAT.load(Ordering::SeqCst) {
        // selama layarnya terbuka, tampilan yang memeriksa
        pesan = kini;
      } else if waktunya_periksa(simpanan().latar, pesan, kini) {
        pesan = kini;
        let (app, mgr) = (app.clone(), Arc::clone(&mgr));
        eprintln!("pesan Muse diperiksa di latar belakang");
        tauri::async_runtime::spawn(async move { ambil_masuk(&app, &mgr, None).await });
      }
      putaran(&app, &mgr).await;
    }
  });
}

// ---------------------------------------------------------------- bagian ponsel

/// Jaga ponsel tetap memproses balasan beberapa menit ke depan walau layarnya mati. Hanya saat latar belakang aktif.
pub fn jaga_menyala(app: &AppHandle) {
  #[cfg(target_os = "android")]
  if simpanan().latar {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
      let _ = crate::platform::mobile::kopdar::panggil::<serde_json::Value>(&app, "jaga", serde_json::json!({})).await;
    });
  }
  #[cfg(not(target_os = "android"))]
  let _ = app;
}

/// Sampaikan jadwal dan pilihan latar belakang ke Android supaya alarm tetap berbunyi saat ponsel tidur.
async fn pasang_latar(app: &AppHandle) {
  #[cfg(target_os = "android")]
  {
    let d = simpanan();
    let jadwal: Vec<_> = d
      .otomasi
      .iter()
      .filter(|j| j.aktif)
      .map(|j| serde_json::json!({ "jam": j.jam, "hari": j.hari, "susul": j.susul }))
      .collect();
    let isi = serde_json::json!({ "latar": d.latar, "jadwal": serde_json::Value::from(jadwal).to_string() });
    if let Err(e) = crate::platform::mobile::kopdar::panggil::<serde_json::Value>(app, "aturLatar", isi).await {
      eprintln!("latar: {e}");
    }
  }
  #[cfg(not(target_os = "android"))]
  let _ = app;
}

/// Tampilkan notifikasi Android dengan nada pilihan pengguna.
#[cfg(target_os = "android")]
pub async fn notifikasi_android(app: &AppHandle, judul: &str, teks: &str, target: String, id: i32) -> Result<(), String> {
  let (d, folder) = {
    let isi = isi();
    (isi.data.clone(), isi.berkas.as_ref().and_then(|p| p.parent().map(Path::to_path_buf)))
  };
  let berkas = d.nada_berkas.as_ref().zip(folder).map(|(n, f)| f.join("nada").join(n));
  crate::platform::mobile::kopdar::panggil::<serde_json::Value>(
    app,
    "tampilkan",
    serde_json::json!({ "id": id, "judul": judul, "teks": teks, "target": target, "nada": d.nada, "berkas": berkas }),
  )
  .await
  .map(|_| ())
}

fn hanya_utama(webview: &tauri::Webview) -> Result<(), String> {
  if webview.label() == "manager" { Ok(()) } else { Err("Perintah ini hanya untuk Kopdar".to_string()) }
}

// ---------------------------------------------------------------- perintah

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Awal {
  versi: String,
  android: bool,
  #[serde(flatten)]
  simpanan: Simpanan,
}

#[tauri::command]
pub async fn kopdar_muat(app: AppHandle, webview: tauri::Webview) -> Result<Awal, String> {
  hanya_utama(&webview)?;
  Ok(Awal {
    versi: app.package_info().version.to_string(),
    android: cfg!(target_os = "android"),
    simpanan: simpanan(),
  })
}

#[tauri::command]
pub async fn kopdar_atur(
  app: AppHandle,
  webview: tauri::Webview,
  nada: Option<String>,
  status_akun: Option<bool>,
  latar: Option<bool>,
) -> Result<Simpanan, String> {
  hanya_utama(&webview)?;
  ubah(|d| {
    if let Some(n) = nada {
      if !NADA.contains(&n.as_str()) || (n == "kustom" && d.nada_berkas.is_none()) {
        return Err("Nada tidak dikenal.".to_string());
      }
      d.nada = n;
    }
    if let Some(v) = status_akun {
      d.status_akun = v;
    }
    if let Some(v) = latar {
      d.latar = v;
    }
    Ok(())
  })?;
  if latar.is_some() {
    pasang_latar(&app).await;
  }
  Ok(simpanan())
}

#[tauri::command]
pub async fn kopdar_nada_kustom(webview: tauri::Webview, nama: String, data: String) -> Result<Simpanan, String> {
  hanya_utama(&webview)?;
  let mentah = base64::engine::general_purpose::STANDARD
    .decode(data.trim())
    .map_err(|_| "Berkas nada tidak terbaca.".to_string())?;
  if mentah.is_empty() || mentah.len() > 5_000_000 {
    return Err("Ukuran berkas maksimal 5 MB.".to_string());
  }
  let folder = isi().berkas.as_ref().and_then(|p| p.parent().map(|f| f.join("nada"))).ok_or("Penyimpanan belum siap.")?;
  let ext: String = nama
    .rsplit_once('.')
    .map(|(_, e)| e.to_ascii_lowercase())
    .filter(|e| ["mp3", "m4a", "aac", "wav", "ogg", "flac"].contains(&e.as_str()))
    .ok_or("Gunakan berkas MP3, M4A, WAV, atau OGG.")?;
  std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
  let berkas = format!("nada-{}.{ext}", now_ms());
  std::fs::write(folder.join(&berkas), mentah).map_err(|e| format!("Nada gagal disimpan: {e}"))?;
  let lama = ubah(|d| {
    let lama = d.nada_berkas.replace(berkas.clone());
    let judul = nama.rsplit_once('.').map_or(nama.as_str(), |(n, _)| n);
    d.nada_nama = Some(judul.trim().chars().take(60).collect());
    d.nada = "kustom".to_string();
    Ok(lama)
  })?;
  if let Some(l) = lama {
    let _ = std::fs::remove_file(folder.join(l));
  }
  Ok(simpanan())
}

#[tauri::command]
pub async fn kopdar_nada_data(webview: tauri::Webview) -> Result<String, String> {
  hanya_utama(&webview)?;
  let path = {
    let isi = isi();
    let folder = isi.berkas.as_ref().and_then(|p| p.parent()).ok_or("Penyimpanan belum siap.")?;
    folder.join("nada").join(isi.data.nada_berkas.as_ref().ok_or("Belum ada nada pilihan.")?)
  };
  let mentah = std::fs::read(path).map_err(|_| "Berkas nada tidak ditemukan.".to_string())?;
  Ok(base64::engine::general_purpose::STANDARD.encode(mentah))
}

#[tauri::command]
pub async fn kopdar_otomasi_simpan(app: AppHandle, webview: tauri::Webview, jadwal: Jadwal) -> Result<Simpanan, String> {
  hanya_utama(&webview)?;
  let mut baru = periksa(jadwal)?;
  ubah(|d| {
    match d.otomasi.iter_mut().find(|j| !baru.id.is_empty() && j.id == baru.id) {
      Some(lama) => {
        // Jadwal yang diubah atau dinyalakan lagi dihitung mulai sekarang.
        let ulang = (&lama.jam, &lama.hari) != (&baru.jam, &baru.hari) || (!lama.aktif && baru.aktif);
        baru.mulai_ms = if ulang { now_ms() } else { lama.mulai_ms };
        baru.terakhir = lama.terakhir.take();
        baru.status = if ulang || lama.tujuan != baru.tujuan { None } else { lama.status.take() };
        baru.pesan = std::mem::take(&mut lama.pesan);
        *lama = baru;
      }
      None => {
        if d.otomasi.len() >= 100 {
          return Err("Otomasi sudah mencapai 100 jadwal.".to_string());
        }
        baru.id = format!("oto-{}", uuid::Uuid::new_v4().simple());
        baru.mulai_ms = now_ms();
        (baru.terakhir, baru.status) = (None, None);
        baru.pesan.clear();
        d.otomasi.push(baru);
      }
    }
    Ok(())
  })?;
  pasang_latar(&app).await;
  Ok(simpanan())
}

#[tauri::command]
pub async fn kopdar_otomasi_hapus(app: AppHandle, webview: tauri::Webview, id: String) -> Result<Simpanan, String> {
  hanya_utama(&webview)?;
  ubah(|d| {
    d.otomasi.retain(|j| j.id != id);
    Ok(())
  })?;
  pasang_latar(&app).await;
  Ok(simpanan())
}

#[tauri::command]
pub async fn kopdar_otomasi_kirim(
  app: AppHandle,
  mgr: State<'_, Arc<SessionManager>>,
  webview: tauri::Webview,
  id: String,
) -> Result<Simpanan, String> {
  hanya_utama(&webview)?;
  let j = simpanan().otomasi.into_iter().find(|j| j.id == id).ok_or("Otomasi tidak ditemukan.")?;
  let mgr = Arc::clone(&mgr);
  match kirim(&app, &mgr, &j).await {
    Kirim::Terkirim(p) => catat(&id, None, status(Hasil::Terkirim, None), Some(p)),
    Kirim::Tunda(e) | Kirim::Gagal(e) => return Err(e),
  }
  Ok(simpanan())
}

/// Tampilan memberi tahu saat Kopdar dibuka atau ditutup, supaya notifikasi tidak muncul dobel.
#[tauri::command]
pub async fn kopdar_terlihat(webview: tauri::Webview, terlihat: bool) -> Result<(), String> {
  hanya_utama(&webview)?;
  TERLIHAT.store(terlihat, Ordering::SeqCst);
  Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Temuan {
  /// Kunci percakapan, sama dengan `historyStarts`.
  pemilik: String,
  id: String,
  dari: Option<String>,
  pengguna: bool,
  waktu_ms: u64,
  teks: String,
  media: Vec<GroupMediaAttachment>,
}

fn temuan(pemilik: String, m: GroupChatMessage) -> Temuan {
  Temuan {
    pemilik,
    dari: m.sender.map(|s| s.uuid),
    pengguna: m.role == "user",
    waktu_ms: m.created_at_ms,
    teks: m.content,
    media: m.media,
    id: m.id,
  }
}

/// Potong teks di sekitar kata yang dicari supaya hasilnya ringan.
fn cuplik(teks: &str, kata: &str) -> String {
  let huruf: Vec<char> = teks.chars().collect();
  if huruf.len() <= 400 {
    return teks.to_string();
  }
  let kecil: Vec<char> = huruf.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
  let cari: Vec<char> = kata.chars().collect();
  let pos = kecil.windows(cari.len().max(1)).position(|w| w == cari.as_slice()).unwrap_or(0);
  let awal = pos.saturating_sub(80);
  huruf[awal..(awal + 400).min(huruf.len())].iter().collect()
}

fn baca_riwayat(
  folder: &Path,
  sql: &str,
  kata: &str,
  batas: usize,
  cocok: impl Fn(&GroupChatMessage) -> bool,
) -> Result<Vec<Temuan>, String> {
  let gagal = |e: rusqlite::Error| format!("Riwayat gagal dibaca: {e}");
  let path = folder.join("accounts.db");
  if !path.exists() {
    return Ok(Vec::new());
  }
  let db = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(gagal)?;
  db.busy_timeout(Duration::from_secs(5)).map_err(gagal)?;
  let mut q = db.prepare(sql).map_err(gagal)?;
  let mut baris = q.query([]).map_err(gagal)?;
  let mut hasil = Vec::new();
  while let Some(b) = baris.next().map_err(gagal)? {
    let mentah: String = b.get(1).map_err(gagal)?;
    let Ok(m) = serde_json::from_str::<GroupChatMessage>(&mentah) else { continue };
    if cocok(&m) {
      let mut t = temuan(b.get(0).map_err(gagal)?, m);
      t.teks = cuplik(&t.teks, kata);
      hasil.push(t);
    }
  }
  hasil.sort_by(|a, b| b.waktu_ms.cmp(&a.waktu_ms));
  hasil.truncate(batas);
  Ok(hasil)
}

const KHUSUS_MUSE: &str = "(owner LIKE 'direct:muse:%' OR owner LIKE 'group:%')";

#[tauri::command]
pub async fn kopdar_cari(mgr: State<'_, Arc<SessionManager>>, webview: tauri::Webview, kata: String) -> Result<Vec<Temuan>, String> {
  hanya_utama(&webview)?;
  let kata = kata.trim().to_lowercase();
  if kata.is_empty() {
    return Ok(Vec::new());
  }
  let folder = mgr.app_data_dir().await;
  tokio::task::spawn_blocking(move || {
    baca_riwayat(&folder, &format!("SELECT owner,payload FROM messages WHERE {KHUSUS_MUSE}"), &kata, 200, |m| {
      m.content.to_lowercase().contains(&kata)
        || m.media.iter().any(|f| f.name.as_deref().is_some_and(|n| n.to_lowercase().contains(&kata)))
    })
  })
  .await
  .map_err(|e| e.to_string())?
}

/// Periksa apakah akun yang baru masuk sudah ada di Kopdar dengan nama lain. Mengembalikan UUID akun yang lebih dulu ada.
#[tauri::command]
pub async fn kopdar_cek_akun(app: AppHandle, mgr: State<'_, Arc<SessionManager>>, webview: tauri::Webview, uuid: String) -> Result<Option<String>, String> {
  hanya_utama(&webview)?;
  let akun = mgr.akun_muse_aktif().await;
  for (key, nama) in &akun {
    // nama yang masih berupa email berasal dari Muse, belum diganti pengguna
    if nama.contains('@') && simpanan().penanda.get(&key.uuid).is_none_or(|p| p.email.is_none()) {
      catat_penanda(&app, &key.uuid, &Penanda { email: Some(nama.clone()), ..Default::default() });
    }
  }
  let lain: Vec<String> = akun.iter().map(|(k, _)| k.uuid.clone()).filter(|u| *u != uuid).collect();
  if let Some(k) = kembaran(&uuid, &lain) {
    return Ok(Some(k));
  }
  let periksa = akun.into_iter().filter(|(k, _)| k.uuid == uuid || perlu_dikenali(&k.uuid)).map(|(key, _)| {
    let (app, mgr) = (app.clone(), Arc::clone(&mgr));
    tauri::async_runtime::spawn(async move { mgr.kenali_akun_muse(&app, &key).await })
  });
  let mut tugas: Vec<_> = periksa.collect();
  let batas = tokio::time::Instant::now() + Duration::from_secs(45);
  while !tugas.is_empty() && tokio::time::Instant::now() < batas {
    tokio::time::sleep(Duration::from_millis(300)).await;
    tugas.retain(|t| !t.inner().is_finished());
    if let Some(k) = kembaran(&uuid, &lain) {
      return Ok(Some(k));
    }
  }
  Ok(kembaran(&uuid, &lain))
}

/// Ambil pesan dari aplikasi Muse ke chat pribadi. Tanpa `uuid`, semua akun yang sedang masuk diperiksa.
#[tauri::command]
pub async fn kopdar_ambil_masuk(app: AppHandle, mgr: State<'_, Arc<SessionManager>>, webview: tauri::Webview, uuid: Option<String>) -> Result<usize, String> {
  hanya_utama(&webview)?;
  Ok(ambil_masuk(&app, &mgr, uuid).await)
}

/// Pesan Muse diperiksa tiap 15 menit di latar belakang. Alarm Android bisa datang sedikit lebih awal dari hitungan ini.
fn waktunya_periksa(latar: bool, terakhir: i64, kini: i64) -> bool {
  latar && (kini - terakhir >= 14 * 60 || kini < terakhir)
}

async fn ambil_masuk(app: &AppHandle, mgr: &Arc<SessionManager>, uuid: Option<String>) -> usize {
  let mut tugas = Vec::new();
  for (key, _) in mgr.akun_muse_aktif().await {
    if uuid.as_ref().is_none_or(|u| *u == key.uuid) {
      let (app, mgr) = (app.clone(), Arc::clone(mgr));
      tugas.push(tauri::async_runtime::spawn(async move { mgr.ambil_pesan_muse(&app, &key).await }));
    }
  }
  let mut jumlah = 0;
  for t in tugas {
    match t.await {
      Ok(Ok(n)) => jumlah += n,
      Ok(Err(e)) => eprintln!("pesan masuk: {e}"),
      Err(e) => eprintln!("pesan masuk: {e}"),
    }
  }
  jumlah
}

/// Ambil lagi gambar dan video sebuah balasan Muse. Mengembalikan jumlah berkas yang berhasil disimpan.
#[tauri::command]
pub async fn kopdar_ambil_media(app: AppHandle, mgr: State<'_, Arc<SessionManager>>, webview: tauri::Webview, grup: Option<String>, uuid: String, pesan: String) -> Result<usize, String> {
  hanya_utama(&webview)?;
  let mgr = Arc::clone(&mgr);
  mgr.ambil_ulang_media(&app, grup.as_deref(), &uuid, &pesan).await
}

#[tauri::command]
pub async fn kopdar_galeri(mgr: State<'_, Arc<SessionManager>>, webview: tauri::Webview) -> Result<Vec<Temuan>, String> {
  hanya_utama(&webview)?;
  let folder = mgr.app_data_dir().await;
  tokio::task::spawn_blocking(move || {
    baca_riwayat(
      &folder,
      &format!("SELECT owner,payload FROM messages WHERE {KHUSUS_MUSE} AND instr(payload,'\"media\":[')>0"),
      "",
      2000,
      |m| m.role != "user" && !m.media.is_empty(),
    )
  })
  .await
  .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn kopdar_topik_buka(
  app: AppHandle,
  mgr: State<'_, Arc<SessionManager>>,
  webview: tauri::Webview,
  group_id: String,
  topic_id: String,
) -> Result<ManagerSnapshot, String> {
  hanya_utama(&webview)?;
  let snap = mgr.switch_group_topic(group_id, topic_id).await?;
  mgr.emit_snapshot(&app, &snap);
  Ok(snap)
}

#[tauri::command]
pub async fn kopdar_topik_hapus(
  app: AppHandle,
  mgr: State<'_, Arc<SessionManager>>,
  webview: tauri::Webview,
  group_id: String,
  topic_id: String,
) -> Result<ManagerSnapshot, String> {
  hanya_utama(&webview)?;
  let snap = mgr.delete_group_topic(group_id, topic_id).await?;
  mgr.emit_snapshot(&app, &snap);
  Ok(snap)
}

/// Panggilan kecil ke Android: status baterai, buka pengaturan, tujuan notifikasi, buka berkas.
#[tauri::command]
pub async fn kopdar_ponsel(
  app: AppHandle,
  mgr: State<'_, Arc<SessionManager>>,
  webview: tauri::Webview,
  aksi: String,
  nilai: Option<HashMap<String, String>>,
) -> Result<serde_json::Value, String> {
  hanya_utama(&webview)?;
  let nilai = nilai.unwrap_or_default();
  if aksi == "dataPilihan" {
    let berkas = isi().berkas.as_ref().map(|p| p.with_file_name("kopdar-widget.json"));
    return berkas
      .and_then(|p| std::fs::read_to_string(p).ok())
      .map(serde_json::Value::String)
      .ok_or_else(|| "Data belum tersedia.".to_string());
  }
  #[cfg(target_os = "android")]
  {
    use crate::platform::mobile::kopdar::panggil;
    match aksi.as_str() {
      "status" | "tujuan" | "batalUnduh" => panggil(&app, &aksi, serde_json::json!({})).await,
      "tema" => {
        let gelap = nilai.get("gelap").is_some_and(|v| !v.is_empty());
        panggil(&app, "aturTema", serde_json::json!({ "gelap": gelap })).await
      }
      "izinNotifikasi" => {
        Ok(serde_json::json!({ "diizinkan": SessionManager::minta_izin_notifikasi(&app).await.is_ok() }))
      }
      "bukaPengaturan" => {
        panggil(&app, "bukaPengaturan", serde_json::json!({ "jenis": nilai.get("jenis") })).await
      }
      "bukaBerkas" => {
        let cache = nilai.get("berkas").cloned().unwrap_or_default();
        let sumber = mgr.berkas_media(&app, &cache).await?;
        panggil(
          &app,
          "bukaBerkas",
          serde_json::json!({ "sumber": sumber, "nama": nilai.get("nama"), "mime": nilai.get("mime") }),
        )
        .await
      }
      _ => Err("Perintah ponsel tidak dikenal.".to_string()),
    }
  }
  #[cfg(not(target_os = "android"))]
  {
    let _ = (&app, &mgr, &nilai);
    match aksi.as_str() {
      "status" | "tujuan" | "batalUnduh" | "izinNotifikasi" | "tema" => Ok(serde_json::json!({})),
      _ => Err("Tersedia di aplikasi Android.".to_string()),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn w(s: &str) -> NaiveDateTime {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M").unwrap()
  }

  #[test]
  fn pesan_diperiksa_berkala_hanya_dengan_latar_belakang() {
    assert!(!waktunya_periksa(false, 0, 9_999));
    assert!(!waktunya_periksa(true, 1_000, 1_000 + 13 * 60));
    assert!(waktunya_periksa(true, 1_000, 1_000 + 15 * 60));
    // jam ponsel dimundurkan
    assert!(waktunya_periksa(true, 5_000, 1_000));
  }

  #[test]
  fn penanda_akun_bertahan_dan_diganti_saat_email_berbeda() {
    let mut p = Penanda::default();
    let t = |email: &str, vm: &str| Penanda {
      email: (!email.is_empty()).then(|| email.to_string()), vm: (!vm.is_empty()).then(|| vm.to_string()), ..Default::default()
    };
    gabung_penanda(&mut p, &t("", "vm-1"));
    gabung_penanda(&mut p, &t(" Support@Pvent.jp ", ""));
    assert_eq!(p, t("support@pvent.jp", "vm-1"));
    gabung_penanda(&mut p, &t("Rusdi", " "));
    assert_eq!(p, t("support@pvent.jp", "vm-1"));
    gabung_penanda(&mut p, &t("lain@pvent.jp", ""));
    assert_eq!(p, t("lain@pvent.jp", ""));
    // email berbeda tidak pernah dianggap sama, dan catatan kosong tidak cocok dengan apa pun
    assert!(!t("a@b.jp", "vm").sama(&t("c@d.jp", "vm")));
    assert!(t("a@b.jp", "vm").sama(&t("", "vm")));
    assert!(!t("", "").sama(&t("", "")));
    assert!(Penanda { reset: Some(7), ..Default::default() }.sama(&Penanda { reset: Some(7), ..t("a@b.jp", "v") }));
    // simpanan dari versi lama belum punya penanda
    assert!(serde_json::from_str::<Simpanan>("{}").unwrap().penanda.is_empty());
  }

  fn jadwal(jam: &str, hari: &[u8], susul: bool) -> Jadwal {
    Jadwal {
      id: "a".into(), prompt: "cek".into(), jam: jam.into(), hari: hari.to_vec(), jenis: Tujuan::Direct,
      tujuan: "u".into(), susul, aktif: true, mulai_ms: 0, terakhir: None, status: None, pesan: vec![],
    }
  }

  // 2026-12-26 adalah hari Sabtu (5).
  #[test]
  fn kirim_tepat_waktu_dan_hanya_sekali() {
    let mut j = jadwal("06:00", &[5], true);
    assert_eq!(langkah(&j, w("2026-12-26 05:59")), Langkah::Diam);
    assert_eq!(langkah(&j, w("2026-12-26 06:00")), Langkah::Kirim("2026-12-26 06:00".into()));
    j.terakhir = Some("2026-12-26 06:00".into());
    assert_eq!(langkah(&j, w("2026-12-26 06:01")), Langkah::Diam);
    assert_eq!(langkah(&j, w("2027-01-02 06:00")), Langkah::Kirim("2027-01-02 06:00".into()));
  }

  #[test]
  fn susulan_dua_jam_lalu_terlewat() {
    let j = jadwal("06:00", &[5], true);
    assert!(matches!(langkah(&j, w("2026-12-26 08:00")), Langkah::Kirim(_)));
    assert!(matches!(langkah(&j, w("2026-12-26 08:01")), Langkah::Lewat(_)));
    let j = jadwal("06:00", &[5], false);
    assert!(matches!(langkah(&j, w("2026-12-26 06:10")), Langkah::Kirim(_)));
    assert!(matches!(langkah(&j, w("2026-12-26 06:11")), Langkah::Lewat(_)));
  }

  #[test]
  fn susulan_melewati_tengah_malam() {
    let j = jadwal("23:30", &[5], true);
    assert_eq!(langkah(&j, w("2026-12-27 00:45")), Langkah::Kirim("2026-12-26 23:30".into()));
    assert!(matches!(langkah(&j, w("2026-12-27 01:31")), Langkah::Lewat(_)));
  }

  #[test]
  fn hari_lain_dan_jadwal_mati_diam() {
    let mut j = jadwal("06:00", &[0, 1], true);
    assert_eq!(langkah(&j, w("2026-12-26 06:00")), Langkah::Diam);
    j.hari = vec![5];
    j.aktif = false;
    assert_eq!(langkah(&j, w("2026-12-26 06:00")), Langkah::Diam);
  }

  #[test]
  fn jadwal_baru_tidak_menyusul_jam_sebelum_dibuat() {
    let kini = Local::now().naive_local();
    let mut j = jadwal(&(kini - TimeDelta::minutes(30)).format("%H:%M").to_string(), &[0, 1, 2, 3, 4, 5, 6], true);
    j.mulai_ms = now_ms();
    assert_eq!(langkah(&j, kini), Langkah::Diam);
  }

  #[test]
  fn isi_jadwal_diperiksa() {
    assert!(periksa(jadwal("25:00", &[1], true)).is_err());
    assert!(periksa(jadwal("06:00", &[], true)).is_err());
    assert_eq!(periksa(jadwal("6:05", &[3, 1, 3, 9], true)).map(|j| (j.jam, j.hari)), Ok(("06:05".into(), vec![1, 3])));
  }

  #[test]
  fn cuplikan_di_sekitar_kata() {
    let t = format!("{}É tas anyaman {}", "x".repeat(900), "y".repeat(900));
    let c = cuplik(&t, "tas anyaman");
    assert!(c.contains("tas anyaman") && c.chars().count() == 400);
  }
}
