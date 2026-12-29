/* Data nyata Kopdar. Bentuknya mengikuti yang dipakai tampilan:
   AK  = akun Muse, CH = chat pribadi dan grup, NOTE = catatan, TPL = prompt cepat, OTO = otomasi. */
import { invoke, teks } from './jembatan.ts';

export const D = { AK: {}, CH: [], NOTE: [], TPL: [], OTO: [], GAL: [], jobs: {}, snap: null, siap: false, rusak: '', nada: 'Bell', nadaNama: '', latar: false, statusAkun: true, versi: '', android: false };

const lokal = { get(k, d) { try { return JSON.parse(localStorage.getItem('kp.' + k)) ?? d; } catch { return d; } }, set(k, v) { try { localStorage.setItem('kp.' + k, JSON.stringify(v)); } catch { /* penyimpanan penuh: pilihan tampilan saja yang hilang */ } } };
export const sim = lokal;

/* tanggal */
const HARI = ['Minggu', 'Senin', 'Selasa', 'Rabu', 'Kamis', 'Jumat', 'Sabtu'];
const BLN = ['Jan', 'Feb', 'Mar', 'Apr', 'Mei', 'Jun', 'Jul', 'Agu', 'Sep', 'Okt', 'Nov', 'Des'];
export const HI = 'Hari ini';
const awalHari = t => new Date(t).setHours(0, 0, 0, 0);
export function tgl(ms) { const n = Math.round((awalHari(Date.now()) - awalHari(ms)) / 864e5), d = new Date(ms); return n <= 0 ? HI : n === 1 ? 'Kemarin' : n < 7 ? HARI[d.getDay()] : d.getDate() + ' ' + BLN[d.getMonth()] + (d.getFullYear() !== new Date().getFullYear() ? ' ' + d.getFullYear() : ''); }
export const pukul = ms => { const d = new Date(ms); return String(d.getHours()).padStart(2, '0') + '.' + String(d.getMinutes()).padStart(2, '0'); };
export const ukuran = b => !b ? '' : b < 1024 ? b + ' B' : b < 1048576 ? Math.round(b / 1024) + ' KB' : (b / 1048576).toFixed(b < 1e7 ? 1 : 0).replace('.', ',') + ' MB';

/* akun */
const WARNA = ['staff', 'support', 'kreator'];
const BATAS = /已用尽|已满|用尽|已限额|耗尽/;
function kuota(a) {
  const d = a.quotaDetail, p = d?.planUsedPercent;
  const habisPaket = d ? p >= 100 || BATAS.test(d.planValue || '') : false;
  const tambahan = d && (d.extraLabel || d.extraValue || d.extraUsedPercent != null);
  const habisTambahan = tambahan && (d.extraUsedPercent >= 100 || BATAS.test(d.extraValue || ''));
  const batasLain = tambahan && /月|周|monthly|weekly/i.test(d.extraLabel || '');
  const habis = d ? batasLain ? habisPaket || habisTambahan : habisPaket && (!tambahan || habisTambahan) : a.quotaPercent === 0;
  let sisa = typeof p === 'number' ? 100 - Math.min(100, p) : typeof a.quotaPercent === 'number' ? a.quotaPercent : null;
  if (batasLain && typeof d.extraUsedPercent === 'number' && sisa != null) sisa = Math.min(sisa, 100 - Math.min(100, d.extraUsedPercent));
  if (habis) sisa = 0;
  const r = d?.planSubtext ? teks(d.planSubtext, '') : '';
  return { habis, q: sisa == null ? null : Math.round(sisa), r };
}
const inisial = n => { const w = n.replace(/@.*/, '').split(/[\s._-]+/).filter(Boolean); return ((w[0]?.[0] || '?') + (w.length > 1 && /[a-z]/i.test(w[1][0]) ? w[1][0] : '')).toUpperCase(); };
const nomor = {};
function namaAkun(a, i) { if (a.alias && !/[\u4e00-\u9fff]/.test(a.alias)) return a.alias; return nomor[a.uuid] ??= 'Muse ' + (i + 1); }

