"""按应援色名或 HEX 匹配 24 色。输出只供选色，不写入成员数据库。"""
import argparse
import csv
import json
import math
from pathlib import Path
import re
import unicodedata

TABLE = Path(__file__).resolve().parents[1] / 'references' / 'penlight-24.csv'
with TABLE.open(encoding='utf-8') as source:
    COLORS = list(csv.DictReader(source))


def key(value):
    value = unicodedata.normalize('NFKC', value).casefold()
    value = re.sub(r'[\s_\-]+', '', value)
    return value[:-1] if len(value)>1 and value.endswith('色') else value


def lab(code):
    # sRGB to OKLab. Use perceptual distance for grouping, never for recoloring.
    def linear(x):
        return x / 12.92 if x <= .04045 else ((x+.055)/1.055)**2.4
    r,g,b = (linear(v / 255) for v in bytes.fromhex(code[1:]))
    l = (.4122214708*r+.5363325363*g+.0514459929*b)**(1/3)
    m = (.2119034982*r+.6806995451*g+.1073969566*b)**(1/3)
    s = (.0883024619*r+.2817188376*g+.6299787005*b)**(1/3)
    return (.2104542553*l+.793617785*m-.0040720468*s,
            1.9779984951*l-2.428592205*m+.4505937099*s,
            .0259040371*l+.7827717662*m-.808675766*s)


def match(value):
    query = unicodedata.normalize('NFKC', value).strip()
    if re.fullmatch('#?[a-fA-F0-9]{6}',query):
        use = '#'+query.lstrip('#').upper()
        point = lab(use)
        row = min(COLORS, key=lambda c:math.dist(point, lab(c['hex'])))
        method = '精确色号' if use == row['hex'] else '近似分组，使用原色号'
    else:
        hits = [c for c in COLORS if key(query) in
                {key(x) for x in [c['zh'], c['ja'], c['css'], *c['aliases'].split('|')]}]
        if len(hits) != 1:
            return {'输入':value,'匹配':'待核实','使用色号':None}
        row = hits[0]
        use,method = row['hex'],'色名匹配，项目参考值'
    return {'输入':value, '匹配':method, '编号':row['id'], '色名':row['zh'],
            '色卡参考':row['hex'], '使用色号':use}


if __name__=='__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('colors',nargs='+',help='多个色名或 #RRGGBB，按原顺序输出')
    args = parser.parse_args()
    print(json.dumps([match(x) for x in args.colors],ensure_ascii=False,indent=2))
