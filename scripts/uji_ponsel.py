"""Jalankan Kopdar di emulator Android dan simpan tangkapan layarnya ke log.

Dipakai oleh .github/workflows/uji-ponsel.yml. Tidak masuk ke akun mana pun.
"""
import base64, json, os, re, subprocess, sys, time, urllib.request
import websocket
from io import BytesIO
from PIL import Image

APP = "com.kopdar.app"


def adb(*a, biner=False):
    h = subprocess.run(["adb", *a], capture_output=True, timeout=120)
    return h.stdout if biner else (h.stdout + h.stderr).decode("utf-8", "replace")


def sh(x):
    return adb("shell", x)


def foto(nama):
    try:
        im = Image.open(BytesIO(adb("exec-out", "screencap", "-p", biner=True))).convert("RGB")
    except Exception:  # sebagian image emulator tidak bisa memotret layar, jadi halamannya saja yang dipotret
        ws = websocket.create_connection(target("tauri.localhost"), suppress_origin=True, timeout=30)
        ws.send(json.dumps({"id": 1, "method": "Page.captureScreenshot"}))
        while (m := json.loads(ws.recv())).get("id") != 1:
            pass
        ws.close()
        im = Image.open(BytesIO(base64.b64decode(m["result"]["data"]))).convert("RGB")
    im.thumbnail((540, 1200))
    b = BytesIO()
    im.save(b, "JPEG", quality=72)
    d = base64.b64encode(b.getvalue()).decode()
    print(f"@@FOTO {nama} {len(d)}")
    for i in range(0, len(d), 4000):
        print(f"@@B {nama} {d[i:i + 4000]}")
    sys.stdout.flush()


def target(cocok):
    pid = sh(f"pidof {APP}").split()
    if not pid:
        raise RuntimeError("aplikasi tidak berjalan")
    adb("forward", "tcp:9222", f"localabstract:webview_devtools_remote_{pid[0]}")
    for t in json.load(urllib.request.urlopen("http://127.0.0.1:9222/json", timeout=10)):
        if t.get("type") == "page" and re.search(cocok, t["url"]):
            return t["webSocketDebuggerUrl"]
    raise RuntimeError(f"halaman {cocok} tidak ditemukan")


def js(kode, cocok="tauri.localhost"):
    ws = websocket.create_connection(target(cocok), suppress_origin=True, timeout=30)
    ws.send(json.dumps({"id": 1, "method": "Runtime.evaluate",
                        "params": {"expression": kode, "awaitPromise": True, "returnByValue": True, "userGesture": True}}))
    while True:
        m = json.loads(ws.recv())
        if m.get("id") == 1:
            ws.close()
            h = m["result"]
            if "exceptionDetails" in h:
                return "GALAT " + json.dumps(h["exceptionDetails"])[:600]
            return h["result"].get("value")


def klik(a, tunggu=1.0):
    h = js(f"(()=>{{const e=document.querySelector('{a}');if(!e)return 'TIDAK ADA {a}'.replace(/\"/g,'');e.click();return 'ok'}})()")
    print("klik", a, h)
    time.sleep(tunggu)


def ketuk(teks):
    """Ketuk elemen native berdasarkan teks atau labelnya."""
    sh("uiautomator dump /sdcard/u.xml")
    x = sh("cat /sdcard/u.xml")
    m = re.search(rf'(?:text|content-desc)="{re.escape(teks)}"[^>]*?bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]"', x)
    print("ketuk", teks, bool(m))
    if m:
        a, b, c, d = map(int, m.groups())
        sh(f"input tap {(a + c) // 2} {(b + d) // 2}")


def langkah(nama, f):
    try:
        f()
    except Exception as e:  # satu langkah gagal tidak menghentikan langkah lain
        print("@@RUSAK", nama, repr(e)[:400])


