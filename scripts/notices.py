#!/usr/bin/env python3
"""폰 영상이 없을 때 카메라에 나오는 문구를 그림으로 만듦. 문구를 바꿨을 때만 실행.

준비: pip install pillow
"""

from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

ROOT = Path(__file__).resolve().parent.parent
FONT = ROOT / "android/app/src/main/res/font/clampcam_regular.ttf"
NOTICES = {
    "waiting-ko": "폰을 기다리는 중",
    "waiting-en": "Waiting for the phone",
    "reconnecting-ko": "다시 연결하는 중",
    "reconnecting-en": "Reconnecting",
    "stopped-ko": "폰에서 중지함",
    "stopped-en": "Stopped on the phone",
    "off-ko": "카메라를 꺼 둠",
    "off-en": "Camera is off",
}

font = ImageFont.truetype(FONT, 34)
for name, text in NOTICES.items():
    left, top, right, bottom = font.getbbox(text)
    image = Image.new("L", ((right - left + 3) // 2 * 2, (bottom - top + 3) // 2 * 2))
    ImageDraw.Draw(image).text((1 - left, 1 - top), text, font=font, fill=255)
    image.save(ROOT / f"vcam/assets/{name}.pgm")
