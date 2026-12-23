"""Cuts the overlay's fonts out of the variable Saira font: a few fixed weights, few characters, digits all one width."""
import sys
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
from fontTools.subset import Subsetter, Options

src, out = sys.argv[1], sys.argv[2]
KEEP = [chr(c) for c in range(0x20, 0x7F)] + list("°·–—…×≈‘’“”µ−±≥≤↑↓") + [chr(c) for c in range(0xC0, 0x180)]
for name, wdth, wght in [("Regular", 92, 440), ("Strong", 100, 600), ("Big", 88, 660)]:
    f = TTFont(src)
    instantiateVariableFont(f, {"wdth": wdth, "wght": wght}, inplace=True)
    # Swap in the same-width digits, so numbers don't shake when they change.
    tnum = {}
    gsub = f["GSUB"].table
    for rec in gsub.FeatureList.FeatureRecord:
        if rec.FeatureTag == "tnum":
            for i in rec.Feature.LookupListIndex:
                for st in gsub.LookupList.Lookup[i].SubTable:
                    st = getattr(st, "ExtSubTable", st)
                    tnum.update(getattr(st, "mapping", {}))
    n = 0
    for t in f["cmap"].tables:
        for code, g in list(t.cmap.items()):
            if chr(code).isdigit() and g in tnum:
                t.cmap[code] = tnum[g]; n += 1
    o = Options(); o.layout_features = ["kern"]; o.hinting = False; o.name_IDs = [1, 2, 13, 14]; o.notdef_outline = True
    s = Subsetter(o); s.populate(unicodes=[ord(c) for c in KEEP]); s.subset(f)
    cm, hm = f.getBestCmap(), f["hmtx"]
    print(name, "digits swapped", n, "widths", {hm[cm[ord(d)]][0] for d in "0123456789"}, "missing", [c for c in KEEP if ord(c) not in cm][:20])
    p = f"{out}/Saira-{name}.ttf"; f.save(p)
