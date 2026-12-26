package com.kopdar.app

import android.animation.Animator
import android.animation.AnimatorListenerAdapter
import android.content.Context
import android.content.res.ColorStateList
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.RippleDrawable
import android.net.Uri
import android.text.SpannableStringBuilder
import android.text.Spanned
import android.text.TextUtils
import android.text.style.ForegroundColorSpan
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.view.animation.PathInterpolator
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import com.kopdar.app.session.R

/* Tampilan bawaan untuk halaman Muse. Nilainya sama dengan mobile/gaya.css. */

/** Warna Kopdar menurut tema yang dipilih di Saya > Tampilan. */
internal class KopdarWarna(val gelap: Boolean) {
    private fun w(terang: String, malam: String) = Color.parseColor(if (gelap) malam else terang)
    val dasar = w("#FFFFFF", "#101012")
    val isian = w("#F5F5F6", "#2F2F35")
    val tekan = w("#ECECEE", "#404048")
    val tinta = w("#0D0D0F", "#F4F4F6")
    val tinta2 = w("#55555C", "#C0C0C8")
    val tinta3 = w("#6B6B73", "#ADADB7")
    val garis = w("#E8E8EB", "#44444D")
    val aksen = w("#1556E8", "#7FA6FF")
    val aman = w("#13773F", "#4CC985")
    /* pita pemberitahuan memakai warna terbalik, seperti di dalam aplikasi */
    val galatPita = w("#FF8A7C", "#C42B1C")
    val amanPita = w("#4CC985", "#13773F")

    companion object {
        private const val BERKAS = "kopdar_tampilan"

        fun simpan(context: Context, gelap: Boolean) {
            context.applicationContext.getSharedPreferences(BERKAS, Context.MODE_PRIVATE)
                .edit().putBoolean("gelap", gelap).apply()
        }

        fun dari(context: Context): KopdarWarna {
            val sistem = context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK ==
                Configuration.UI_MODE_NIGHT_YES
            return KopdarWarna(
                context.applicationContext.getSharedPreferences(BERKAS, Context.MODE_PRIVATE).getBoolean("gelap", sistem),
            )
        }
    }
}

private val HALUS = PathInterpolator(.32f, .72f, 0f, 1f)

private fun View.dp(nilai: Float): Int =
    TypedValue.applyDimension(TypedValue.COMPLEX_UNIT_DIP, nilai, resources.displayMetrics).toInt()

private fun View.kotak(warna: Int, radius: Float) = GradientDrawable().apply {
    setColor(warna)
    cornerRadius = dp(radius).toFloat()
}

private fun TextView.gaya(ukuran: Float, warna: Int, tebal: Boolean = false) {
    setTextSize(TypedValue.COMPLEX_UNIT_SP, ukuran)
    setTextColor(warna)
    typeface = if (tebal) Typeface.create("sans-serif-medium", Typeface.NORMAL) else Typeface.DEFAULT
    includeFontPadding = false
}

private fun tombolIkon(context: Context, ikon: Int, label: String, warna: Int, tekan: Int, aksi: (ImageView) -> Unit) =
    ImageView(context).apply {
        setImageResource(ikon)
        imageTintList = ColorStateList.valueOf(warna)
        scaleType = ImageView.ScaleType.CENTER_INSIDE
        val ruang = dp(12f)
        setPadding(ruang, ruang, ruang, ruang)
        background = RippleDrawable(ColorStateList.valueOf(tekan), null, kotak(Color.WHITE, 14f))
        contentDescription = label
        isClickable = true
        isFocusable = true
        setOnClickListener { aksi(this) }
        layoutParams = LinearLayout.LayoutParams(dp(46f), dp(46f))
    }

