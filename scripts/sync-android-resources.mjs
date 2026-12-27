import { cpSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";

const source = new URL("../src-tauri/icons/android/", import.meta.url);
const destination = new URL("../src-tauri/gen/android/app/src/main/res/", import.meta.url);
const configPath = new URL("../src-tauri/tauri.conf.json", import.meta.url);
const { productName } = JSON.parse(readFileSync(configPath, "utf8"));
const zhAppLabel = (productName || "Kopdar").replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;");
const enAppLabel = zhAppLabel;

cpSync(source, destination, { recursive: true });

const stringsPath = new URL("values/strings.xml", destination);
const strings = readFileSync(stringsPath, "utf8");
const replaceLabels = (xml, label) =>
  xml.replace(
    /(<string name="(?:app_name|main_activity_title)">)[^<]*(<\/string>)/g,
    (_match, openingTag, closingTag) => `${openingTag}"${label}"${closingTag}`,
  );

const defaultStrings = replaceLabels(strings, enAppLabel);
if (defaultStrings !== strings) {
  writeFileSync(stringsPath, defaultStrings);
}

const zhDir = new URL("values-zh/", destination);
mkdirSync(zhDir, { recursive: true });
const zhStringsPath = new URL("strings.xml", zhDir);
writeFileSync(zhStringsPath, replaceLabels(strings, zhAppLabel));

/* Layar utama Kopdar. Saat ditutup dengan latar belakang aktif, WebView dan jembatannya dipertahankan:
   Tauri menganggap layarnya hanya sedang berganti konfigurasi, jadi prosesnya tidak keluar. */
writeFileSync(
  new URL("../src-tauri/gen/android/app/src/main/java/com/kopdar/app/MainActivity.kt", import.meta.url),
  `package com.kopdar.app

import android.os.Bundle
import android.os.Process
import androidx.activity.enableEdgeToEdge
import kotlin.system.exitProcess

class MainActivity : TauriActivity() {
    private var ditahan = false

    override fun onCreate(savedInstanceState: Bundle?) {
        if (KopdarTahan.mulaiUlang(this)) {
            Process.killProcess(Process.myPid())
            exitProcess(0)
        }
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
    }

    override fun onDestroy() {
        if (!super.isChangingConfigurations() && KopdarTahan.perlu(this)) {
            ditahan = true
            KopdarTahan.tahan()
        }
        super.onDestroy()
    }

    override fun isChangingConfigurations(): Boolean = ditahan || super.isChangingConfigurations()
}
`,
);
