//! Sprite windows of `fp-layered` (porting design 3.1 "Sprites"): one
//! borderless, non-activating `NSPanel` per sprite whose hosted `CALayer`
//! shows the premultiplied RGBA pixmap as a `CGImage`. Bands map to window
//! levels: the front band = [`SPRITE_LEVEL`] (right below the Dock, whose
//! magnified icons draw in front), `Topmost` = [`FRONT_LEVEL`] (a decoration
//! raised over the Dock or the menu bar), `NotTopmost` = desktop sprites right
//! above the desktop icons, `After(DOCK)` = right below the Dock too. The per-pixel
//! hit test stays the shared alpha-mask cursor poll: `set_click_through`
//! toggles `ignoresMouseEvents`.
//!
//! A sprite's layer has its implicit animations off ([`still`]), so a new
//! picture or box needs no transaction of its own: what one tick changes on
//! every sprite reaches the render server in the run loop's single commit.
//! A commit per call cost about 0.3 ms each, and a moving train is seven
//! calls a tick.

use super::{screens, window, winlist};
use crate::logic::{self, DESKTOP_SPRITE_LEVEL, DOCK_ID, FRONT_LEVEL, SPRITE_LEVEL, UNDER_DOCK_LEVEL};
use fp_core::geom::PixelRect;
use fp_platform::sprites::{Place, SpriteBackend, WinId, stack_ok};
use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_app_kit::{NSPanel, NSWindow, NSWindowOrderingMode};
use objc2_core_foundation::{CFData, CFRetained};
use objc2_core_graphics::{
    CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo, kCGColorSpaceSRGB,
};
use objc2_foundation::{NSDictionary, NSNull, NSString};
use objc2_quartz_core::{CAAction, CALayer};
use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;

/// How long the windows in front of a sprite are reused by the hover test.
/// With the cursor on a sprite the test runs every tick, and each listing is
/// a round trip to the window server.
const ABOVE_FOR: Duration = Duration::from_millis(100);

struct Sprite {
    window: Retained<NSPanel>,
    layer: Retained<CALayer>,
    image: Option<CFRetained<CGImage>>,
    size: (u32, u32),
    shown: bool,
}

/// AppKit implementation of [`SpriteBackend`]. Ids are window numbers.
pub struct MacSprites {
    mtm: MainThreadMarker,
    wins: HashMap<isize, Sprite>,
    srgb: Option<CFRetained<CGColorSpace>>,
    /// The last [`winlist::above`] listing: when, for which window.
    above: RefCell<Option<(Instant, u32, Vec<logic::RawWindow>)>>,
}

impl MacSprites {
    pub fn new(mtm: MainThreadMarker) -> Self {
        // SAFETY: reading an immutable framework constant.
        let srgb = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }));
        Self { mtm, wins: HashMap::new(), srgb, above: RefCell::new(None) }
    }

    /// Premultiplied RGBA8, the pixmap's own layout: no conversion.
    fn image(&self, pm: &Pixmap) -> Option<CFRetained<CGImage>> {
        let (w, h) = (pm.width() as usize, pm.height() as usize);
        let data = CFData::from_bytes(pm.data());
        let provider = CGDataProvider::with_cf_data(Some(&data))?;
        // Default byte order (0): R, G, B, A in memory.
        let info = CGBitmapInfo(CGImageAlphaInfo::PremultipliedLast.0);
        // SAFETY: 8 bits x 4 components, rows of w*4 bytes, matching `data`;
        // no decode array.
        unsafe {
            CGImage::new(
                w,
                h,
                8,
                32,
                w * 4,
                self.srgb.as_deref(),
                info,
                Some(&provider),
                std::ptr::null(),
                false,
                CGColorRenderingIntent::RenderingIntentDefault,
            )
        }
    }

    fn level_of(&self, id: WinId) -> Option<i64> {
        self.wins.get(&id.0).map(|s| s.window.level() as i64)
    }

    fn set_level(s: &Sprite, level: i64) {
        if s.window.level() as i64 != level {
            s.window.setLevel(level as isize);
            if s.shown {
                s.window.orderFrontRegardless();
            }
        }
    }

    /// Own on-screen window numbers at `level`, back to front.
    fn run_at(&self, level: i64) -> Vec<WinId> {
        let own = winlist::own_pid();
        let mut run: Vec<WinId> = winlist::all_on_screen()
            .into_iter()
            .filter(|w| w.pid == own && w.layer == level)
            .map(|w| WinId(w.id as isize))
            .collect();
        run.reverse();
        run
    }
}

