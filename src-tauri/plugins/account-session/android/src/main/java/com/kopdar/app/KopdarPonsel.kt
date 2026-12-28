package com.kopdar.app

import android.app.Activity
import android.app.AlarmManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.content.SharedPreferences
import android.content.pm.ServiceInfo
import android.graphics.Insets
import android.media.AudioAttributes
import android.media.RingtoneManager
import android.net.Uri
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.os.SystemClock
import android.provider.Settings
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.webkit.WebView
import androidx.appcompat.app.AppCompatActivity
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import com.kopdar.app.session.R
import java.io.File
import java.util.Calendar
import java.util.Locale
import kotlin.concurrent.thread
import org.json.JSONArray

@InvokeArg
class TampilkanArgs {
    var id: Int = 0
    var judul: String = ""
    var teks: String = ""
    var target: String = ""
    var nada: String = "Bell"
    var berkas: String? = null
}

@InvokeArg
class AturLatarArgs {
    var latar: Boolean = false
    var jadwal: String = "[]"
}

@InvokeArg
class AturTemaArgs {
    var gelap: Boolean = false
}

@InvokeArg
class BukaPengaturanArgs {
    var jenis: String? = null
}

@InvokeArg
class BukaBerkasArgs {
    var sumber: String = ""
    var nama: String? = null
    var mime: String? = null
}

/** Notifikasi balasan. Android menyimpan nada pada saluran, jadi setiap nada punya saluran sendiri. */
internal object KopdarNotifikasi {
    const val EKSTRA_TUJUAN = "kopdar_tujuan"
    private const val AWALAN = "balasan_"
    private const val LATAR = "latar"

    private fun manajer(context: Context) = context.getSystemService(NotificationManager::class.java)

    private fun sumberNada(context: Context, nada: String, berkas: String?): Uri? = when (nada) {
        "Wood" -> mentah(context, R.raw.nada_wood)
        "Door" -> mentah(context, R.raw.nada_door)
        "Horn" -> mentah(context, R.raw.nada_horn)
        "Swipe" -> mentah(context, R.raw.nada_swipe)
        "Ball" -> mentah(context, R.raw.nada_ball)
        "ponsel" -> RingtoneManager.getDefaultUri(RingtoneManager.TYPE_NOTIFICATION)
        "kustom" -> berkas?.let(::File)?.takeIf { it.isFile }?.let { nadaKustom(context, it) }
            ?: mentah(context, R.raw.nada_bell)
        else -> mentah(context, R.raw.nada_bell)
    }

    private fun mentah(context: Context, id: Int): Uri = Uri.parse("android.resource://${context.packageName}/$id")

    /** Nada dibunyikan oleh sistem, jadi sistem perlu izin membaca berkasnya. */
    private fun nadaKustom(context: Context, berkas: File): Uri {
        val salinan = File(File(context.filesDir, "nada").apply { mkdirs() }, berkas.name)
        if (salinan.length() != berkas.length()) {
            salinan.parentFile?.listFiles()?.forEach { it.delete() }
            berkas.copyTo(salinan, overwrite = true)
        }
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.downloadprovider", salinan)
        for (paket in listOf("com.android.systemui", "android")) {
            runCatching { context.grantUriPermission(paket, uri, Intent.FLAG_GRANT_READ_URI_PERMISSION) }
        }
        return uri
    }

