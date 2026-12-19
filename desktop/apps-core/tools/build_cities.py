#!/usr/bin/env python3
"""Build data/cities.tsv, the cities of Clock's world clock, from GeoNames (CC BY 4.0).

Run by a person with network access, never at run time, by a build or by a test:
  build_cities.py [--out data/cities.tsv]
downloads cities15000.zip, countryInfo.txt and admin1CodesASCII.txt. The list has the cities with
100,000 people or more and every capital, the biggest first, one on a line and tab-separated:
  GeoNames number, name, country, time zone, names to search by (comma-separated)
Where two cities of a country have the same name, the region stands before the country ("Colorado,
United States"). The names to search by are in lower case, without accents. The first is the city's
own name, the others are what it is or was called elsewhere ("bombay", "londres", "nyc") in Latin
letters. src/clock/cities.rs reads it, and folds what a person types in the same way.

A city of the list that is there already stays, also when it has become smaller: someone may have
chosen it.
"""
import argparse
import hashlib
import io
import os
import re
import sys
import unicodedata
import urllib.request
import zipfile
from collections import Counter

BASE = "https://download.geonames.org/export/dump/"
PEOPLE = 100_000
# Nobody types more (MAX_TYPED in src/clock/cities.rs). GeoNames has heaps of old forms as one name.
LONGEST = 60
# Whole countries, regions and quarters of a city aren't cities.
KINDS = re.compile(r"PPL(|A|A2|A3|A4|A5|C|G|L|S)$")
# Letters that don't come apart into a plain one and an accent.
SPECIAL = {
    "ß": "ss", "ø": "o", "ł": "l", "đ": "d", "ð": "d", "þ": "th", "æ": "ae", "œ": "oe",
    "ı": "i", "ŋ": "ng", "ħ": "h", "ŧ": "t", "ə": "a", "ŉ": "n", "ſ": "s",
}
# What people call it, where GeoNames is longer.
NAMES = {"5128581": "New York"}
# Where the first language isn't written in Latin letters, GeoNames marks them in a way that
# nobody writes ("Ḩamāh"), so the plain name is shown.
OWN_LETTERS = set(
    "am ar be bg bn dv dz el fa he hi hy ja ka kk km ko ky lo mk mn my ne ps ru si sr ta tg th ti "
    "uk ur zh".split()
)


def fetch(name):
    ask = urllib.request.Request(BASE + name, headers={"User-Agent": "plutos-cities-builder"})
    with urllib.request.urlopen(ask, timeout=120) as r:
        return r.read()


def fold(text):
    """Lower case, without accents; a sign between two words is a space, an apostrophe nothing."""
    out = []
    for c in unicodedata.normalize("NFKD", text.lower()):
        if unicodedata.category(c) in ("Mn", "Lm") or c in "'’‘`´.":
            continue
        c = SPECIAL.get(c, c)
        out.append(c if c.isalpha() else " ")
    return " ".join("".join(out).split())


def names(main, plain, others):
    first = fold(main)
    all_names = [first]
    for name in [plain, *others.split(",")]:
        f = fold(name)
        # Links and postal codes stand among them.
        if (
            len(f) <= LONGEST
            and re.fullmatch(r"[a-z]{2,}( [a-z]+)*", f)
            and not re.search(r"[\d/:]", name)
        ):
            all_names.append(f)
    return list(dict.fromkeys(all_names))


def table(name):
    return (line.split("\t") for line in fetch(name).decode("utf-8").splitlines())


def build(before):
    countries, own_letters = {}, set()
    for p in table("countryInfo.txt"):
        if not p[0].startswith("#") and len(p) > 15:
            countries[p[0]] = p[4]
            if re.split("[-,]", p[15])[0] in OWN_LETTERS:
                own_letters.add(p[0])
    regions = {p[0]: p[2] if p[0][:2] in own_letters else p[1] for p in table("admin1CodesASCII.txt")}
    rows = []
    text = zipfile.ZipFile(io.BytesIO(fetch("cities15000.zip"))).read("cities15000.txt")
    for line in text.decode("utf-8").splitlines():
        p = line.split("\t")
        number, name, plain, others, kind, country, region, people, zone = (
            p[0], p[1], p[2], p[3], p[7], p[8], p[10], int(p[14]), p[17],
        )
        if not (KINDS.match(kind) and (people >= PEOPLE or kind == "PPLC")):
            continue
        shown = NAMES.get(number, plain if country in own_letters else name)
        # "Misato, Saitama": the region is added below, where it is needed.
        shown = shown.split(",")[0]
        # "Paris 15 Vaugirard" is a quarter of a city too.
        if re.search(r"\s\d", shown):
            continue
        called = names(shown, plain, f"{name},{others}")
        region = regions.get(f"{country}.{region}", "")
        rows.append([-people, int(number), shown, region, countries[country], zone, called])
    rows.sort()
    twice = Counter((shown, country) for _, _, shown, _, country, _, _ in rows)
    lines, seen = [], set()
    for _, number, shown, region, country, zone, called in rows:
        if twice[shown, country] > 1 and region not in ("", shown):
            country = f"{region}, {country}"
        # Nobody could tell a second one apart.
        if (shown, country) not in seen:
            seen.add((shown, country))
            lines.append("\t".join([str(number), shown, country, zone, ",".join(called)]))
    there = {line.split("\t")[0] for line in lines}
    lines += [line for line in before if line.split("\t")[0] not in there]
    return "".join(line + "\n" for line in lines)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default="data/cities.tsv")
    a = ap.parse_args()
    before = []
    if os.path.exists(a.out):
        with open(a.out, encoding="utf-8") as f:
            before = f.read().splitlines()
    data = build(before).encode("utf-8")
    with open(a.out, "wb") as f:
        f.write(data)
    lines = data.count(b"\n")
    print(f"{a.out}: {lines} cities, {len(data)} bytes, sha256 {hashlib.sha256(data).hexdigest()}")


if __name__ == "__main__":
    sys.exit(main())
