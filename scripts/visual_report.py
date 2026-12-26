"""Build a portable, offline macOS review from isolated child-window captures."""

from base64 import b64encode
from pathlib import Path
import sys

root = Path(sys.argv[1])
images = root / "evidence"
html = [
    """<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'">
<title>PulseBar · 0.2.13 实屏对照</title>
<style>
body{margin:0;background:#e9ecf4;color:#202641;font:15px/1.65 system-ui}
main{max-width:790px;margin:auto;padding:36px 16px 70px}
h1{letter-spacing:-1px;font-size:32px;margin:0}h2{margin:0;font-size:20px}
p{margin:5px 0 16px;color:#4d5870}a{color:#244d95;text-decoration:none;margin-right:16px}
section{border-top:1px solid #c6cede;padding:23px 0 30px}
article{display:grid;gap:18px;grid-template-columns:repeat(auto-fit,minmax(min(100%,352px),1fr));align-items:start}
figure{margin:0;text-align:center}figcaption{font-size:13px;font-weight:600;margin:0 0 9px}
img{max-width:100%;height:auto;filter:drop-shadow(0 6px 10px #1c274720)}
nav{padding-bottom:24px;font-size:14px}
@media(prefers-color-scheme:dark){body{background:#191b24;color:#f5f6fa}p{color:#c2cadb}a{color:#a5c7ff}section{border-color:#424657}}
</style><main><h1>PulseBar 0.2.13</h1>
<p>macOS 本机窗口截图 · ARM64 · 2× 屏幕。两版使用相同回放数据、相对重置时间和窗口宽度。日期随开测时间变化，网络详情按内容调整高度。所有图片已嵌入，可离线查看。</p>
<nav><a href="#hover">额度悬停</a><a href="#system">概览</a><a href="#settings">设置</a><a href="#narrow">窄窗口</a><a href="#history">历史</a><a href="#live">本机硬件</a><a href="#edge">边界状态</a></nav>"""
]


def pair(anchor, title, note, *panels):
    html.append(f'<section id="{anchor}"><h2>{title}</h2><p>{note}</p><article>')
    for caption, stem in panels:
        png = (images / (stem + ".png")).read_bytes()
        assert png[:4] == b"\x89PNG"
        w = int.from_bytes(png[16:20], "big") // 2
        src = b64encode(png).decode()
        html.append(
            f'<figure><figcaption>{caption}</figcaption><img width="{w}" alt="{caption}" src="data:image/png;base64,{src}"></figure>'
        )
    html.append("</article></section>")


def compare(anchor, title, note, stem):
    pair(
        anchor,
        title,
        note,
        ("0.2.12", "before/combined-" + stem),
        ("0.2.13", "combined-" + stem),
    )


compare(
    "hover",
    "01　保持列名可见",
    "鼠标位于 Codex 五小时额度。底栏显示本次用量和本地重置时间。",
    "quota-hover",
)
pair(
    "states",
    "沿行切换",
    "从周额度快速回到左列，再移出读数区域。",
    ("缺少重置时间", "combined-missing-time"),
    ("快速跨列后", "combined-fast-return"),
    ("分组周额度", "combined-model-week"),
    ("移出后恢复最近重置", "combined-reset-restored"),
)
compare(
    "system",
    "02　浅色概览",
    "352 × 458 点。主要数字与分组标题加重，次级标签使用常规字重。",
    "light",
)
compare("night", "深色概览", "同一组负载、速率和订阅读数。", "dark")
compare(
    "settings",
    "03　管理固定项",
    "固定同样的两项。新版按菜单栏顺序显示，首屏可以直接移除。",
    "settings",
)
pair(
    "action",
    "移除与恢复",
    "AppKit 局部点击，设置仅写入临时目录。",
    ("移除第一项", "combined-removed"),
    ("移除第二项", "combined-empty"),
    ("重新固定并重启", "combined-persisted"),
    ("滚动到底仍可切页", "combined-light-bottom"),
)
pair(
    "narrow",
    "04　320 点宽度",
    "固定分段导航与单元格反馈。",
    ("双指标", "narrow-settings-light"),
    ("滚动到底", "narrow-picks"),
    ("额度悬停", "narrow-quota-hover"),
    ("320 × 300 点底栏", "compact-footer"),
)
compare(
    "history",
    "05　网络历史",
    "相同的 60 组速率。回放时长按应用收到首尾快照的间隔标注。",
    "upload-hover",
)
pair(
    "details",
    "详情与动作",
    "历史游标、分核读数、固定状态。",
    ("CPU 历史", "combined-hover"),
    ("分组额度", "combined-pinned"),
)
pair(
    "live",
    "06　本机实时硬件",
    "订阅查询关闭。刚启动时只绘制已采集的速率。",
    ("浅色", "hardware-light"),
    ("深色", "hardware-dark"),
    ("内存与交换空间", "hardware-memory"),
    ("实时网络", "hardware-network"),
)
pair(
    "edge",
    "07　边界状态",
    "脱敏回放。没有提供的窗口不显示伪造用量。",
    ("仅有周额度", "edge-single-week"),
    ("未提供五小时窗口", "edge-missing-window"),
    ("数据中断", "edge-gap"),
    ("交错排序", "custom-bottom"),
)
html.append("</main></html>")
(root / "review.html").write_text("".join(html))
