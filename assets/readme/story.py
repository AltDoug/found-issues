"""Take the pictures of story.html and of the card that links to this project show.

    uv run --with playwright assets/readme/story.py
"""
from pathlib import Path

from playwright.sync_api import sync_playwright

HERE = Path(__file__).resolve().parent


def shot(browser, page, selector, file, scale):
    context = browser.new_context(device_scale_factor=scale, viewport={"width": 1280, "height": 900}, reduced_motion="reduce")
    tab = context.new_page()
    tab.goto(page, wait_until="networkidle")
    tab.evaluate("document.fonts.ready")
    tab.locator(selector).screenshot(path=str(file), omit_background=True)
    context.close()


with sync_playwright() as play:
    browser = play.chromium.launch()
    for theme in ("dark", "light"):
        for shape in ("wide", "narrow"):
            name = f"story-{theme}{'-narrow' if shape == 'narrow' else ''}.png"
            shot(browser, f"file://{HERE}/story.html?theme={theme}&shape={shape}", "#story", HERE / name, 2)
    brand = HERE.parent / "brand"
    shot(browser, f"file://{brand}/social-preview.html", "#card", brand / "social-preview.png", 1)
