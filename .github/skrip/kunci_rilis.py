"""Hitung kunci tanda tangan APK dari secret KOPDAR_KUNCI.

Secret yang sama selalu menghasilkan kunci dan sertifikat yang sama, jadi tidak ada berkas
kunci yang perlu disimpan. Pakai: kunci_rilis.py FOLDER_TUJUAN
"""
import datetime, hashlib, os, pathlib, sys
from cryptography import x509
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec
from cryptography.x509.oid import NameOID

URUTAN = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551  # orde kurva P-256

rahasia = os.environ.get("KOPDAR_KUNCI", "").strip()
if len(rahasia) < 24 or len(set(rahasia)) < 8:
    sys.exit("::error::Secret KOPDAR_KUNCI belum diisi atau terlalu pendek (minimal 24 karakter acak)")

benih = hashlib.scrypt(rahasia.encode(), salt=b"com.kopdar.app/rilis/v1", n=2**17, r=8, p=1, maxmem=2**28, dklen=48)
kunci = ec.derive_private_key(int.from_bytes(benih, "big") % (URUTAN - 1) + 1, ec.SECP256R1())
nama = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, "Kopdar")])
sertifikat = (
    x509.CertificateBuilder().subject_name(nama).issuer_name(nama).public_key(kunci.public_key()).serial_number(1)
    .not_valid_before(datetime.datetime(2026, 1, 1)).not_valid_after(datetime.datetime(2076, 1, 1))
    .sign(kunci, hashes.SHA256(), ecdsa_deterministic=True)
)
tujuan = pathlib.Path(sys.argv[1])
tujuan.mkdir(parents=True, exist_ok=True, mode=0o700)
os.umask(0o077)
(tujuan / "kunci.pk8").write_bytes(kunci.private_bytes(
    serialization.Encoding.DER, serialization.PrivateFormat.PKCS8, serialization.NoEncryption()))
(tujuan / "sertifikat.pem").write_bytes(sertifikat.public_bytes(serialization.Encoding.PEM))
print("Sidik jari sertifikat:", sertifikat.fingerprint(hashes.SHA256()).hex())
