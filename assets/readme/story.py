"""Take the pictures of story.html.

    uv run --with playwright assets/readme/story.py
"""
from pathlib import Path

from playwright.sync_api import sync_playwright

HERE = Path(__file__).resolve().parent

with sync_playwright() as play:
    browser = play.chromium.launch()
    for shape, name in (("wide", "story.png"), ("narrow", "story-narrow.png")):
        tab = browser.new_page(device_scale_factor=2, viewport={"width": 1280, "height": 900})
        tab.goto(f"file://{HERE}/story.html?shape={shape}", wait_until="networkidle")
        tab.evaluate("document.fonts.ready")
        tab.locator("#story").screenshot(path=str(HERE / name), omit_background=True)