    private fun saluran(context: Context, nada: String, berkas: String?): String {
        val uri = sumberNada(context, nada, berkas)
        /* Nomor nada bawaan bisa bergeser setelah aplikasi diperbarui. Nomornya ikut di nama saluran
           supaya saluran dibuat ulang dan nadanya tidak tertukar. */
        val nomor = uri?.takeIf { it.scheme == "android.resource" }?.lastPathSegment.orEmpty()
        val id = AWALAN + (if (nada == "kustom") "kustom_" + (berkas?.let { File(it).name } ?: "") else nada.lowercase(Locale.ROOT)) +
            (if (nomor.isEmpty()) "" else "_$nomor")
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return id
        val nm = manajer(context)
        if (nm.getNotificationChannel(id) == null) {
            nm.notificationChannels.filter { it.id.startsWith(AWALAN) }.forEach { nm.deleteNotificationChannel(it.id) }
            nm.createNotificationChannel(
                NotificationChannel(id, "Balasan baru", NotificationManager.IMPORTANCE_HIGH).apply {
                    setSound(
                        uri,
                        AudioAttributes.Builder()
                            .setUsage(AudioAttributes.USAGE_NOTIFICATION)
                            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                            .build(),
                    )
                    enableVibration(true)
                },
            )
        }
        return id
    }

    private fun pembuat(context: Context, saluran: String): Notification.Builder =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            Notification.Builder(context, saluran)
        } else {
            @Suppress("DEPRECATION")
            Notification.Builder(context)
        }

    private fun bukaAplikasi(context: Context, kode: Int, target: String): PendingIntent {
        val intent = (context.packageManager.getLaunchIntentForPackage(context.packageName) ?: Intent()).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
            if (target.isNotEmpty()) putExtra(EKSTRA_TUJUAN, target)
        }
        return PendingIntent.getActivity(
            context, kode, intent, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
    }

    fun tampilkan(context: Context, id: Int, judul: String, teks: String, target: String, nada: String, berkas: String?) {
        val notifikasi = pembuat(context, saluran(context, nada, berkas))
            .setSmallIcon(R.drawable.ic_kopdar_notif)
            .setColor(0xFF1556E8.toInt())
            .setContentTitle(judul)
            .setContentText(teks)
            .setStyle(Notification.BigTextStyle().bigText(teks))
            .setAutoCancel(true)
            .setContentIntent(bukaAplikasi(context, id, target))
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) {
            @Suppress("DEPRECATION")
            notifikasi.setSound(sumberNada(context, nada, berkas)).setPriority(Notification.PRIORITY_HIGH)
        }
        manajer(context).notify(id, notifikasi.build())
    }

    fun latar(context: Context, teks: String): Notification {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            manajer(context).createNotificationChannel(
                NotificationChannel(LATAR, "Latar belakang", NotificationManager.IMPORTANCE_LOW).apply {
                    setShowBadge(false)
                },
            )
        }
        return pembuat(context, LATAR)
            .setSmallIcon(R.drawable.ic_kopdar_notif)
            .setColor(0xFF1556E8.toInt())
            .setContentTitle("Kopdar aktif di latar belakang")
            .setContentText(teks)
            .setOngoing(true)
            .setContentIntent(bukaAplikasi(context, 1, ""))
            .build()
    }
}

/** Alarm jadwal otomasi. Pengirimannya tetap dilakukan Kopdar, alarm hanya membangunkan ponsel tepat waktu. */
internal object KopdarJadwal {
    private const val KODE_ALARM = 7301
    private const val KODE_PESAN = 7303
    private const val JEDA_PESAN = 15 * 60_000L
    const val PERIKSA_PESAN = "com.kopdar.app.PERIKSA_PESAN"

    /** `true` selama Kopdar berjalan dan bisa mengirim sendiri. */
    @Volatile
    var berjalan = false

    /** `true` selama layar Kopdar terlihat. */
    @Volatile
    var terlihat = false

    fun simpanan(context: Context): SharedPreferences =
        context.applicationContext.getSharedPreferences("kopdar_latar", Context.MODE_PRIVATE)