/* pesan */
const BERJALAN = new Set(['queued', 'sending', 'streaming']);
const KODE_PILIHAN = /\[\[pilihan:(\[[\s\S]*?\])\]\]/, KODE_WIDGET = /\[\[hatch_widget:[^\]\n]*\]\]/, KODE_BROWSER = /\[\[browser:("(?:[^"\\\n]|\\.)*")\]\]/;
export const bersih = s => (s || '').replace(new RegExp(KODE_PILIHAN, 'g'), '').replace(new RegExp(KODE_WIDGET, 'g'), '').replace(new RegExp(KODE_BROWSER, 'g'), '').replace(/@[「『]([^」』\n]{1,80})[」』]/g, '@$1').replace(/```\s*(?:note_action|note-action|noteaction)\b[^\n]*\r?\n[\s\S]*?(?:```|$)/gi, '').replace(/\s*[*`_]*\[SELESAI\][*`_.]*\s*$/i, '').replace(/\n{3,}/g, '\n\n').trim();
const jenis = f => f.kind === 'image' ? 'img' : f.kind === 'video' ? 'vid' : 'doc';
const namaBerkas = f => f.name?.trim() || (f.kind === 'image' ? 'Gambar' : f.kind === 'video' ? 'Video' : 'Berkas');
/* halaman web yang dibaca Muse, tersimpan oleh versi lama dengan judul halaman sebagai nama */
const halamanWeb = f => !/^(image|video|audio)$/.test(f.kind) && /^(text\/html|application\/xhtml)/i.test(f.mimeType || '') && !/\.x?html?$/i.test(f.name || '');
/* video atau suara yang belum berhasil diunduh dari Muse */
const belumAda = f => !f.localPath && ((f.url || '').startsWith('kopdar-tunda:') || f.kind === 'video' && !(f.url || '').startsWith('data:'));
export const mediaUI = l => (l || []).filter(f => !halamanWeb(f)).map(f => ({ k: belumAda(f) ? 'tunda' : jenis(f), n: namaBerkas(f), s: ukuran(f.sizeBytes), c: f.localPath || '', u: f.url || '', mime: f.mimeType || '' }));
/* label tombol izin mengikuti keputusan yang dikirim, bukan teks bawaan layanan */
const LABEL_IZIN = { allow: 'Izinkan', approve: 'Izinkan', allow_once: 'Izinkan sekali', allow_session: 'Izinkan untuk tugas ini', allow_always: 'Selalu izinkan', allow_always_scoped: 'Selalu izinkan', deny: 'Tolak', reject: 'Tolak', deny_always: 'Selalu tolak', continue: 'Lanjutkan' };
const labelIzin = x => LABEL_IZIN[x.decision?.trim().toLowerCase()] || teks(x.label, x.destructive ? 'Tolak' : 'Izinkan');
export function pesanUI(m, oto) {
  const saya = m.role === 'user', jalan = BERJALAN.has(m.status), x = bersih(m.content);
  const o = { id: m.id, w: saya ? 'me' : m.sender?.uuid || '', sn: m.senderName, d: tgl(m.createdAtMs), t: pukul(m.createdAtMs), ms: m.createdAtMs, x, jln: jalan, q: m.replyToId || null };
  /* balasan ditampilkan utuh setelah selesai, tanpa efek mengetik kata demi kata */
  if (jalan) { o.ty = true; o.x = ''; }
  else if (!saya && !x && /\[SELESAI\]/i.test(m.content || '')) o.x = 'Selesai.';
  if (!saya && (jalan || m.status === 'waiting_approval') && m.stageLabel && !m.stageLabel.startsWith('masuk:')) o.sl = teks(m.stageLabel, '');
  /* pilihan jawaban dari Muse; wg = widget yang isinya tidak dikenali */
  if (!saya && !jalan) { const p = (m.content || '').match(KODE_PILIHAN); if (p) try { o.pl = JSON.parse(p[1]); } catch { o.wg = true; } if (KODE_WIDGET.test(m.content || '')) o.wg = true; }
  if (m.status === 'error' || m.status === 'needs_auth') o.er = teks(m.error, 'Balasan gagal diterima.') || 'Balasan gagal diterima.';
  if (m.media?.length && !jalan) { const l = mediaUI(m.media); if (l.length) o.m = l; }
  /* kartu browser: judul pekerjaan dan tangkapan layarnya, kalau ada */
  if (!saya && !jalan) { const b = (m.content || '').match(KODE_BROWSER); if (b) { let j = ''; try { j = JSON.parse(b[1]); } catch { /* judul boleh kosong */ } o.br = { j, i: o.m ? o.m.findLastIndex(f => f.k === 'img' && f.n === 'Browser' && (f.c || f.u)) : -1 }; } }
  if (m.pendingApproval) { const p = m.pendingApproval; o.ap = { t: 'Muse meminta izin', p: teks(p.summary, 'Tindakan ini memerlukan persetujuan Anda.'), o: p.options.map(x => ({ ...x, label: labelIzin(x) })), i: p.inputMode || '', ph: p.inputPlaceholder ? teks(p.inputPlaceholder, '') : '' }; }
  if (m.noteActions?.length) o.ca = m.noteActions.filter(a => a.kind !== 'read' || a.status === 'error').map(a => ({ id: a.id, k: a.kind, s: a.status, n: a.title }));
  /* pesan dari luar Kopdar: ditulis di aplikasi Muse, atau dikirim Muse sendiri setelah tugasnya selesai */
  const as = (m.stageLabel || '').match(/^masuk:(muse|susulan)(?::([\s\S]*))?$/);
  if (as) o.as = as[1] === 'muse' ? (saya ? 'Dari aplikasi Muse' : '') : as[2] ? `Tindak lanjut tugas ${as[2]}` : 'Tindak lanjut';
  if (oto?.has(m.id)) o.oto = oto.get(m.id);
  if (m.task?.kind) o.tg = m.task.kind;
  return o;
}
export const MODE_KE = { paralel: 'parallel', tinjau: 'review', estafet: 'a2a_relay', komandan: 'commander' };
const MODE_DARI = Object.fromEntries(Object.entries(MODE_KE).map(([a, b]) => [b, a]));