/// Turns off the implicit animations of the properties a sprite changes.
fn still(layer: &CALayer) {
    let keys = ["contents", "contentsScale", "bounds", "position"].map(NSString::from_str);
    let none: Retained<ProtocolObject<dyn CAAction>> = ProtocolObject::from_retained(NSNull::null());
    let actions =
        NSDictionary::from_retained_objects(&keys.each_ref().map(|k| &**k), &keys.each_ref().map(|_| none.clone()));
    layer.setActions(Some(&actions));
}

impl SpriteBackend for MacSprites {
    fn create(&mut self) -> Option<WinId> {
        let layer = CALayer::new();
        still(&layer);
        let window = window::panel(self.mtm, logic::CocoaRect::new(0.0, 0.0, 1.0, 1.0), &layer, logic::NORMAL_LEVEL);
        let n = window.windowNumber();
        if n <= 0 {
            window.close();
            return None;
        }
        self.wins.insert(n, Sprite { window, layer, image: None, size: (0, 0), shown: false });
        Some(WinId(n))
    }

    fn destroy(&mut self, id: WinId) {
        if let Some(s) = self.wins.remove(&id.0) {
            s.window.orderOut(None);
            s.window.close();
        }
    }

    fn set_bitmap(&mut self, id: WinId, pm: &Pixmap) -> bool {
        let image = self.image(pm);
        let Some(s) = self.wins.get_mut(&id.0) else { return false };
        let scale = screens::space().scale;
        // SAFETY: `contents` takes a CGImage; nil clears it.
        unsafe { s.layer.setContents(image.as_deref().map(window::any)) };
        s.layer.setContentsScale(scale);
        s.size = (pm.width(), pm.height());
        let ok = image.is_some();
        s.image = image;
        ok
    }

    fn present(&mut self, id: WinId, x: i32, y: i32, alpha: u8) {
        let Some(s) = self.wins.get_mut(&id.0) else { return };
        if s.image.is_none() {
            return;
        }
        let rect = window::ns_rect(logic::sprite_frame(x, y, s.size.0, s.size.1, screens::space()));
        // Nearly every call only moves the window.
        if s.window.frame().size == rect.size {
            s.window.setFrameOrigin(rect.origin);
        } else {
            s.window.setFrame_display(rect, false);
            window::fit_layer(&s.window, &s.layer);
        }
        s.window.setAlphaValue(f64::from(alpha) / 255.0);
        if !s.shown {
            s.window.orderFrontRegardless();
            s.shown = true;
        }
    }

    fn hide(&mut self, id: WinId) {
        if let Some(s) = self.wins.get_mut(&id.0) {
            s.window.orderOut(None);
            s.shown = false;
        }
    }

    fn set_click_through(&mut self, id: WinId, on: bool) {
        if let Some(s) = self.wins.get(&id.0)
            && s.window.ignoresMouseEvents() != on
        {
            s.window.setIgnoresMouseEvents(on);
        }
    }