    /** Waktu jadwal berikutnya, atau `null` jika tidak ada jadwal aktif. */
    fun berikutnya(jadwal: String, sekarang: Calendar): Calendar? {
        val daftar = runCatching { JSONArray(jadwal) }.getOrNull() ?: return null
        var terdekat: Calendar? = null
        for (i in 0 until daftar.length()) {
            val item = daftar.optJSONObject(i) ?: continue
            val jam = item.optString("jam").split(":").mapNotNull { it.toIntOrNull() }
            val hari = item.optJSONArray("hari") ?: continue
            if (jam.size != 2) continue
            val pilihan = (0 until hari.length()).map { hari.optInt(it, -1) }.toSet()
            for (tambah in 0..7) {
                val waktu = (sekarang.clone() as Calendar).apply {
                    add(Calendar.DAY_OF_YEAR, tambah)
                    set(Calendar.HOUR_OF_DAY, jam[0])
                    set(Calendar.MINUTE, jam[1])
                    set(Calendar.SECOND, 0)
                    set(Calendar.MILLISECOND, 0)
                }
                // Calendar: Minggu = 1. Kopdar: Senin = 0.
                val ke = (waktu.get(Calendar.DAY_OF_WEEK) + 5) % 7
                if (ke !in pilihan || !waktu.after(sekarang)) continue
                if (terdekat == null || waktu.before(terdekat)) terdekat = waktu
                break
            }
        }
        return terdekat
    }

    fun teksBerikutnya(context: Context): String {
        val waktu = berikutnya(simpanan(context).getString("jadwal", "[]") ?: "[]", Calendar.getInstance())
            ?: return "Pesan dari Muse diperiksa berkala"
        return String.format(
            Locale.ROOT, "Otomasi berikutnya pukul %02d.%02d", waktu.get(Calendar.HOUR_OF_DAY), waktu.get(Calendar.MINUTE),
        )
    }

    fun pasang(context: Context) {
        val alarm = context.getSystemService(AlarmManager::class.java) ?: return
        val tanda = PendingIntent.getBroadcast(
            context, KODE_ALARM, Intent(context, KopdarAlarmReceiver::class.java),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        alarm.cancel(tanda)
        val data = simpanan(context)
        val waktu = berikutnya(data.getString("jadwal", "[]") ?: "[]", Calendar.getInstance()) ?: return
        val tepat = Build.VERSION.SDK_INT < Build.VERSION_CODES.S || alarm.canScheduleExactAlarms()
        if (tepat) {
            alarm.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, waktu.timeInMillis, tanda)
        } else {
            alarm.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, waktu.timeInMillis, tanda)
        }
    }

    /**
     * Bangunkan ponsel secara berkala supaya pesan dari Muse bisa diperiksa. Waktunya tidak perlu tepat, jadi Android
     * boleh menggabungkannya dengan tugas lain untuk menghemat baterai.
     */
    fun pasangPesan(context: Context) {
        val alarm = context.getSystemService(AlarmManager::class.java) ?: return
        val tanda = PendingIntent.getBroadcast(
            context, KODE_PESAN, Intent(context, KopdarAlarmReceiver::class.java).setAction(PERIKSA_PESAN),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        alarm.cancel(tanda)
        if (!berjalan || !simpanan(context).getBoolean("latar", false)) return
        alarm.setAndAllowWhileIdle(AlarmManager.ELAPSED_REALTIME_WAKEUP, SystemClock.elapsedRealtime() + JEDA_PESAN, tanda)
    }

    /** Cukup untuk satu pemeriksaan semua akun. */
    fun jagaPemeriksaan(context: Context) {
        val daya = context.applicationContext.getSystemService(PowerManager::class.java) ?: return
        daya.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "Kopdar:pesan").acquire(75_000L)
    }

    /** Jaga prosesor tetap menyala sebentar supaya pengiriman dan balasannya selesai. */
    fun jagaMenyala(context: Context) {
        val daya = context.applicationContext.getSystemService(PowerManager::class.java) ?: return
        daya.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "Kopdar:otomasi").acquire(3 * 60_000L)
    }

    private var kunciBalasan: PowerManager.WakeLock? = null

    /** Satu kunci untuk semua balasan yang ditunggu. Waktunya diperpanjang setiap giliran dimulai. */
    @Synchronized
    fun jagaBalasan(context: Context) {
        val daya = context.applicationContext.getSystemService(PowerManager::class.java) ?: return
        val kunci = kunciBalasan ?: daya.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "Kopdar:balasan")
            .apply { setReferenceCounted(false) }.also { kunciBalasan = it }
        kunci.acquire(10 * 60_000L)
    }

    fun layanan(context: Context, nyala: Boolean) {
        val intent = Intent(context, KopdarLatarService::class.java)
        if (!nyala) {
            context.stopService(intent)
        } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            context.startForegroundService(intent)
        } else {
            context.startService(intent)
        }
    }
}

class KopdarAlarmReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action == KopdarJadwal.PERIKSA_PESAN) {
            // Pemeriksaannya dilakukan Kopdar begitu prosesornya bangun. Jika Kopdar sudah mati, alarmnya berhenti sendiri.
            KopdarJadwal.pasangPesan(context)
            if (KopdarJadwal.berjalan && !KopdarJadwal.terlihat) KopdarJadwal.jagaPemeriksaan(context)
            return
        }
        KopdarJadwal.pasang(context)
        // Tanpa layanan latar belakang, Android membekukan Kopdar begitu layarnya ditutup.
        val latar = KopdarJadwal.simpanan(context).getBoolean("latar", false)
        if (KopdarJadwal.berjalan && (latar || KopdarJadwal.terlihat)) {
            KopdarJadwal.jagaMenyala(context)
            return
        }
        KopdarNotifikasi.tampilkan(
            context, 7302, "Prompt terjadwal", "Ketuk untuk membuka Kopdar dan mengirim prompt.", "otomasi",
            KopdarJadwal.simpanan(context).getString("nada", "Bell") ?: "Bell",
            KopdarJadwal.simpanan(context).getString("berkas", null),
        )
    }
}

/** Alarm hilang saat ponsel dimulai ulang, jam diubah, atau aplikasi diperbarui, jadi dipasang kembali di sini. */
class KopdarBootReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        when (intent.action) {
            Intent.ACTION_BOOT_COMPLETED, Intent.ACTION_MY_PACKAGE_REPLACED,
            Intent.ACTION_TIME_CHANGED, Intent.ACTION_TIMEZONE_CHANGED -> KopdarJadwal.pasang(context)
        }
    }
}

/** Menjaga Kopdar tetap berjalan setelah pengguna berpindah ke aplikasi lain. */
class KopdarLatarService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val notifikasi = KopdarNotifikasi.latar(this, KopdarJadwal.teksBerikutnya(this))
        try {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
                startForeground(7300, notifikasi, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
            } else {
                startForeground(7300, notifikasi)
            }
        } catch (_: Exception) {
            stopSelf()
        }
        return START_NOT_STICKY
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        // Kopdar digeser dari daftar aplikasi. Selama latar belakang aktif, prosesnya ditahan oleh KopdarTahan.
        if (KopdarJadwal.berjalan && KopdarTahan.perlu(this)) return
        // Jadwal berikutnya diingatkan lewat notifikasi alarm.
        KopdarJadwal.berjalan = false
        stopSelf()
    }
}

@TauriPlugin
class KopdarPlugin(private val activity: Activity) : Plugin(activity) {
    @Volatile
    private var tujuan: String = ""

    override fun load(webView: WebView) {
        KopdarJadwal.berjalan = true
        ambilTujuan(activity.intent)
        kabariTepi(webView)
    }

    override fun onNewIntent(intent: Intent) {
        ambilTujuan(intent)
    }

    override fun onResume(activity: AppCompatActivity) {
        KopdarJadwal.terlihat = true
    }

    override fun onStop(activity: AppCompatActivity) {
        KopdarJadwal.terlihat = false
    }

    override fun onDestroy(activity: AppCompatActivity) {
        if (activity === this.activity && !activity.isChangingConfigurations) KopdarJadwal.berjalan = false
    }