def mulai():
    print(sh("dumpsys webviewupdate | grep -i 'Current WebView'"))
    sh(f"pm grant {APP} android.permission.POST_NOTIFICATIONS")
    sh("cmd overlay enable com.android.internal.systemui.navbar.threebutton"); time.sleep(5)
    for _ in range(5):  # image baru kadang memulai ulang sistemnya setelah menyala
        sh(f"monkey -p {APP} -c android.intent.category.LAUNCHER 1")
        time.sleep(20)
        if sh(f"pidof {APP}").strip().isdigit():
            break
    foto("01-awal")
    print("teks:", js("document.body.innerText.slice(0,200)"))


def tunggu_internet():
    for _ in range(30):
        if "1 received" in sh("ping -c 1 -W 2 muse.ai"):
            return
        time.sleep(2)
    print("internet emulator tidak siap")


def muse():
    tunggu_internet()
    klik("[data-a=plus]"); foto("02-tambah")
    klik("[data-a=tambah]"); foto("03-tambah-akun")
    klik("[data-a=webbuka]", .4); foto("04-membuka")
    time.sleep(22); foto("05-muse-terang")
    js("(()=>{const a=document.createElement('a');a.href=URL.createObjectURL(new Blob(['uji']));a.download='laporan-uji.txt';document.body.append(a);a.click()})()", "muse|meta")
    time.sleep(3); foto("06-unduhan")


def putus():
    sh("svc wifi disable"); sh("svc data disable"); time.sleep(4)
    ketuk("Muat ulang"); time.sleep(6); foto("07-putus")
    sh("svc wifi enable"); sh("svc data enable"); tunggu_internet()
    ketuk("Coba lagi"); time.sleep(12); foto("08-pulih")


def gelap():
    ketuk("Kembali ke Kopdar"); time.sleep(4); foto("09-kembali")
    js("location.hash='tampilan'"); time.sleep(1)
    klik('[data-a=tema][data-v=gelap]'); foto("10-tampilan-gelap")
    js("location.hash='saya'"); time.sleep(1); klik("[data-a=akunbuka]"); klik("[data-a=akun]"); foto("11-akun")
    klik("[data-a=masuk]", 20); foto("12-muse-gelap")
    ketuk("Kembali ke Kopdar"); time.sleep(3)


def otomasi():
    print("latar:", js("window.__TAURI_INTERNALS__.invoke('kopdar_atur',{latar:true}).then(x=>JSON.stringify(x))"))
    time.sleep(3)
    print("layanan:", sh(f"dumpsys activity services {APP} | grep -E 'ServiceRecord|isForeground' | head -6"))
    jam = sh("date -d @$(($(date +%s)+120)) +%H:%M").strip()
    print("jadwal", jam, js("""(async()=>{const I=__TAURI_INTERNALS__.invoke,s=await I('get_manager_state'),a=s.accounts.find(x=>x.providerId==='muse');
      return JSON.stringify(await I('kopdar_otomasi_simpan',{jadwal:{id:'',prompt:'Uji',jam:'%s',hari:[0,1,2,3,4,5,6],jenis:'direct',tujuan:a.uuid,aktif:true,susul:true}}))})()""" % jam))
    print("alarm:", sh(f"dumpsys alarm | grep -A3 {APP} | head -8"))
    js("location.hash='otomasi'"); time.sleep(1); foto("13-otomasi")
    sh("input keyevent 3"); sh("input keyevent 26"); time.sleep(170)
    sh("input keyevent 224"); sh("wm dismiss-keyguard"); time.sleep(2)
    print("proses hidup:", sh(f"pidof {APP}"))
    sh(f"monkey -p {APP} -c android.intent.category.LAUNCHER 1"); time.sleep(4); foto("14-setelah-jadwal")
    print("hasil:", js("window.__TAURI_INTERNALS__.invoke('kopdar_muat').then(x=>JSON.stringify(x.otomasi))"))
    print("notif:", js("window.__TAURI_INTERNALS__.invoke('test_reply_notification',{enablePopup:true,enableSound:true}).then(()=>'ok',e=>'GALAT '+e)"))
    time.sleep(2); sh("cmd statusbar expand-notifications"); time.sleep(2); foto("15-notifikasi")
    sh("cmd statusbar collapse")