/** Bilah atas: tutup, alamat halaman, muat ulang, dan garis proses. */
internal class KopdarBilah(
    context: Context,
    private val warna: KopdarWarna,
    tutupLabel: String,
    tutup: () -> Unit,
    ulangLabel: String? = null,
    ulang: (() -> Unit)? = null,
) : FrameLayout(context) {
    private val baris = LinearLayout(context)
    private val gembok = ImageView(context)
    private val teks = TextView(context)
    private val garis = View(context)
    private var tuju = 0f

    init {
        setBackgroundColor(warna.dasar)
        layoutParams = LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT)

        baris.gravity = Gravity.CENTER_VERTICAL
        baris.addView(tombolIkon(context, R.drawable.ic_kopdar_tutup, tutupLabel, warna.tinta, warna.tekan) { tutup() })

        val alamat = LinearLayout(context).apply {
            gravity = Gravity.CENTER
            background = kotak(warna.isian, 13f)
            setPadding(dp(12f), 0, dp(12f), 0)
            layoutParams = LinearLayout.LayoutParams(0, dp(42f), 1f).apply { setMargins(dp(4f), 0, dp(4f), 0) }
        }
        gembok.setImageResource(R.drawable.ic_kopdar_gembok)
        gembok.imageTintList = ColorStateList.valueOf(warna.aman)
        gembok.visibility = View.GONE
        gembok.layoutParams = LinearLayout.LayoutParams(dp(17f), dp(17f)).apply { marginEnd = dp(7f) }
        teks.gaya(15.5f, warna.tinta, true)
        teks.maxLines = 1
        teks.ellipsize = TextUtils.TruncateAt.END
        alamat.addView(gembok)
        alamat.addView(teks, LinearLayout.LayoutParams(WRAP_CONTENT, WRAP_CONTENT))
        baris.addView(alamat)

        if (ulang != null) {
            baris.addView(
                tombolIkon(context, R.drawable.ic_kopdar_ulang, ulangLabel.orEmpty(), warna.tinta, warna.tekan) {
                    it.animate().cancel()
                    it.rotation = 0f
                    it.animate().rotation(360f).setDuration(620).setInterpolator(HALUS).start()
                    ulang()
                },
            )
        } else {
            /* lebar yang sama di kanan supaya alamat tetap di tengah */
            baris.addView(View(context), LinearLayout.LayoutParams(dp(46f), 1))
        }
        addView(baris, LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        addView(View(context).apply { setBackgroundColor(warna.garis) }, LayoutParams(MATCH_PARENT, maxOf(1, dp(.8f)), Gravity.BOTTOM))

        garis.setBackgroundColor(warna.aksen)
        garis.pivotX = 0f
        garis.scaleX = 0f
        garis.alpha = 0f
        addView(garis, LayoutParams(MATCH_PARENT, dp(2.5f), Gravity.BOTTOM))
        tepi(0, 0, 0)
    }

    fun tepi(kiri: Int, atas: Int, kanan: Int) =
        baris.setPadding(kiri + dp(6f), atas + dp(6f), kanan + dp(6f), dp(7f))

    /** Tampilkan alamat yang benar-benar terbuka. Nama akun hanya pelengkap. */
    fun alamat(url: String?, akun: String = "") {
        val uri = url?.let(Uri::parse)
        val host = uri?.host.orEmpty().removePrefix("www.")
        gembok.visibility = if (host.isNotEmpty() && uri?.scheme.equals("https", true)) View.VISIBLE else View.GONE
        teks.text = SpannableStringBuilder(host).apply {
            if (akun.isNotBlank()) {
                val awal = length
                append("  ").append(akun)
                setSpan(ForegroundColorSpan(warna.tinta3), awal, length, Spanned.SPAN_EXCLUSIVE_EXCLUSIVE)
            }
        }
    }

    /** Garis proses 0 sampai 100. Hilang sendiri setelah penuh. */
    fun proses(persen: Int) {
        val baru = persen.coerceIn(0, 100) / 100f
        if (baru < tuju || garis.alpha == 0f) {
            if (baru >= 1f) return
            garis.animate().cancel()
            garis.scaleX = 0f
        }
        tuju = baru
        garis.pivotX = 0f
        garis.alpha = 1f
        garis.animate().setListener(null).cancel()
        garis.animate().scaleX(maxOf(baru, .08f)).alpha(1f).setStartDelay(0).setDuration(280).setInterpolator(HALUS)
            .setListener(object : AnimatorListenerAdapter() {
                private var batal = false
                override fun onAnimationCancel(animation: Animator) { batal = true }
                override fun onAnimationEnd(animation: Animator) {
                    if (batal || tuju < 1f) return
                    tuju = 0f
                    garis.animate().setListener(null).alpha(0f).setDuration(180).start()
                }
            }).start()
    }

    fun berhenti() {
        tuju = 0f
        garis.animate().setListener(null).cancel()
        garis.alpha = 0f
        garis.scaleX = 0f
    }
}

/** Layar pengganti saat halaman masih dibuka atau gagal dibuka. */
internal class KopdarKeadaan(context: Context, private val warna: KopdarWarna, tombolLabel: String, coba: () -> Unit) : LinearLayout(context) {
    private val ikon = ImageView(context)
    private val judul = TextView(context)
    private val isi = TextView(context)
    private val tombol = TextView(context)

    init {
        orientation = VERTICAL
        gravity = Gravity.CENTER
        setBackgroundColor(warna.dasar)
        setPadding(dp(32f), dp(24f), dp(32f), dp(72f))
        isClickable = true
        ikon.setImageResource(R.drawable.ic_kopdar_galat)
        ikon.imageTintList = ColorStateList.valueOf(warna.tinta2)
        addView(ikon, LayoutParams(dp(36f), dp(36f)).apply { bottomMargin = dp(12f) })
        judul.gravity = Gravity.CENTER
        addView(judul, LayoutParams(WRAP_CONTENT, WRAP_CONTENT))
        isi.gaya(15f, warna.tinta2)
        isi.gravity = Gravity.CENTER
        isi.setLineSpacing(0f, 1.18f)
        addView(isi, LayoutParams(WRAP_CONTENT, WRAP_CONTENT).apply { topMargin = dp(6f) })
        tombol.gaya(15.5f, warna.dasar, true)
        tombol.text = tombolLabel
        tombol.gravity = Gravity.CENTER
        tombol.setPadding(dp(22f), 0, dp(22f), 0)
        tombol.background = RippleDrawable(ColorStateList.valueOf(0x33808080), kotak(warna.tinta, 14f), null)
        tombol.isClickable = true
        tombol.isFocusable = true
        tombol.setOnClickListener { coba() }
        addView(tombol, LayoutParams(WRAP_CONTENT, dp(46f)).apply { topMargin = dp(18f) })
    }