/* riwayat lama yang sudah dimuat, per percakapan */
const lama = {};
export const kunciDm = (id, tp) => `direct:muse:${id}:${tp || ''}`;
export const kunciG = (id, tp) => tp && tp !== 'utama' ? `group:${id}:${tp}` : `group:${id}`;
export const adaLama = c => { const n = D.snap?.historyStarts?.[c.kunci] ?? 0; return n > (lama[c.kunci]?.length || 0); };
export async function muatLama(c) {
  const awal = D.snap?.historyStarts?.[c.kunci] ?? 0, ada = (lama[c.kunci] ??= []), before = awal - ada.length;
  if (before <= 0) return false;
  const l = await invoke('load_chat_history', { owner: c.kunci, before });
  ada.unshift(...l); susun(); return l.length > 0;
}

/* belum dibaca */
const un = lokal.get('un', {}); let proses = new Set(lokal.get('proses', []));
let dibuka = () => null;
export const aturDibuka = f => dibuka = f;
export function baca(id) { if (un[id]) { delete un[id]; lokal.set('un', un); } const c = D.CH.find(c => c.id === id); if (c) c.un = 0; }
function hitungBaru(id, pesan, dikenal) {
  let tambah = 0;
  for (const m of pesan) { if (m.role === 'user') continue; const k = id + '|' + m.id, jalan = BERJALAN.has(m.status);
    if (jalan) proses.add(k); else if (proses.delete(k) || dikenal && !dikenal.has(m.id)) tambah++; }
  if (tambah && dibuka() !== id) un[id] = (un[id] || 0) + tambah;
}
const kenal = {};
/* pesan yang diambil di latar belakang tetap dihitung belum dibaca walau Kopdar dimulai ulang saat dibuka */
const terakhir = lokal.get('masuk', {});
const kenalAwal = (id, l) => terakhir[id] == null ? undefined : new Set(l.filter(m => !(m.id.startsWith('masuk-') && !terakhir[id].includes(m.id))).map(m => m.id));
const catatMasuk = (id, l) => { const n = l.filter(m => m.id.startsWith('masuk-')).slice(-80).map(m => m.id); if (n.join() !== (terakhir[id] || ['-']).join()) { terakhir[id] = n; lokal.set('masuk', terakhir); } };

