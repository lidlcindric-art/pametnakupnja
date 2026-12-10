#!/usr/bin/env python3
"""Dovuci slike proizvoda i spremi ih kao male webp sličice.

Cjenici (cijene.dev) ne sadrže slike, pa se slika traži po nazivu proizvoda u
Konzumovoj tražilici (jedini lanac s javno dostupnim rezultatima bez prijave).
Nađena slika se SKIDA i konvertira u 400 px webp u `web/public/p/`, tako da
aplikacija ne ovisi o tuđem CDN-u (hotlink puca i troši tuđi promet).

Mapiranje ključ → datoteka ide u `catalog/slike.json`; ingest to čita i upisuje
u stupac `offers.img`. Ključ je EAN kad postoji, inače `n:<hash naziva>`.

Pokretanje (nastavlja gdje je stao, sigurno je prekinuti):
    python3 scripts/slike.py --db /tmp/pk.db --limit 500
"""

from __future__ import annotations

import argparse
import hashlib
import html
import io
import json
import pathlib
import re
import sqlite3
import sys
import time
import unicodedata
import urllib.parse
import urllib.request

from PIL import Image

ROOT = pathlib.Path(__file__).resolve().parent.parent
MAP = ROOT / "catalog" / "slike.json"
OUT = ROOT / "web" / "public" / "p"
UA = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131 Safari/537.36"
THUMB = 400  # 2x za kartice izloga (~220 CSS px) na retina ekranima
PAUZA = 0.8  # s između upita, da ne gnjavimo tuđi server

# tokeni koji ne pomažu podudaranju (mjere, pakiranja, šum iz cjenika)
STOP = set(
    """g kg l ml dl kom gr dag x kn eur ko mm mj kl ks pak pakiranje
    smrz smrznuto svjeze chilled gastro vakum vak flowpack tray folija
    akcija novo promo""".split()
)


def fold(s: str) -> str:
    s = s.lower()
    for a, b in (("č", "c"), ("ć", "c"), ("ž", "z"), ("š", "s"), ("đ", "d")):
        s = s.replace(a, b)
    s = unicodedata.normalize("NFKD", s)
    s = "".join(c for c in s if not unicodedata.combining(c))
    return re.sub(r"\s+", " ", s).strip()


def tokens(s: str) -> list[str]:
    out = []
    for t in re.findall(r"[a-z0-9]+", fold(s)):
        if t in STOP or len(t) < 2 or t.isdigit():
            continue
        if t not in out:
            out.append(t)
    return out


def fnv1a64(s: str) -> str:
    """FNV-1a 64-bit — isti izračun postoji u ingest/src/prices.rs (img_key)."""
    h = 0xCBF29CE484222325
    for b in s.encode():
        h = ((h ^ b) * 0x100000001B3) & 0xFFFFFFFFFFFFFFFF
    return f"{h:016x}"


def key_for(ean: str | None, name: str) -> str:
    if ean and re.fullmatch(r"\d{8,14}", ean or ""):
        return ean
    return "n:" + fnv1a64(fold(name))


def fetch(url: str, headers: dict | None = None, limit: int = 400_000) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": UA, **(headers or {})})
    with urllib.request.urlopen(req, timeout=25) as r:
        return r.read(limit)


def konzum_search(term: str) -> list[tuple[str, str]]:
    """Vrati [(naziv, url slike)] iz Konzumove tražilice."""
    q = urllib.parse.urlencode({"search[term]": term})
    try:
        js = fetch(
            f"https://www.konzum.hr/web/search?{q}",
            {"X-Requested-With": "XMLHttpRequest", "Accept": "text/javascript, */*"},
        ).decode("utf-8", "replace")
    except Exception:
        return []
    imgs = [
        (m.start(), "https://" + m.group(0).replace("\\/", "/"))
        for m in re.finditer(
            r"d17zv3ray5yxvp\.cloudfront\.net\\?/variants\\?/[A-Za-z0-9]+\\?/[a-f0-9]{64}", js
        )
    ]
    out = []
    for m in re.finditer(r'data-ga-name=\\"([^"]{3,140})\\"', js):
        naziv = html.unescape(m.group(1)).strip()
        poslije = [u for p, u in imgs if p > m.start()]
        if poslije:
            out.append((naziv, poslije[0]))
    return out


