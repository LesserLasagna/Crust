"""Pure-Python ephemeral NIST P-256 X.509 fixture for offline broker TLS tests."""

import base64
from datetime import datetime, timedelta, timezone
import hashlib
import secrets


_P = 0xFFFFFFFF00000001000000000000000000000000FFFFFFFFFFFFFFFFFFFFFFFF
_A = _P - 3
_N = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551
_G = (
    0x6B17D1F2E12C4247F8BCE6E563A440F277037D812DEB33A0F4A13945D898C296,
    0x4FE342E2FE1A7F9B8EE7EB4A7C0F9E162BCE33576B315ECECBB6406837BF51F5,
)


def _add(p1, p2):
    if p1 is None:
        return p2
    if p2 is None:
        return p1
    x1, y1 = p1
    x2, y2 = p2
    if x1 == x2:
        if (y1 + y2) % _P == 0:
            return None
        slope = ((3 * x1 * x1 + _A) * pow((2 * y1) % _P, _P - 2, _P)) % _P
    else:
        slope = ((y2 - y1) * pow((x2 - x1) % _P, _P - 2, _P)) % _P
    x3 = (slope * slope - x1 - x2) % _P
    return x3, (slope * (x1 - x3) - y1) % _P


def _mul(k, point=_G):
    result = None
    addend = point
    while k:
        if k & 1:
            result = _add(result, addend)
        addend = _add(addend, addend)
        k >>= 1
    return result


def _gen_key():
    d = 1 + secrets.randbelow(_N - 1)
    x, y = _mul(d)
    return d, b"\x04" + x.to_bytes(32, "big") + y.to_bytes(32, "big")


def _tlv(tag, body):
    n = len(body)
    if n < 0x80:
        length = bytes([n])
    else:
        enc = n.to_bytes((n.bit_length() + 7) // 8, "big")
        length = bytes([0x80 | len(enc)]) + enc
    return bytes([tag]) + length + body


def _int(value):
    size = max(1, (value.bit_length() + 8) // 8)
    raw = value.to_bytes(size, "big")
    while len(raw) > 1 and raw[0] == 0 and not (raw[1] & 0x80):
        raw = raw[1:]
    return _tlv(0x02, raw)


def _oid(*arcs):
    out = bytearray([40 * arcs[0] + arcs[1]])
    for arc in arcs[2:]:
        chunks = [arc & 0x7F]
        arc >>= 7
        while arc:
            chunks.append((arc & 0x7F) | 0x80)
            arc >>= 7
        out.extend(reversed(chunks))
    return _tlv(0x06, bytes(out))


def _seq(*parts):
    return _tlv(0x30, b"".join(parts))


def _set(*parts):
    return _tlv(0x31, b"".join(parts))


def _bitstr(data, unused=0):
    return _tlv(0x03, bytes([unused]) + data)


def _octets(data):
    return _tlv(0x04, data)


def _cn(name):
    return _seq(_set(_seq(_oid(2, 5, 4, 3), _tlv(0x0C, name.encode("utf-8")))))


def _utc(dt):
    return _tlv(0x17, dt.strftime("%y%m%d%H%M%SZ").encode("ascii"))


def _ext(oid_bytes, value, critical=False):
    parts = [oid_bytes]
    if critical:
        parts.append(_tlv(0x01, b"\xff"))
    parts.append(_octets(value))
    return _seq(*parts)


def _sign_ecdsa_sha256(private_d, tbs):
    digest = int.from_bytes(hashlib.sha256(tbs).digest(), "big")
    while True:
        k = 1 + secrets.randbelow(_N - 1)
        r = _mul(k)[0] % _N
        if r == 0:
            continue
        s = (pow(k, _N - 2, _N) * (digest + r * private_d)) % _N
        if s != 0:
            return _seq(_int(r), _int(s))


def _pem(label, der):
    b64 = base64.encodebytes(der).decode("ascii")
    return f"-----BEGIN {label}-----\n{b64}-----END {label}-----\n"


def _pkcs8_pem(private_d, pub_bytes):
    alg = _seq(_oid(1, 2, 840, 10045, 2, 1), _oid(1, 2, 840, 10045, 3, 1, 7))
    ec_priv = _seq(
        _int(1),
        _octets(private_d.to_bytes(32, "big")),
        _tlv(0xA1, _bitstr(pub_bytes)),
    )
    der = _seq(_int(0), alg, _octets(ec_priv))
    return _pem("PRIVATE KEY", der)


def _cert_pem(subject_cn, issuer_cn, pub_bytes, signer_d, extensions):
    now = datetime.now(timezone.utc)
    sig_alg = _seq(_oid(1, 2, 840, 10045, 4, 3, 2))
    spki = _seq(_seq(_oid(1, 2, 840, 10045, 2, 1), _oid(1, 2, 840, 10045, 3, 1, 7)), _bitstr(pub_bytes))
    tbs = _seq(
        _tlv(0xA0, _int(2)),  # v3
        _int(1 + secrets.randbits(63)),
        sig_alg,
        _cn(issuer_cn),
        _seq(_utc(now - timedelta(minutes=5)), _utc(now + timedelta(days=1))),
        _cn(subject_cn),
        spki,
        _tlv(0xA3, _seq(*extensions)),
    )
    sig = _sign_ecdsa_sha256(signer_d, tbs)
    return _pem("CERTIFICATE", _seq(tbs, sig_alg, _bitstr(sig)))


def mint_test_pki(dns_names):
    """Return (ca_pem, server_pem, server_key_pem) strings for the given DNS SANs."""
    ca_d, ca_pub = _gen_key()
    srv_d, srv_pub = _gen_key()
    ca_cn = "Crust Factory Ephemeral Broker CA"
    ca_ski = hashlib.sha256(ca_pub).digest()[:20]
    srv_ski = hashlib.sha256(srv_pub).digest()[:20]
    ca_exts = [
        _ext(_oid(2, 5, 29, 19), _seq(_tlv(0x01, b"\xff"), _int(0)), critical=True),
        _ext(_oid(2, 5, 29, 15), _bitstr(b"\x06", unused=1), critical=True),
        _ext(_oid(2, 5, 29, 14), _octets(ca_ski)),
        _ext(_oid(2, 5, 29, 35), _seq(_tlv(0x80, ca_ski))),
    ]
    srv_exts = [
        _ext(_oid(2, 5, 29, 19), _seq(), critical=True),
        _ext(_oid(2, 5, 29, 15), _bitstr(b"\x80", unused=7), critical=True),
        _ext(_oid(2, 5, 29, 37), _seq(_oid(1, 3, 6, 1, 5, 5, 7, 3, 1))),
        _ext(_oid(2, 5, 29, 14), _octets(srv_ski)),
        _ext(_oid(2, 5, 29, 35), _seq(_tlv(0x80, ca_ski))),
        _ext(_oid(2, 5, 29, 17), _seq(*(_tlv(0x82, host.encode("ascii")) for host in dns_names))),
    ]
    ca_pem = _cert_pem(ca_cn, ca_cn, ca_pub, ca_d, ca_exts)
    srv_pem = _cert_pem(dns_names[0], ca_cn, srv_pub, ca_d, srv_exts)
    srv_key = _pkcs8_pem(srv_d, srv_pub)
    return ca_pem, srv_pem, srv_key