def pembaruan():
    tunggu_internet()
    sh(f"appops set {APP} REQUEST_INSTALL_PACKAGES allow")
    js("location.hash='update'"); time.sleep(2)
    isi = "document.querySelector('#view').innerText.replace(/\\n+/g,' | ').slice(0,260)"
    if "tersedia" not in js(isi) and "siap" not in js(isi):
        klik("[data-a=upcek]", 8)
    print("PEMBARUAN cek:", js(isi)); foto("16-pembaruan")
    klik("[data-a=upunduh]", 2)
    for _ in range(60):
        t = js(isi)
        if "siap dipasang" in t or "gagal" in t:
            break
        time.sleep(3)
    print("PEMBARUAN unduh:", js(isi)); foto("17-terunduh")
    klik("[data-a=uppasang]"); klik("[data-a=uppasang2]", 8); foto("18-penginstal")
    print("PEMBARUAN layar:", sh("dumpsys activity activities | grep -m1 -i topResumedActivity"))
    sh("input keyevent 4"); time.sleep(2)


UKUR = """(()=>{const l=visualViewport,a=document.activeElement,k=e=>{if(!e)return null;const r=e.getBoundingClientRect();return [Math.round(r.top-l.offsetTop),Math.round(r.bottom-l.offsetTop)]};
  return JSON.stringify({dpr:devicePixelRatio,layar:innerHeight,terlihat:Math.round(l.height),geser:Math.round(l.offsetTop),kt:document.documentElement.style.getPropertyValue('--kt'),
    fokus:a.id||a.tagName,isian:k(a.matches('input,textarea')?a:null),kepala:k(document.querySelector('.sh header')||document.querySelector('.hd')),simpan:k(document.querySelector('.sh .bt.p'))})})()"""


def sentuh(pilih, tunggu=3.0):
    """Sentuhan jari sungguhan, supaya papan ketik keluar seperti di ponsel."""
    r = js(f"(()=>{{const e=document.querySelector('{pilih}');if(!e)return null;const r=e.getBoundingClientRect(),d=devicePixelRatio;return [Math.round((r.left+r.width/2)*d),Math.round((r.top-visualViewport.offsetTop+r.height/2)*d)]}})()")
    print("sentuh", pilih, r)
    if r:
        sh(f"input tap {r[0]} {r[1]}")
    time.sleep(tunggu)


def periksa_ketik(nama):
    """Isian yang aktif dan judul layar harus terlihat utuh di atas papan ketik."""
    foto(nama)
    u = json.loads(js(UKUR))
    m = re.search(r"type=ime[^\n]*?frame=\[\d+,(\d+)\]\[\d+,(\d+)\][^\n]*visible=true", sh("dumpsys window InputMethod; dumpsys window"))
    batas = int(m[1]) / u["dpr"] if m else None
    lulus = bool(batas and u["isian"] and u["isian"][0] >= 0 and u["isian"][1] <= batas + 1 and u["kepala"] and u["kepala"][0] >= -1 and not u["geser"])
    print("KETIK", nama, "LULUS" if lulus else "GAGAL", "papan ketik mulai", batas, json.dumps(u))


def ketik():
    sh("settings put secure show_ime_with_hard_keyboard 1")
    js("location.hash='catatan'"); time.sleep(1.5)
    sentuh("[data-a=catbaru]"); periksa_ketik("20-catatan-baru")
    sh("input text Uji"); time.sleep(1); sh("input keyevent 4"); time.sleep(2); foto("21-catatan-tanpa-ketik")
    sentuh("#fi"); periksa_ketik("22-catatan-sentuh")
    js("document.querySelector('.sh [data-a=tutup]').click()"); time.sleep(1.5)
    js("location.hash='templat'"); time.sleep(1.5)
    sentuh("[data-a=tplbaru]"); periksa_ketik("23-prompt-baru")
    sentuh("#tp"); periksa_ketik("24-prompt-isi")
    js("document.querySelector('.sh [data-a=tutup]').click()"); time.sleep(1.5)