# trgovačke marke: slika K Plus vrhnja ne smije završiti na tuđem proizvodu
PRIVATNE = (
    "k plus",
    "k classic",
    "k gold",
    "k take",
    "konzum",
    "pilos",
    "milbona",
    "deluxe",
    "aro",
    "metro chef",
    "rial",
    "deline",
    "s budget",
    "spar",
)


def ocjena(nas: str, njihov: str, brand: str | None = None) -> float:
    a, b = set(tokens(nas)), set(tokens(njihov))
    if not a:
        return 0.0
    s = len(a & b) / len(a)
    nj = fold(njihov)
    bt = set(tokens(brand)) if brand else set()
    if bt and (bt & b):
        return s  # marka se poklapa — najsigurniji slučaj
    # marka se ne poklapa (ili je ne znamo): slika smije doći samo ako je naziv
    # gotovo identičan i ako rezultat nije tuđa trgovačka marka
    if any(nj.startswith(p) for p in PRIVATNE):
        return 0.0
    return s if s >= 0.65 else 0.0


def nadji_sliku(name: str, brand: str | None) -> tuple[str, str] | None:
    """Vrati (url slike, naziv kod Konzuma) ili None."""
    tk = tokens(name)
    upiti = [" ".join(tk[:6])]
    if brand:
        upiti.append(" ".join(tokens(brand)[:2] + tk[:4]))
    if len(tk) > 3:
        upiti.append(" ".join(tk[:3]))
    vidjeno: set[str] = set()
    naj: tuple[float, str, str] | None = None
    for u in upiti:
        if not u or u in vidjeno:
            continue
        vidjeno.add(u)
        for naziv, img in konzum_search(u)[:12]:
            s = ocjena(name, naziv, brand)
            if naj is None or s > naj[0]:
                naj = (s, img, naziv)
        time.sleep(PAUZA)
        if naj and naj[0] >= 0.75:
            break
    if naj and naj[0] >= 0.5:
        return naj[1], naj[2]
    return None


def thumb(url: str, dest: pathlib.Path) -> bool:
    try:
        raw = fetch(url, limit=4_000_000)
        im = Image.open(io.BytesIO(raw))
        im = im.convert("RGB")
        im.thumbnail((THUMB, THUMB), Image.Resampling.LANCZOS)
        dest.parent.mkdir(parents=True, exist_ok=True)
        im.save(dest, "WEBP", quality=72, method=5)
        return True
    except Exception as e:
        print(f"  ! slika pala: {type(e).__name__} {e}", file=sys.stderr)
        return False


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--db", default="/tmp/pk.db", help="sqlite s tablicom offers")
    ap.add_argument("--limit", type=int, default=400, help="koliko novih proizvoda po pokretanju")
    ap.add_argument(
        "--ponovi", action="store_true",
        help="ponovno skini i one koji već imaju sliku (npr. nakon povećanja THUMB)",
    )
    args = ap.parse_args()

    mapa: dict[str, str] = json.loads(MAP.read_text()) if MAP.exists() else {}
    con = sqlite3.connect(args.db)
    rows = con.execute(
        """SELECT o.ean, o.product_name, b.name, count(*) n
             FROM offers o LEFT JOIN brands b ON b.slug = o.brand_slug
            GROUP BY key_or_name HAVING 1 ORDER BY n DESC"""
        .replace("key_or_name", "coalesce(nullif(o.ean,''), o.product_name)")
    ).fetchall()

    novih = 0
    for ean, name, brand, _n in rows:
        if novih >= args.limit:
            break
        k = key_for(ean, name)
        if k in mapa and not (args.ponovi and mapa[k]):  # "" = već probano i nema slike
            continue
        hit = nadji_sliku(name, brand)
        if not hit:
            mapa[k] = ""
            print(f"— {name[:46]:<46} nema")
        else:
            url, naziv = hit
            fname = (k.replace("n:", "n_") if k.startswith("n:") else k) + ".webp"
            if thumb(url, OUT / fname):
                mapa[k] = fname
                print(f"✔ {name[:46]:<46} → {naziv[:40]}")
            else:
                mapa[k] = ""
        novih += 1
        if novih % 25 == 0:
            MAP.write_text(json.dumps(mapa, ensure_ascii=False, indent=0, sort_keys=True))

    MAP.write_text(json.dumps(mapa, ensure_ascii=False, indent=0, sort_keys=True))
    sa_slikom = sum(1 for v in mapa.values() if v)
    print(f"\nukupno u mapi: {len(mapa)}, sa slikom: {sa_slikom} ({100 * sa_slikom // max(1, len(mapa))}%)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
