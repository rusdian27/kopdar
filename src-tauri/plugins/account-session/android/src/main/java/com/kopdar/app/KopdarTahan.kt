package com.kopdar.app

import android.app.Activity
import android.app.ActivityManager
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.Process
import kotlin.system.exitProcess

/**
 * Menahan proses Kopdar saat aplikasinya digeser dari daftar aplikasi terbuka, supaya estafet dan otomasi tetap jalan.
 *
 * Layar yang sudah ditutup tidak bisa dipakai lagi, jadi ketika Kopdar dibuka kembali prosesnya dimulai ulang.
 */
object KopdarTahan {
    @Volatile
    private var tertahan = false

    /** Penahanan hanya berguna jika layanan latar belakang menyala. Tanpa itu Android membekukan prosesnya. */
    fun perlu(context: Context): Boolean = KopdarJadwal.simpanan(context).getBoolean("latar", false)

    fun tahan() {
        tertahan = true
    }

    /** `true` jika proses ini sisa layar sebelumnya dan sedang diganti, sehingga pemanggil harus berhenti. */
    fun mulaiUlang(activity: Activity): Boolean {
        if (!tertahan) return false
        val ulang = Intent(activity, KopdarMulaiUlangActivity::class.java)
            .putExtra(KopdarMulaiUlangActivity.PROSES, Process.myPid())
            .putExtra(KopdarNotifikasi.EKSTRA_TUJUAN, activity.intent?.getStringExtra(KopdarNotifikasi.EKSTRA_TUJUAN))
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
        activity.startActivity(ulang)
        return true
    }
}

/** Berjalan di proses terpisah: menutup proses lama, lalu membuka Kopdar dari awal. */
class KopdarMulaiUlangActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val lama = intent.getIntExtra(PROSES, 0)
        if (lama > 0 && lama != Process.myPid()) Process.killProcess(lama)
        tunggu(lama, 60)
    }

    private fun tunggu(lama: Int, sisa: Int) {
        val hidup = getSystemService(ActivityManager::class.java)?.runningAppProcesses?.any { it.pid == lama } == true
        if (hidup && sisa > 0) {
            Handler(Looper.getMainLooper()).postDelayed({ tunggu(lama, sisa - 1) }, 50)
            return
        }
        packageManager.getLaunchIntentForPackage(packageName)?.let { buka ->
            intent.getStringExtra(KopdarNotifikasi.EKSTRA_TUJUAN)?.let { buka.putExtra(KopdarNotifikasi.EKSTRA_TUJUAN, it) }
            startActivity(buka.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK))
        }
        finish()
        Handler(Looper.getMainLooper()).postDelayed({ exitProcess(0) }, 500)
    }

    companion object {
        const val PROSES = "kopdar_proses"
    }
}