def ketikchat():
    adb("root"); time.sleep(4)  # halaman Muse dimatikan supaya tidak menutupi layar chat
    print("tanpa web:", sh(f"pm disable {APP}/{APP}.AccountWebActivity")); time.sleep(3)
    if not sh(f"pidof {APP}").strip():
        sh(f"monkey -p {APP} -c android.intent.category.LAUNCHER 1"); time.sleep(20)
    sh("settings put secure show_ime_with_hard_keyboard 1")
    print("akun:", js("window.__TAURI_INTERNALS__.invoke('add_account',{providerId:'muse',alias:'Uji'}).then(s=>{const a=s.accounts.find(x=>x.providerId==='muse');return a&&a.uuid},e=>'GALAT '+e)"))
    js("location.hash='chat';setTimeout(()=>location.reload(),300)"); time.sleep(8); foto("25-daftar")
    sentuh("#view .sc [data-a=buka]"); sentuh("#ta"); periksa_ketik("26-chat")


def tutup():
    """Digeser dari daftar aplikasi dengan latar belakang aktif: prosesnya tetap hidup, dan Kopdar bisa dibuka lagi."""
    inv = "window.__TAURI_INTERNALS__.invoke"
    def coba(nama, kode):  # halaman yang tidak tampil boleh dijeda Android, jadi tidak menjawab bukan kegagalan
        try:
            print(nama, js(kode))
        except Exception as e:
            print(nama, "tidak menjawab:", repr(e)[:80])
    def periksa(nama):
        coba(f"[{nama}] halaman:", "1+1")
        coba(f"[{nama}] rust:", f"{inv}('kopdar_muat').then(x=>x.latar)")
        coba(f"[{nama}] android:", f"{inv}('kopdar_ponsel',{{aksi:'status'}}).then(x=>JSON.stringify(x),e=>'GALAT '+e)")
    def geser():
        sh("input keyevent 3"); time.sleep(2)
        t = re.search(rf"Task\{{\S+ #(\d+)[^\n]*{re.escape(APP)}", sh("dumpsys activity activities"))
        print("geser", t and t[1], sh(f"am stack remove {t[1]}") if t else "TIDAK ADA")
        time.sleep(6)
        print("sisa layar:", sh(f"dumpsys activity activities | grep -c 'Hist.*{APP}'").strip())
    def buka():
        sh(f"monkey -p {APP} -c android.intent.category.LAUNCHER 1"); time.sleep(15)
    pid = lambda: sh(f"pidof {APP}").strip()
    lulus = lambda ok, *a: print("@@KETIK LULUS" if ok else "@@RUSAK", "tutup:", *a)
    sh(f"pm grant {APP} android.permission.POST_NOTIFICATIONS")
    print("latar:", js(f"{inv}('kopdar_atur',{{latar:true}}).then(x=>x.latar)")); time.sleep(3)
    cek = js(f"{inv}('kopdar_cek_akun',{{uuid:'x'}}).then(x=>JSON.stringify(x),e=>'GALAT '+e)")
    lulus(cek == "null", "pemeriksaan akun ganda diizinkan", cek)
    cek = js(f"{inv}('kopdar_ambil_masuk',{{uuid:null}}).then(x=>JSON.stringify(x),e=>'GALAT '+e)")
    lulus(cek == "0", "pengambilan pesan Muse diizinkan", cek)
    cek = js(f"{inv}('kopdar_ambil_media',{{grup:null,uuid:'x',pesan:'y'}}).then(x=>JSON.stringify(x),e=>'GALAT '+e)")
    lulus("tidak ditemukan" in str(cek), "pengambilan ulang video diizinkan", cek)
    sh("input keyevent 3"); time.sleep(4); periksa("Home")
    buka()
    jam = sh("date -d @$(($(date +%s)+150)) +%H:%M").strip()
    print("jadwal", jam, js("""(async()=>{const I=__TAURI_INTERNALS__.invoke,s=await I('get_manager_state'),a=s.accounts.find(x=>x.providerId==='muse');
      return JSON.stringify((await I('kopdar_otomasi_simpan',{jadwal:{id:'',prompt:'Uji tutup',jam:'%s',hari:[0,1,2,3,4,5,6],jenis:'direct',tujuan:a.uuid,aktif:true,susul:false}})).otomasi)})()""" % jam))
    awal = pid(); geser(); kini = pid()
    lulus(awal and awal == kini, "proses bertahan", awal, kini)
    print("layanan:", sh(f"dumpsys activity services {APP} | grep -E 'ServiceRecord|isForeground' | head -4"))
    periksa("digeser")
    sh("logcat -c"); time.sleep(170)
    kunci = sh("dumpsys power | grep Kopdar").strip()
    alarm = sh("dumpsys alarm | grep -A3 PERIKSA_PESAN | head -8")
    lulus("PERIKSA_PESAN" in alarm, "alarm pemeriksaan pesan terpasang", alarm)
    lulus("Kopdar:balasan" in kunci, "otomasi terkirim dan Android menjawab panggilan Rust", kunci)
    print("notifikasi:", sh(f"dumpsys notification --noredact | grep -E 'pkg={APP}|android.t(itle|ext)=' | head -12"))
    print("log:", sh("logcat -d | grep -iE 'tauri|kopdar|RustStdout' | tail -25"))
    buka(); baru = pid(); foto("30-buka-lagi")
    isi = js("document.querySelector('#view')?.innerText.slice(0,120)")
    lulus(baru and baru != kini and isi, "dibuka lagi", kini, baru, repr(isi))
    print("hasil otomasi:", js(f"{inv}('kopdar_muat').then(x=>JSON.stringify(x.otomasi))"))
    geser(); lulus(pid() == baru, "kedua kali", baru, pid())
    buka(); foto("31-buka-ketiga")
    print("latar mati:", js(f"{inv}('kopdar_atur',{{latar:false}}).then(x=>x.latar)")); time.sleep(3); geser()
    print("tanpa latar, proses:", repr(pid()))
    buka(); foto("32-tanpa-latar"); print("buka setelah mati:", repr(js("document.querySelector('#view')?.innerText.slice(0,60)")))