    fun buka(teks: String) {
        ikon.visibility = View.GONE
        isi.visibility = View.GONE
        tombol.visibility = View.GONE
        judul.gaya(15f, warna.tinta3)
        judul.text = teks
        visibility = View.VISIBLE
    }

    fun gagal(teks: String, sebab: String) {
        ikon.visibility = View.VISIBLE
        isi.visibility = View.VISIBLE
        tombol.visibility = View.VISIBLE
        judul.gaya(17.5f, warna.tinta, true)
        judul.text = teks
        isi.text = sebab
        visibility = View.VISIBLE
    }

    fun sembunyi() { visibility = View.GONE }
}

/** Pita status unduhan di bawah layar, bergaya sama dengan pemberitahuan di dalam aplikasi. */
internal class KopdarPita(
    context: Context,
    private val warna: KopdarWarna,
    bukaLabel: String,
    folderLabel: String,
    tutupLabel: String,
    buka: () -> Unit,
    folder: () -> Unit,
    tutup: () -> Unit,
) : LinearLayout(context) {
    private val ikon = ImageView(context)
    private val teks = TextView(context)
    private val aksi = LinearLayout(context)
    private val tombolBuka = tombol(bukaLabel, buka)
    private val tombolFolder = tombol(folderLabel, folder)

    init {
        orientation = VERTICAL
        visibility = View.GONE
        background = kotak(warna.tinta, 16f)
        elevation = dp(8f).toFloat()
        isClickable = true
        val baris = LinearLayout(context).apply {
            gravity = Gravity.CENTER_VERTICAL
            setPadding(dp(15f), dp(3f), dp(3f), dp(3f))
        }
        baris.addView(ikon, LayoutParams(dp(20f), dp(20f)).apply { marginEnd = dp(10f) })
        teks.gaya(15f, warna.dasar)
        teks.setLineSpacing(0f, 1.12f)
        teks.maxLines = 3
        teks.ellipsize = TextUtils.TruncateAt.END
        teks.setPadding(0, dp(8f), 0, dp(8f))
        baris.addView(teks, LayoutParams(0, WRAP_CONTENT, 1f))
        baris.addView(tombolIkon(context, R.drawable.ic_kopdar_tutup, tutupLabel, warna.dasar, 0x33808080) { tutup() })
        addView(baris, LayoutParams(MATCH_PARENT, WRAP_CONTENT))
        aksi.setPadding(dp(35f), 0, dp(8f), dp(6f))
        aksi.addView(tombolBuka)
        aksi.addView(tombolFolder)
        addView(aksi, LayoutParams(MATCH_PARENT, WRAP_CONTENT))
    }

    private fun tombol(label: String, klik: () -> Unit) = TextView(context).apply {
        gaya(15f, warna.dasar, true)
        text = label
        gravity = Gravity.CENTER
        setPadding(dp(10f), 0, dp(10f), 0)
        background = RippleDrawable(ColorStateList.valueOf(0x33808080), null, kotak(Color.WHITE, 11f))
        paintFlags = paintFlags or android.graphics.Paint.UNDERLINE_TEXT_FLAG
        isClickable = true
        isFocusable = true
        setOnClickListener { klik() }
        layoutParams = LayoutParams(WRAP_CONTENT, dp(42f))
    }

    fun tampil(pesan: String, galat: Boolean, bisaBuka: Boolean, adaFolder: Boolean) {
        teks.text = pesan
        ikon.setImageResource(if (galat) R.drawable.ic_kopdar_galat else R.drawable.ic_kopdar_selesai)
        ikon.imageTintList = ColorStateList.valueOf(if (galat) warna.galatPita else warna.amanPita)
        tombolBuka.visibility = if (bisaBuka) View.VISIBLE else View.GONE
        tombolFolder.visibility = if (adaFolder) View.VISIBLE else View.GONE
        aksi.visibility = if (bisaBuka || adaFolder) View.VISIBLE else View.GONE
        if (visibility != View.VISIBLE) {
            visibility = View.VISIBLE
            alpha = 0f
            translationY = dp(12f).toFloat()
            animate().alpha(1f).translationY(0f).setDuration(260).setInterpolator(HALUS).start()
        }
    }

    fun sembunyi() { visibility = View.GONE }
}