    private fun ambilTujuan(intent: Intent?) {
        val nilai = intent?.getStringExtra(KopdarNotifikasi.EKSTRA_TUJUAN) ?: return
        intent.removeExtra(KopdarNotifikasi.EKSTRA_TUJUAN)
        tujuan = nilai
    }

    /** Tinggi bilah status, bilah navigasi, dan papan ketik dalam piksel CSS. */
    @Volatile
    private var tepi = floatArrayOf(0f, 0f, 0f)

    /** Kirim ukuran tepi layar ke tampilan supaya isinya tidak tertutup. */
    private fun kabariTepi(webView: WebView) {
        activity.runOnUiThread {
            webView.setOnApplyWindowInsetsListener { v, insets ->
                val skala = v.resources.displayMetrics.density
                tepi = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    val bilah = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
                    floatArrayOf(
                        bilah.top / skala, bilah.bottom / skala, insets.getInsets(WindowInsets.Type.ime()).bottom / skala,
                    )
                } else {
                    @Suppress("DEPRECATION")
                    val bawah = insets.systemWindowInsetBottom
                    @Suppress("DEPRECATION")
                    val tetap = insets.stableInsetBottom
                    @Suppress("DEPRECATION")
                    floatArrayOf(
                        insets.systemWindowInsetTop / skala, minOf(bawah, tetap) / skala,
                        if (bawah > tetap) bawah / skala else 0f,
                    )
                }
                webView.evaluateJavascript(
                    "window.__kopdarTepi&&window.__kopdarTepi(${tepi[0]},${tepi[1]},${tepi[2]})", null,
                )
                // Papan ketik diurus oleh tampilan lewat __kopdarTepi. Kalau WebView ikut mengurusnya
                // (sejak versi 139), halaman bergeser dua kali dan isian bisa tertutup.
                val sisa = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                    WindowInsets.Builder(insets).setInsets(WindowInsets.Type.ime(), Insets.NONE).build()
                } else {
                    insets
                }
                v.onApplyWindowInsets(sisa)
            }
            webView.requestApplyInsets()
        }
    }

    /** Warna ikon bilah status mengikuti tema Kopdar, bukan tema ponsel. */
    @Command
    fun aturTema(invoke: Invoke) {
        val gelap = invoke.parseArgs(AturTemaArgs::class.java).gelap
        KopdarWarna.simpan(activity, gelap)
        activity.runOnUiThread {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                val terang = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or
                    WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
                activity.window.insetsController?.setSystemBarsAppearance(if (gelap) 0 else terang, terang)
            } else {
                @Suppress("DEPRECATION")
                activity.window.decorView.apply {
                    val terang = View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR or
                        (if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR else 0)
                    systemUiVisibility = if (gelap) systemUiVisibility and terang.inv() else systemUiVisibility or terang
                }
            }
            invoke.resolve(JSObject())
        }
    }

    @Command
    fun tampilkan(invoke: Invoke) {
        val a = invoke.parseArgs(TampilkanArgs::class.java)
        try {
            KopdarJadwal.simpanan(activity).edit().putString("nada", a.nada).putString("berkas", a.berkas).apply()
            KopdarNotifikasi.tampilkan(activity.applicationContext, a.id, a.judul, a.teks, a.target, a.nada, a.berkas)
            invoke.resolve(JSObject())
        } catch (t: Throwable) {
            invoke.reject(t.message ?: "Notifikasi gagal ditampilkan.")
        }
    }

    @Command
    fun aturLatar(invoke: Invoke) {
        val a = invoke.parseArgs(AturLatarArgs::class.java)
        activity.runOnUiThread {
            try {
                KopdarJadwal.simpanan(activity).edit().putBoolean("latar", a.latar).putString("jadwal", a.jadwal).apply()
                KopdarJadwal.pasang(activity)
                KopdarJadwal.pasangPesan(activity)
                KopdarJadwal.layanan(activity, a.latar)
                invoke.resolve(JSObject())
            } catch (t: Throwable) {
                invoke.reject(t.message ?: "Latar belakang gagal diaktifkan.")
            }
        }
    }

    @Command
    fun status(invoke: Invoke) {
        val daya = activity.getSystemService(PowerManager::class.java)
        val nm = activity.getSystemService(NotificationManager::class.java)
        invoke.resolve(
            JSObject().apply {
                put("bateraiBebas", daya?.isIgnoringBatteryOptimizations(activity.packageName) == true)
                put("notifikasi", nm?.areNotificationsEnabled() == true)
                put("tepi", JSArray().apply { tepi.forEach { put(it.toDouble()) } })
                put("merek", (Build.MANUFACTURER ?: "").lowercase(Locale.ROOT))
            },
        )
    }

    @Command
    fun tujuan(invoke: Invoke) {
        val nilai = tujuan
        tujuan = ""
        invoke.resolve(JSObject().apply { put("tujuan", nilai) })
    }

    /** Balasan sedang ditunggu: prosesor dijaga tetap menyala walau layarnya mati. */
    @Command
    fun jaga(invoke: Invoke) {
        if (KopdarTahan.perlu(activity)) KopdarJadwal.jagaBalasan(activity)
        invoke.resolve(JSObject())
    }

    @Command
    fun batalUnduh(invoke: Invoke) {
        AccountSessionPlugin.batalkanUnduhan = true
        invoke.resolve(JSObject())
    }

    @Command
    fun bukaPengaturan(invoke: Invoke) {
        val jenis = invoke.parseArgs(BukaPengaturanArgs::class.java).jenis
        val paket = Uri.parse("package:${activity.packageName}")
        val aplikasi = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, paket)
        val intent = when (jenis) {
            "baterai" -> Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, paket)
            "notifikasi" -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, activity.packageName)
            } else {
                aplikasi
            }
            else -> aplikasi
        }
        activity.runOnUiThread {
            try {
                runCatching { activity.startActivity(intent) }.getOrElse { activity.startActivity(aplikasi) }
                invoke.resolve(JSObject())
            } catch (t: Throwable) {
                invoke.reject("Pengaturan tidak dapat dibuka.")
            }
        }
    }

    /** Salin media ke folder berbagi lalu buka dengan aplikasi yang sesuai. */
    @Command
    fun bukaBerkas(invoke: Invoke) {
        val a = invoke.parseArgs(BukaBerkasArgs::class.java)
        thread(name = "kopdar-buka-berkas") {
            try {
                val sumber = File(a.sumber).canonicalFile
                val media = File(activity.applicationInfo.dataDir, "media_cache").canonicalFile
                require(sumber.parentFile == media && sumber.isFile) { "Berkas tidak ditemukan." }
                val nama = (a.nama ?: sumber.name).replace(Regex("""[/\\:*?"<>|\p{Cntrl}]"""), "_").trimStart('.')
                    .takeLast(120).ifEmpty { sumber.name }
                val folder = File(activity.cacheDir, "buka").apply { deleteRecursively(); mkdirs() }
                val salinan = File(folder, nama)
                sumber.copyTo(salinan, overwrite = true)
                val uri = FileProvider.getUriForFile(activity, "${activity.packageName}.downloadprovider", salinan)
                val mime = a.mime?.takeIf { it.contains('/') } ?: "*/*"
                val intent = Intent(Intent.ACTION_VIEW).apply {
                    setDataAndType(uri, mime)
                    clipData = ClipData.newRawUri(nama, uri)
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
                activity.runOnUiThread {
                    try {
                        activity.startActivity(Intent.createChooser(intent, nama))
                        invoke.resolve(JSObject())
                    } catch (t: Throwable) {
                        invoke.reject("Tidak ada aplikasi yang dapat membuka berkas ini.")
                    }
                }
            } catch (t: Throwable) {
                invoke.reject(t.message ?: "Berkas gagal dibuka.")
            }
        }
    }
}