def pesan():
    """Kopdar digeser dan layarnya mati: alarm harus membangunkannya untuk memeriksa pesan Muse."""
    inv = "window.__TAURI_INTERNALS__.invoke"
    sh(f"pm grant {APP} android.permission.POST_NOTIFICATIONS")
    sh(f"dumpsys deviceidle whitelist +{APP}")
    print("latar:", js(f"{inv}('kopdar_atur',{{latar:true}}).then(x=>x.latar)")); time.sleep(3)
    pid = sh(f"pidof {APP}").strip()
    sh("input keyevent 3"); time.sleep(2)
    t = re.search(rf"Task\{{\S+ #(\d+)[^\n]*{re.escape(APP)}", sh("dumpsys activity activities"))
    print("geser", t and t[1], sh(f"am stack remove {t[1]}") if t else "TIDAK ADA")
    sh("logcat -G 8M"); sh("logcat -c")
    sh("dumpsys battery unplug"); sh("input keyevent 223"); time.sleep(5)
    print("tidur:", sh("dumpsys deviceidle force-idle"))
    for menit in range(1, 21):
        time.sleep(60)
        log = sh("logcat -d | grep 'pesan Muse diperiksa'").strip()
        if log:
            break
    print("daya:", sh("dumpsys power | grep Kopdar"))
    print("alarm:", sh("dumpsys alarm | grep -A4 PERIKSA_PESAN | head -12"))
    ok = bool(log) and sh(f"pidof {APP}").strip() == pid
    print("@@KETIK LULUS" if ok else "@@RUSAK", f"pesan: diperiksa setelah {menit} menit saat ponsel tidur", log[-200:])
    sh("dumpsys deviceidle unforce"); sh("dumpsys battery reset"); sh("input keyevent 224")


SEMUA = (("mulai", mulai), ("pembaruan", pembaruan), ("muse", muse), ("putus", putus), ("gelap", gelap), ("otomasi", otomasi), ("ketik", ketik), ("ketikchat", ketikchat), ("tutup", tutup), ("pesan", pesan))
PILIH = os.environ.get("LANGKAH", "").split()
for n, f in SEMUA:
    if PILIH and n not in PILIH:
        continue
    langkah(n, f)
print("== galat sistem")
print(sh("logcat -d -b crash | tail -60"))