/* email menentukan jika keduanya diketahui. Jika tidak, komputer awan Muse yang dipakai, karena setiap akun punya satu */
const akunSama = (a, b) => !!a && !!b && (a.email && b.email ? a.email === b.email : (!!a.vm && a.vm === b.vm) || (!!a.reset && a.reset === b.reset));
/* susun ulang semua data dari snapshot terakhir */
let sem = lokal.get('sem', []);
export function sematkan(id) { sem = sem.includes(id) ? sem.filter(x => x !== id) : [...sem, id]; lokal.set('sem', sem); susun(); }
export function susun() {
  const s = D.snap; if (!s) return;
  const akun = s.accounts.filter(a => a.providerId === 'muse');
  D.AK = Object.fromEntries(akun.map((a, i) => { const n = namaAkun(a, i), k = kuota(a), keluar = a.authState === 'logged_out';
    return [a.uuid, { id: a.uuid, k: WARNA[i % 3], n, i: inisial(n), foto: a.avatarUrl?.startsWith('data:image/') ? a.avatarUrl : '', st: keluar ? 'habis' : k.habis ? 'limit' : 'ok', q: k.q, r: k.r, baru: keluar && !(s.cueDirectChats || []).some(c => c.accountUuid === a.uuid), oto: a.autoAlias }]; }));
  /* akun Muse yang masuk dua kali: yang belakangan menunjuk ke yang lebih dulu ada */
  akun.forEach((a, i) => { const t = D.TANDA?.[a.uuid]; const asal = t && akun.slice(0, i).find(b => akunSama(t, D.TANDA[b.uuid])); if (asal) D.AK[a.uuid].sama = asal.uuid; });
  const oto = new Map(D.OTO.flatMap(o => (o.pesan || []).map(id => [id, o.jam.replace(':', '.')])));
  const jobs = {}, isi = (kunci, l) => [...(lama[kunci] || []).filter(m => !l.some(x => x.id === m.id)), ...l].map(m => pesanUI(m, oto));
  const kerja = (id, l, or) => { const j = l.filter(m => m.role !== 'user' && BERJALAN.has(m.status)); if (j.length) jobs[id] = { or, on: [...new Set(j.filter(m => m.status !== 'queued').map(m => m.sender?.uuid).filter(Boolean))], h: Math.max(1, ...j.map(m => m.hopDepth || 1)), ids: j.map(m => m.id) }; if (jobs[id] && !jobs[id].on.length) jobs[id].on = [j[0].sender?.uuid].filter(Boolean); };
  const CH = [];
  for (const a of akun) {
    const c = (s.cueDirectChats || []).find(c => c.providerId === 'muse' && c.accountUuid === a.uuid), l = c?.messages || [], kunci = kunciDm(a.uuid, c?.activeTopicId);
    hitungBaru(a.uuid, l, kenal[a.uuid] || kenalAwal(a.uuid, l)); catatMasuk(a.uuid, l); kenal[a.uuid] = new Set([...(kenal[a.uuid] || []), ...l.map(m => m.id)]);
    kerja(a.uuid, l, [a.uuid]);
    CH.push({ id: a.uuid, k: 'dm', kunci, ms: isi(kunci, l), tj: c?.activeTopicTitle || null, un: un[a.uuid] || 0, pin: sem.includes(a.uuid), tl: (c?.archivedTopics || []).map(t => ({ id: t.id, t: teks(t.title, 'Topik lama'), kunci: kunciDm(a.uuid, t.id), jml: t.messages.length + (s.historyStarts?.[kunciDm(a.uuid, t.id)] || 0), d: tgl(t.updatedAtMs) })) });
  }
  for (const g of s.groupChats) {
    const mb = g.members.filter(m => m.providerId === 'muse' && D.AK[m.uuid]).map(m => m.uuid); if (!mb.length) continue;
    const kunci = kunciG(g.id, g.activeTopicId), l = g.messages;
    hitungBaru(g.id, l, kenal[g.id]); kenal[g.id] = new Set([...(kenal[g.id] || []), ...l.map(m => m.id)]);
    kerja(g.id, l, mb);
    CH.push({ id: g.id, k: 'g', n: g.name, mb, mode: MODE_DARI[g.workflowMode] || 'paralel', hop: g.maxRelayHops ?? 2, kom: g.commander?.uuid && mb.includes(g.commander.uuid) ? g.commander.uuid : mb[0], lihat: g.crossMemberContext !== false, kb: g.sharedContext || '', asli: g, kunci, ms: isi(kunci, l), tj: g.activeTopicTitle || null, un: un[g.id] || 0, pin: sem.includes(g.id), tl: (g.archivedTopics || []).map(t => ({ id: t.id, t: teks(t.title, 'Topik lama'), kunci: kunciG(g.id, t.id), jml: t.messages.length + (s.historyStarts?.[kunciG(g.id, t.id)] || 0), d: tgl(t.updatedAtMs) })) });
  }
  /* di mode estafet, tunjukkan ke siapa tugas diteruskan */
  for (const c of CH) if (c.k === 'g') c.ms.forEach((m, i) => { const n = c.ms[i + 1]; if (m.w !== 'me' && n?.tg === 'a2a_relay' && n.w && n.w !== m.w && !m.jln) { m.to = n.w; const rapi = t => t.replace(/[*`_.\s]/g, ''), b = m.x.split('\n'); if (b.length > 1 && rapi(b.at(-1)) === rapi('@' + D.AK[n.w]?.n)) m.x = b.slice(0, -1).join('\n').trim(); } });
  D.CH = CH; D.jobs = jobs;
  D.NOTE = (s.notes || []).map(n => Object.assign([n.title, n.content], { id: n.id, pinned: n.pinned, tags: n.tags || [], src: n.sourceLabel ? teks(n.sourceLabel, '') : null }));
  D.TPL = (s.promptTemplates || []).map(t => Object.assign([t.shortcut, t.content], { id: t.id, title: t.title }));
  const ada = new Set(CH.map(c => c.id)); for (const k of Object.keys(un)) if (!ada.has(k)) delete un[k];
  proses = new Set([...proses].filter(k => ada.has(k.split('|')[0])));
  lokal.set('un', un); lokal.set('proses', [...proses]);
}
export function terima(s) { if (!s?.accounts) return false; D.snap = s; susun(); return true; }

/* data khusus Kopdar: nada, latar belakang, otomasi */
const HASIL = { terkirim: 'Terkirim', gagal: 'Tidak terkirim', terlewat: 'Terlewat', menunggu: 'Menunggu' };
export function terimaKopdar(k) {
  if (!k) return;
  Object.assign(D, { nada: k.nada, nadaNama: k.nadaNama || '', latar: !!k.latar, statusAkun: k.statusAkun !== false, TANDA: k.penanda || {} });
  if (k.versi) { D.versi = k.versi; D.android = k.android; }
  D.OTO = (k.otomasi || []).map(o => { const s = o.status, alasan = s?.alasan ? teks(s.alasan, '') : ''; return { id: o.id, p: o.prompt, jam: o.jam, h: o.hari, ke: o.tujuan, jenis: o.jenis, susul: o.susul, on: o.aktif, pesan: o.pesan || [], bad: s ? s.hasil !== 'terkirim' : false, st: s ? s.hasil === 'menunggu' ? alasan || 'Menunggu' : `${HASIL[s.hasil]} ${tgl(s.waktuMs).toLowerCase()} ${pukul(s.waktuMs)}${alasan ? ': ' + alasan[0].toLowerCase() + alasan.slice(1) : ''}` : '' }; });
  susun();
}
export const otoKe = o => ({ id: o.id || '', prompt: o.p, jam: o.jam, hari: o.h, jenis: D.CH.find(c => c.id === o.ke)?.k === 'g' ? 'group' : o.jenis || 'direct', tujuan: o.ke, susul: o.susul, aktif: o.on });

/* hasil pencarian dan galeri dari seluruh riwayat */
export function dariKunci(p) {
  const b = p.split(':'), dm = b[0] === 'direct', id = dm ? b[2] : b[1], tp = (dm ? b.slice(3) : b.slice(2)).join(':');
  const c = D.CH.find(c => c.id === id); return c ? { c, tp: tp || (dm ? '' : 'utama') } : null;
}
export const temuanUI = l => l.map(t => { const o = dariKunci(t.pemilik); return o && { c: o.c, tp: o.tp, kunci: t.pemilik, m: { id: t.id, w: t.pengguna ? 'me' : t.dari || '', d: tgl(t.waktuMs), t: pukul(t.waktuMs), ms: t.waktuMs, x: bersih(t.teks), m: mediaUI(t.media) } }; }).filter(Boolean);

/* gambar dan video dari penyimpanan aplikasi */
const blob = new Map(), jalan = new Map(); let antre = [], sibuk = 0;
export const alamat = c => blob.get(c) || '';
export async function berkasMedia(c) { const r = await invoke('load_cached_media', { cacheFile: c }); return new Blob([Uint8Array.from(atob(r.dataBase64), x => x.charCodeAt(0))], { type: r.mimeType }); }
export function muatMedia(c) {
  if (blob.has(c)) return Promise.resolve(blob.get(c));
  if (jalan.has(c)) return jalan.get(c);
  const p = new Promise((ok, no) => { antre.push([c, ok, no]); lanjut(); }).finally(() => jalan.delete(c));
  jalan.set(c, p); return p;
}
async function lanjut() {
  if (sibuk >= 3 || !antre.length) return; sibuk++;
  const [c, ok, no] = antre.pop();
  try { const r = await invoke('load_cached_media', { cacheFile: c }), b = Uint8Array.from(atob(r.dataBase64), x => x.charCodeAt(0)), u = URL.createObjectURL(new Blob([b], { type: r.mimeType })); blob.set(c, u);
    if (blob.size > 120) { const pakai = new Set([...document.querySelectorAll('[data-c]')].map(e => e.dataset.c)); for (const [k, v] of blob) { if (blob.size <= 90) break; if (!pakai.has(k) && k !== c) { URL.revokeObjectURL(v); blob.delete(k); } } }
    ok(u);
  } catch (e) { no(e); } finally { sibuk--; lanjut(); }
}
