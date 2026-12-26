/** Penghubung tampilan ponsel dengan backend Kopdar. */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { setLanguage, tBackend } from "../src/i18n";

setLanguage("id");

const MANDARIN = /[\u4e00-\u9fff]/;

/** Terjemahkan teks backend. Teks yang belum punya terjemahan diganti `cadangan`. */
export function teks(sumber: unknown, cadangan = "Terjadi kesalahan. Coba lagi."): string {
  const asal = sumber instanceof Error ? sumber.message : String(sumber ?? "");
  const hasil = tBackend(asal.trim());
  if (/cookie/i.test(hasil)) return "Sesi akun tidak terbaca. Masuk lagi untuk melanjutkan.";
  return MANDARIN.test(hasil) ? cadangan : hasil;
}

export { invoke, listen };