    /// Win32 `insertAfter` semantics: `After(w)` puts the window right below `w`.
    fn place(&mut self, id: WinId, p: Place) {
        let Some(s) = self.wins.get(&id.0) else { return };
        match p {
            Place::Topmost => Self::set_level(s, FRONT_LEVEL),
            Place::NotTopmost => Self::set_level(s, DESKTOP_SPRITE_LEVEL),
            Place::Top => {
                if s.shown {
                    s.window.orderFrontRegardless();
                }
            }
            Place::After(WinId(DOCK_ID)) => Self::set_level(s, UNDER_DOCK_LEVEL),
            Place::After(other) => {
                let Some(level) = self.level_of(other) else { return };
                Self::set_level(s, level);
                if s.shown {
                    s.window.orderWindow_relativeTo(NSWindowOrderingMode::Below, other.0);
                }
            }
        }
    }

    fn place_front(&mut self, id: WinId) {
        if let Some(s) = self.wins.get(&id.0) {
            Self::set_level(s, SPRITE_LEVEL);
        }
    }

    /// The Dock window always exists (also when auto-hidden).
    fn lowest_taskbar(&self) -> Option<WinId> {
        Some(WinId(DOCK_ID))
    }

    fn taskbar_above(&self, id: WinId) -> bool {
        self.level_of(id).is_some_and(logic::dock_above)
    }

    fn covered(&self, id: WinId, cursor: (i32, i32)) -> bool {
        let Ok(n) = u32::try_from(id.0) else { return false };
        let at = screens::space().px_quartz(cursor.0, cursor.1);
        let mut above = self.above.borrow_mut();
        let list = match &mut *above {
            Some((t, id, list)) if *id == n && t.elapsed() < ABOVE_FOR => list,
            slot => &mut slot.insert((Instant::now(), n, winlist::above(n))).2,
        };
        // What a click at the cursor would hit, asked only for the Dock.
        let (x, y) = screens::space().px_cocoa(cursor.0, cursor.1);
        let hit = || {
            NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(objc2_foundation::NSPoint::new(x, y), 0, self.mtm)
                as i64
        };
        logic::covered(list, winlist::own_pid(), at, |dock| hit() == dock)
    }

    fn fullscreen(&self) -> Vec<PixelRect> {
        let (raws, sp) = screens::read(self.mtm);
        let rects: Vec<PixelRect> = raws.iter().map(|s| sp.rect_px(s.frame)).collect();
        logic::fullscreen(&winlist::on_screen(), winlist::own_pid(), &rects, sp)
    }

    /// Nothing else at the sprites' level re-raises itself, so keeping the
    /// front sprites on top is keeping them in order.
    fn raise_front(&mut self, ids: &[WinId]) {
        self.order_front(ids);
    }

    /// AppKit orders a window front when it is shown and when it is clicked
    /// (a hovered sprite takes the click), which puts a snowman's body over
    /// its head. When `ids` are not the top of their level in that order,
    /// each one goes to the front in turn.
    fn order_front(&mut self, ids: &[WinId]) {
        let run = self.run_at(SPRITE_LEVEL);
        let want: Vec<WinId> = ids.iter().copied().filter(|id| run.contains(id)).collect();
        if run.ends_with(&want) {
            return;
        }
        for id in &want {
            if let Some(s) = self.wins.get(&id.0) {
                s.window.orderFrontRegardless();
            }
        }
    }

    fn stack_desktop(&mut self, ids: &[WinId]) {
        if ids.is_empty() {
            return;
        }
        for id in ids {
            if let Some(s) = self.wins.get(&id.0) {
                Self::set_level(s, DESKTOP_SPRITE_LEVEL);
            }
        }
        if stack_ok(&self.run_at(DESKTOP_SPRITE_LEVEL), ids) {
            return;
        }
        // Each one to the front of the level, in list order: back to front.
        for id in ids {
            if let Some(s) = self.wins.get(&id.0).filter(|s| s.shown) {
                s.window.orderFrontRegardless();
            }
        }
    }

    /// AppKit's run loop dispatches everything.
    fn pump(&mut self) {}
}

impl Drop for MacSprites {
    fn drop(&mut self) {
        for (_, s) in self.wins.drain() {
            s.window.orderOut(None);
            s.window.close();
        }
    }
}
