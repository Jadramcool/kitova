from pathlib import Path

from PIL import Image, ImageDraw, ImageFont


ROOT = Path(__file__).resolve().parent
EXPORTS = ROOT / "exports"
FONT = Path(r"C:\Windows\Fonts\msyh.ttc")
FONT_BOLD = Path(r"C:\Windows\Fonts\msyhbd.ttc")


def font(size: int, bold: bool = False) -> ImageFont.FreeTypeFont:
    return ImageFont.truetype(str(FONT_BOLD if bold else FONT), size)


def fit(image: Image.Image, width: int, height: int) -> Image.Image:
    copy = image.copy()
    copy.thumbnail((width, height), Image.Resampling.LANCZOS)
    return copy


canvas = Image.new("RGB", (2200, 1600), "#E8EDEF")
draw = ImageDraw.Draw(canvas)

draw.text((72, 54), "Kitova", font=font(42, True), fill="#131719")
draw.text((324, 64), "PUBLIC UI SYSTEM", font=font(18, True), fill="#1B6C80")
draw.text(
    (72, 112),
    "钢灰外壳 · 白色工作纸面 · 单一氧化蓝识别色",
    font=font(21),
    fill="#535C61",
)
draw.text(
    (72, 146),
    "Workbench / Plugins / QR tool window / Component baseline",
    font=font(16),
    fill="#626B70",
)
draw.line((72, 190, 2128, 190), fill="#C9D2D6", width=2)

items = [
    (
        "工作台",
        "先运行，再浏览。搜索与最近工具占据首屏最高权重。",
        EXPORTS / "workbench-980x660.png",
        72,
        232,
    ),
    (
        "插件",
        "列表与详情并置，状态、权限和下一步动作在同一阅读路径上。",
        EXPORTS / "plugins-980x660.png",
        1128,
        232,
    ),
    (
        "二维码",
        "沿用“输入在左、结果在右”的任务逻辑，码面成为页面主角。",
        EXPORTS / "qrcode-1080x720.png",
        72,
        884,
    ),
    (
        "界面基线",
        "公共组件、状态和工具行槽位，作为后续各模块的视觉契约。",
        EXPORTS / "components-1440x900.png",
        1128,
        884,
    ),
]

for title, description, path, x, y in items:
    draw.text((x, y), title, font=font(24, True), fill="#131719")
    draw.text((x + 100, y + 4), description, font=font(15), fill="#626B70")
    image = fit(Image.open(path).convert("RGB"), 990, 602)
    frame_x = x
    frame_y = y + 44
    draw.rectangle(
        (frame_x - 2, frame_y - 2, frame_x + image.width + 1, frame_y + image.height + 1),
        fill="#C9D2D6",
    )
    canvas.paste(image, (frame_x, frame_y))

draw.text(
    (72, 1530),
    "Design direction: Framed sheet · seed 2137813244 · first review round · 2026-10-30",
    font=font(16),
    fill="#626B70",
)

output = EXPORTS / "kitova-public-ui-v2-board.png"
canvas.save(output, optimize=True)
print(output)
