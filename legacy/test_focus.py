from pathlib import Path
import os
from playwright.sync_api import sync_playwright


with sync_playwright() as pw:
    browser = pw.chromium.launch(
        executable_path=os.getenv('CHROME') or None,
        args=['--disable-accelerated-2d-canvas', '--use-angle=swiftshader',
              '--enable-unsafe-swiftshader']
    )
    page = browser.new_page(viewport={'width': 1440, 'height': 850})
    page.set_default_timeout(15000)
    errors = []
    page.on('pageerror', lambda e: errors.append(str(e)))
    page.goto(Path(__file__).resolve().with_name('preview.html').as_uri())
    assert page.evaluate('!!paint3D && center.getContext("webgl2").getError()===0')
    page.locator('aside button').nth(0).click()
    assert page.evaluate('active==="XY"')
    page.locator('footer button').first.click()
    assert page.locator('footer').evaluate("e => e.classList.contains('open')")
    page.locator('footer button').nth(2).click()
    chosen_color = page.evaluate('color')
    page.locator('footer button').first.click()
    assert page.locator('footer').evaluate("e => e.classList.contains('open')")

    # A new sibling overlay is hidden too, not just known elements.
    page.evaluate("""() => {
        if (!document.querySelector('#collection-toggle')) {
            const b=document.createElement('button');
            b.id='collection-toggle'; b.textContent='Future overlay'; document.body.append(b);
        }
    }""")
    page.locator('#follow').focus()
    page.keyboard.press('f')
    assert page.evaluate('document.body.classList.contains("figure-only")')
    assert page.evaluate("""[...document.body.children].filter(e => !["MAIN","SCRIPT","STYLE"].includes(e.tagName))
        .every(e => getComputedStyle(e).display === "none")""")
    assert page.locator('main canvas').is_visible()
    assert page.evaluate('active==="XY" && follow===0')
    before = page.evaluate('phase')
    page.wait_for_function('(before)=>phase>before', arg=before)
    assert page.eval_on_selector('main','e=>{const r=e.getBoundingClientRect();return r.x===0&&r.y===0&&r.width===innerWidth&&r.height===innerHeight}')
    page.evaluate("""document.body.dispatchEvent(new KeyboardEvent('keydown',{code:'KeyF',key:'f',repeat:true,bubbles:true}))""")
    assert page.evaluate('document.body.classList.contains("figure-only")')
    page.keyboard.press('f')
    assert not page.evaluate('document.body.classList.contains("figure-only")')
    assert page.locator('article').is_visible()
    assert page.locator('aside').is_visible()
    assert page.locator('#collection-toggle').is_visible()
    assert page.locator('footer').evaluate("e => e.classList.contains('open')")
    assert page.evaluate('document.activeElement===toggle && follow===0')
    assert page.evaluate('color') == chosen_color
    assert page.evaluate('active==="XY"')
    assert page.get_attribute('#follow','aria-keyshortcuts') == 'G'

    # G takes over the old F cycling. The button and projection still work.
    page.keyboard.press('g')
    assert page.evaluate('follow===1 && zoom===maxZoom')
    assert page.get_attribute('#follow','title') == 'Chase point (G)'
    page.keyboard.press('f')
    assert page.evaluate('follow===1 && document.body.classList.contains("figure-only")')
    page.keyboard.press('g')
    assert page.evaluate('follow===2 && active===iso')
    page.keyboard.press('f')
    assert page.get_attribute('#follow','title') == 'Return to orbit (G)'
    page.locator('#follow').click()
    assert page.evaluate('follow===0')
    page.locator('aside button').nth(1).click()
    assert page.evaluate('active==="XZ"')

    # Typing in the real search remains text input, not a shortcut.
    page.locator('article').click()
    page.locator('#search').fill('')
    page.locator('#search').press_sequentially('fg')
    assert page.input_value('#search') == 'fg'
    assert page.evaluate('!document.body.classList.contains("figure-only") && follow===0')
    page.fill('#search','')
    page.fill('[name=name]','Draft is preserved')
    page.locator('#close').focus()
    page.keyboard.press('f')
    assert not page.locator('#panel').is_visible()
    assert page.eval_on_selector('main','e=>{const r=e.getBoundingClientRect();return r.x===0&&r.y===0&&r.width===innerWidth&&r.height===innerHeight}')
    page.keyboard.press('f')
    assert page.locator('#panel').is_visible()
    assert page.input_value('[name=name]') == 'Draft is preserved'
    assert page.evaluate('document.activeElement.id==="close"')
    page.locator('#close').click()

    # Future textarea/contenteditable controls and modified shortcuts are protected.
    page.evaluate("""() => {const e=document.createElement('textarea');e.id='future-text';document.body.append(e);e.focus()}""")
    page.keyboard.type('fg')
    assert page.input_value('#future-text') == 'fg'
    assert page.evaluate('!document.body.classList.contains("figure-only") && follow===0')
    page.evaluate("""() => {const e=document.createElement('div');e.contentEditable='true';e.id='future-content';document.body.append(e);e.focus()}""")
    page.keyboard.type('fg')
    assert page.locator('#future-content').inner_text() == 'fg'
    assert page.evaluate('!document.body.classList.contains("figure-only") && follow===0')
    page.evaluate("document.activeElement.blur()")
    page.keyboard.press('Control+f')
    assert not page.evaluate('document.body.classList.contains("figure-only")')

    # Escape still exits the host and makes Restart visible in focused mode.
    page.evaluate("""window.chrome = window.chrome || {}; window.chrome.webview={postMessage:s=>window.exitMessage=s}""")
    page.keyboard.press('f')
    page.keyboard.press('Escape')
    page.wait_for_selector('text=Restart')
    assert page.get_by_text('Restart').is_visible()
    assert page.evaluate('window.exitMessage === "exit"')
    assert not errors, errors
    browser.close()
    print('PASS: F focus/hide/restore, live canvas, G and button, input guards, editor state, Escape')
