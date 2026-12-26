"""Draw the actual per-second ARM traces as a self-contained SVG."""

from math import ceil, floor
from pathlib import Path
from statistics import median
from argparse import ArgumentParser
from memory_summary import validated, STAGES


def chart(folder):
    _, data = validated(folder / "arm64.jsonl", 3)
    data = [row for row in data if "samples" in row]
    traces = {(r["stage"], r["run"]): [s[1] for s in r["samples"]] for r in data}
    names = ["原生托盘", "首次收起", "稳定展开", "十次开合后收起"]
    colors = ["#125abe", "#01805d", "#bf5705"]
    elements = [
        '<svg xmlns="http://www.w3.org/2000/svg" width="1100" height="744" viewBox="0 0 1100 744">',
        "<title>PulseBar 0.1.2 · Apple Silicon 三轮驻留内存</title>",
        '<rect width="1100" height="744" fill="#f5f7fa"/>',
        '<g font-family="PingFang SC,Microsoft YaHei,sans-serif" fill="#172b42">',
        '<text x="38" y="50" font-size="27" font-weight="bold">PulseBar 0.1.2 · 进程 RSS</text>',
        '<text x="38" y="83" font-size="16">Apple Silicon · 同机三轮 · 每段 61 个采样点 · 单位 MiB</text>',
    ]
    for i, color in enumerate(colors):
        x = 715 + i * 114
        elements.append(f'<path stroke="{color}" stroke-width="3" d="M{x} 47h22"/>')
        elements.append(f'<text x="{x+29}" y="53" font-size="15">第 {i+1} 轮</text>')
    for idx, (stage, name) in enumerate(zip(STAGES, names)):
        x, y = 36 + idx % 2 * 524, 110 + idx // 2 * 286
        lines = [traces[stage, r] for r in (1, 2, 3)]
        values = sum(lines, [])
        lo = 5 * floor((min(values) - 1) / 5)
        hi = 5 * ceil((max(values) + 1) / 5)
        elements.extend(
            [
                f'<g transform="translate({x} {y})">',
                '<rect width="504" height="267" rx="12" fill="white" stroke="#d8e0eb"/>',
                f'<text x="20" y="35" font-size="18" font-weight="bold">{name}</text>',
                f'<text x="482" y="35" font-size="15" text-anchor="end">合并中位数 {median(values):.2f}　峰值 {max(values):.2f}</text>',
            ]
        )
        for tick in range(5):
            yp = 64 + tick * 40
            label = hi - (hi - lo) * tick / 4
            elements.append(
                f'<text x="58" y="{yp+5}" font-size="13" text-anchor="end">{label:g}</text>'
            )
            elements.append(f'<path stroke="#dce5ef" d="M68 {yp}H478"/>')
        for tick in range(5):
            elements.append(
                f'<text x="{68+410*tick/4}" y="248" font-size="13" text-anchor="middle">{tick*15} s</text>'
            )
        for color, line in zip(colors, lines):
            coords = " ".join(
                f"{68+410*i/60:.2f},{64+160*(hi-v)/(hi-lo):.2f}"
                for i, v in enumerate(line)
            )
            elements.append(
                f'<polyline stroke="{color}" stroke-linejoin="round" stroke-width="2" fill="none" points="{coords}"/>'
            )
        elements.append("</g>")
    elements.extend(
        [
            '<text x="38" y="713" font-size="15">每幅图的纵轴范围不同，用于观察阶段内变化。跨阶段比较请看数值。曲线未做平滑。</text>',
            "</g></svg>",
        ]
    )
    (folder / "rss.svg").write_text("\n".join(elements) + "\n", encoding="utf-8")


if __name__ == "__main__":
    parser = ArgumentParser()
    parser.add_argument("folder", type=Path)
    chart(parser.parse_args().folder)
