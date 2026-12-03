//! The material of the popup cards and of the main window's sidebar
//! (`Shell::card_glass`): a system glass view behind the window's own
//! pixels. These are egui windows with a transparent surface, so a view
//! ordered below the content view shows through wherever the UI paints
//! only a translucent tint.
//!
//! macOS 26 has `NSGlassEffectView` (Liquid Glass); older systems get an
//! `NSVisualEffectView` that blurs what is behind the window.

use crate::logic::FRONT_LEVEL;
use fp_platform::CardGlass;
use objc2::rc::Retained;
use objc2::runtime::AnyClass;
use objc2::{MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSApp, NSAppearance, NSAppearanceCustomization, NSAppearanceNameDarkAqua, NSGlassEffectView, NSView,
    NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState, NSVisualEffectView, NSWindow,
    NSWindowOrderingMode,
};
use objc2_foundation::{NSPoint, NSRect, NSSize};

/// One card's material view and what it was last given.
pub struct Pane {
    title: String,
    view: Retained<NSView>,
    glass: Option<Retained<NSGlassEffectView>>,
    rect: [f64; 4],
    radius: f64,
    opacity: f64,
}

/// Gives every pane in `want` its material view and drops the views of
/// cards that are gone (their windows closed with them).
pub fn apply(mtm: MainThreadMarker, panes: &mut Vec<Pane>, want: &[CardGlass]) {
    // A window that stays (the main one, hidden) must not keep its view.
    for p in panes.iter().filter(|p| !want.iter().any(|w| w.window == p.title)) {
        p.view.removeFromSuperview();
    }
    panes.retain(|p| p.view.window().is_some() && want.iter().any(|w| w.window == p.title));
    for w in want {
        let known = panes.iter().position(|p| p.title == w.window);
        let k = match known {
            Some(k) => k,
            None => {
                let Some(pane) = window(mtm, &w.window).and_then(|win| install(mtm, &win, w)) else { continue };
                panes.push(pane);
                panes.len() - 1
            }
        };
        let p = &mut panes[k];
        if p.rect != w.rect {
            p.rect = w.rect;
            // SAFETY: the frame view is only read while this call holds it.
            if let Some(host) = unsafe { p.view.superview() } {
                p.view.setFrame(frame(&host, w.rect));
            }
        }
        if p.radius != w.radius {
            p.radius = w.radius;
            round(p, w.radius);
        }
        if p.opacity != w.opacity {
            p.opacity = w.opacity;
            p.view.setAlphaValue(w.opacity);
        }
    }
}

/// `Shell::hold_card`: the window titled `title` with its top-left corner at
/// the Cocoa point `top_left`. AppKit pushes a window below the main menu
/// level down under the menu bar, so the card is lifted first.
pub fn hold(mtm: MainThreadMarker, title: &str, top_left: (f64, f64)) {
    let Some(w) = window(mtm, title) else { return };
    if (w.level() as i64) < FRONT_LEVEL {
        w.setLevel(FRONT_LEVEL as isize);
    }
    let f = w.frame();
    let at = NSPoint::new(top_left.0, top_left.1);
    if (f.origin.x - at.x).abs() > 0.5 || (f.origin.y + f.size.height - at.y).abs() > 0.5 {
        w.setFrameTopLeftPoint(at);
    }
}

/// This app's window with the title `title`.
fn window(mtm: MainThreadMarker, title: &str) -> Option<Retained<NSWindow>> {
    NSApp(mtm).windows().iter().find(|w| w.title().to_string() == title)
}

/// The pane's frame in `host`, whose origin is its bottom-left corner.
fn frame(host: &NSView, [x, y, w, h]: [f64; 4]) -> NSRect {
    let top = host.bounds().size.height;
    NSRect::new(NSPoint::new(x, top - y - h), NSSize::new(w, h))
}

fn round(p: &Pane, radius: f64) {
    match &p.glass {
        Some(g) => g.setCornerRadius(radius),
        None => {
            if let Some(layer) = p.view.layer() {
                layer.setCornerRadius(radius);
                layer.setMasksToBounds(true);
            }
        }
    }
}

/// A material view below the window's content view, not yet sized.
fn install(mtm: MainThreadMarker, win: &NSWindow, w: &CardGlass) -> Option<Pane> {
    let content = win.contentView()?;
    // SAFETY: the frame view outlives its content view's use here.
    let host = unsafe { content.superview() }?;
    let rect = frame(&host, w.rect);
    let (view, glass) = if AnyClass::get(c"NSGlassEffectView").is_some() {
        let g = NSGlassEffectView::initWithFrame(NSGlassEffectView::alloc(mtm), rect);
        (Retained::into_super(g.clone()), Some(g))
    } else {
        let v = NSVisualEffectView::initWithFrame(NSVisualEffectView::alloc(mtm), rect);
        v.setMaterial(NSVisualEffectMaterial::HUDWindow);
        v.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
        // A card never becomes the key window: the material must not dim.
        v.setState(NSVisualEffectState::Active);
        v.setWantsLayer(true);
        (Retained::into_super(v), None)
    };
    // The cards are dark with white text whatever the system appearance is.
    // SAFETY: reading an immutable framework constant.
    view.setAppearance(NSAppearance::appearanceNamed(unsafe { NSAppearanceNameDarkAqua }).as_deref());
    view.setAlphaValue(w.opacity);
    host.addSubview_positioned_relativeTo(&view, NSWindowOrderingMode::Below, Some(&content));
    let pane = Pane { title: w.window.clone(), view, glass, rect: w.rect, radius: w.radius, opacity: w.opacity };
    round(&pane, w.radius);
    Some(pane)
}
