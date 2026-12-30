"""Reads the pictures with Tesseract and reports how much is right."""
import json, os, subprocess, sys, time, unicodedata, re, collections
from concurrent.futures import ThreadPoolExecutor
from PIL import Image, ImageOps
os.environ["OMP_THREAD_LIMIT"] = "1"
truth = json.load(open("truth.json", encoding="utf8")); os.makedirs("work", exist_ok=True)
def distance(a, b):
    p = list(range(len(b) + 1))
    for i, x in enumerate(a, 1):
        c = [i]
        for j, y in enumerate(b, 1): c.append(min(c[-1] + 1, p[j] + 1, p[j - 1] + (x != y)))
        p = c
    return p[-1]
def norm(s, lang):
    s = unicodedata.normalize("NFC", s)
    # Tesseract puts spaces between Japanese characters; the app would remove them too.
    s = re.sub(r"\s+", "" if lang in ("jpn", "mix") else " ", s).strip()
    return s.replace("：", ":").replace("（", "(").replace("）", ")") if lang in ("jpn", "mix") else s
def picture(name, zoom):
    out = f"work/{name}-{zoom}.png"
    if not os.path.exists(out):
        im = Image.open(f"img/{name}.png").convert("L")
        if truth[name]["dark"]: im = ImageOps.invert(im)
        im.resize((im.width * zoom, im.height * zoom), Image.BICUBIC).save(out)
    return out
def read(name, zoom, data, langs, psm):
    t = time.time()
    r = subprocess.run(["tesseract", picture(name, zoom), "-", "--tessdata-dir", data, "-l", langs, "--psm", str(psm)], capture_output=True, encoding="utf8")
    if r.returncode: sys.exit(r.stderr)
    return r.stdout, time.time() - t
def score(name, text):
    t = truth[name]; lang = t["lang"]
    if t["kind"] == "cells": g = norm(text, "jpn"); return sum(norm(c, "jpn") in g for c in t["want"]) / len(t["want"])
    w = norm("\n".join(t["want"]), lang); return max(0, 1 - distance(w, norm(text, lang)) / len(w))
SETS = {"eng": ["eng", "eng+vie+jpn"], "vie": ["vie", "vie+eng", "eng+vie+jpn"], "jpn": ["jpn", "jpn+eng", "eng+vie+jpn"], "mix": ["jpn+vie", "eng+vie+jpn"]}
for name in truth:
    for z in (1, 2, 3, 4): picture(name, z)
tasks = [(n, z, d, l, p) for n, t in truth.items() for l in SETS[t["lang"]] for z in (1, 2, 3, 4) for d in ("fast", "best") for p in (3, 6) if (d == "fast" or z == 3)]
with ThreadPoolExecutor(os.cpu_count()) as ex: res = dict(zip(tasks, ex.map(lambda t: read(*t), tasks)))
json.dump([dict(name=k[0], zoom=k[1], data=k[2], langs=k[3], psm=k[4], text=v[0], seconds=v[1]) for k, v in res.items()], open("result.json", "w", encoding="utf8"), ensure_ascii=False)
def notice(title, lines): print(f"::notice title={title}::" + "%0A".join(l.replace("%", "%25") for l in lines))
for lang in SETS:
    out = []
    for kind in ("text", "cells"):
        for langs in SETS[lang]:
            for data in ("fast", "best"):
                for psm in (3, 6):
                    for z in (1, 2, 3, 4):
                        g = {k: v for k, v in res.items() if truth[k[0]]["lang"] == lang and truth[k[0]]["kind"] == kind and k[1:] == (z, data, langs, psm)}
                        if g:
                            by = collections.defaultdict(list)
                            for k, v in g.items(): by[f"{truth[k[0]]['size']}{'d' if truth[k[0]]['dark'] else ''}"].append(score(k[0], v[0]))
                            out.append(f"{kind} {langs} {data} psm{psm} x{z}: {100 * sum(score(k[0], v[0]) for k, v in g.items()) / len(g):.1f} [" + " ".join(f"{s}:{100 * sum(v) / len(v):.0f}" for s, v in by.items()) + f"] {sum(v[1] for v in g.values()) / len(g):.2f}s")
    notice(f"{lang} accuracy", out)
for name, langs in (("eng-text-14-light", "eng"), ("vie-text-14-light", "vie"), ("jpn-text-14-light", "jpn"), ("mix-text-14-light", "eng+vie+jpn"), ("jpn-cells-14-light", "jpn")):
    notice(f"text {name}", [l for l in res[(name, 3, "fast", langs, 6)][0].splitlines() if l.strip()])
one = []
for name, langs in (("eng-text-14-light", "eng"), ("vie-text-14-light", "vie"), ("jpn-text-14-light", "jpn"), ("jpn-text-14-light", "eng+vie+jpn")):
    one.append(f"{langs}: " + ", ".join(f"x{z} {min(read(name, z, 'fast', langs, 6)[1] for _ in range(3)):.2f}s" for z in (1, 2, 3)))
notice("time alone, one core", one)
