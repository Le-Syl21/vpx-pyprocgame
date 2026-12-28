//! Draws the display of the game in the score window of VPX.
//!
//! VPX does it itself for the shapes of the displays it knows (128x32, 192x64...). The displays of the games made with
//! SkeletonGame have others, 224x112 for example: we draw those.
use crate::plugin::{endpoint, vpx};
use common::api::*;
use common::host::{self, HOST};
use std::ffi::{c_int, c_void};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

/// Width and height of the shapes that VPX draws.
const KNOWN: [(usize, usize); 5] = [(8, 1), (4, 1), (3, 1), (16, 9), (3, 4)];

struct Texture {
    texture: *mut c_void,
    frame: u32,
    of: *const host::Frames,
}
// SAFETY: only used on the thread of the plugins
unsafe impl Send for Texture {}
static TEXTURE: Mutex<Texture> = Mutex::new(Texture { texture: std::ptr::null_mut(), frame: 0, of: std::ptr::null() });

pub static RENDERER: AncillaryRendererDef = AncillaryRendererDef {
    id: c"PyProcGame".as_ptr(),
    name: c"P-ROC games".as_ptr(),
    description: c"Displays of the P-ROC games that have an unusual size".as_ptr(),
    context: std::ptr::null_mut(),
    Render: Some(render),
};

/// VPX asks who can draw in a window.
unsafe extern "C" fn answer(_id: u32, _me: *mut c_void, data: *mut c_void) {
    // VPX asks it again for each table, before its script starts: nothing else tells the plugins that the table has changed
    crate::plugin::follow_table(false);
    // SAFETY: the message is a list to fill
    let msg = unsafe { &mut *data.cast::<GetAncillaryRendererMsg>() };
    if msg.window == WINDOW_SCORE {
        if msg.count < msg.maxEntryCount {
            // SAFETY: there is room for maxEntryCount items
            unsafe { *msg.entries.add(msg.count as usize) = RENDERER };
        }
        msg.count += 1;
    }
}

/// The largest rectangle of this shape in the middle of the window: x, y, width, height.
fn fit(width: f32, height: f32, window: (f32, f32)) -> [f32; 4] {
    let scale = (window.0 / width).min(window.1 / height);
    let (w, h) = (width * scale, height * scale);
    [(window.0 - w) / 2.0, (window.1 - h) / 2.0, w, h]
}

unsafe extern "C" fn render(ctx: *mut VPXRenderContext2D, _: *mut c_void) -> c_int {
    let Some(frames) = HOST.display.current().filter(|_| crate::plugin::playing()) else { return 0 };
    if KNOWN.iter().any(|(w, h)| frames.width * h == frames.height * w) {
        return 0;
    }
    let Some(vpx) = vpx() else { return 0 };
    let mut t = TEXTURE.lock().unwrap();
    let mono = frames.format == DISPLAY_LUM32F;
    // SAFETY: the context and the functions are those of VPX, on its thread; the frame has the size and the format given
    unsafe {
        let number = frames.number();
        if t.texture.is_null() || t.frame != number || !std::ptr::eq(t.of, frames) {
            let format = if mono { TEXTURE_BW32F } else { TEXTURE_SRGB8 };
            (vpx.UpdateTexture)(&mut t.texture, frames.width as c_int, frames.height as c_int, format, frames.last().as_ptr().cast());
            (t.frame, t.of) = (number, frames);
        }
        let ctx = &mut *ctx;
        (ctx.srcWidth, ctx.srcHeight) = (ctx.outWidth, ctx.outHeight);
        let [x, y, w, h] = fit(frames.width as f32, frames.height as f32, (ctx.outWidth, ctx.outHeight));
        let style = match (mono, frames.width) {
            (true, _) => STYLE_PLASMA,
            (false, ..=256) => STYLE_COLORIZED,
            _ => STYLE_SMOOTHED,
        };
        let draw = ctx.DrawDisplay;
        draw(ctx, style, std::ptr::null_mut(), 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, t.texture, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, x, y, w, h);
    }
    1
}

static QUESTION: AtomicU32 = AtomicU32::new(0);

/// Tells VPX to ask again who can draw.
unsafe fn tell(a: &MsgPluginAPI) {
    // SAFETY: strings that end by NUL
    unsafe {
        let id = (a.GetMsgID)(c"VPX".as_ptr(), c"AuxRendererChanged:1".as_ptr());
        (a.BroadcastMsg)(endpoint(), id, std::ptr::null_mut());
        (a.ReleaseMsgID)(id);
    }
}

/// When the plugin is loaded, on its thread.
pub fn open(a: &MsgPluginAPI) {
    // SAFETY: strings that end by NUL
    unsafe {
        let id = (a.GetMsgID)(c"VPX".as_ptr(), c"GetAuxRenderer:1".as_ptr());
        (a.SubscribeMsg)(endpoint(), id, answer, std::ptr::null_mut());
        QUESTION.store(id, Ordering::Relaxed);
        tell(a);
    }
}

/// When the plugin is unloaded, on its thread.
pub fn close(a: &MsgPluginAPI) {
    let id = QUESTION.load(Ordering::Relaxed);
    // SAFETY: subscribed by open
    unsafe {
        (a.UnsubscribeMsg)(id, answer, std::ptr::null_mut());
        (a.ReleaseMsgID)(id);
        tell(a);
    }
    let mut t = TEXTURE.lock().unwrap();
    if let Some(vpx) = vpx().filter(|_| !t.texture.is_null()) {
        // SAFETY: made by UpdateTexture
        unsafe { (vpx.DeleteTexture)(t.texture) };
    }
    *t = Texture { texture: std::ptr::null_mut(), frame: 0, of: std::ptr::null() };
}

#[cfg(test)]
mod tests {
    #[test]
    fn fits() {
        assert_eq!(super::fit(224.0, 112.0, (800.0, 200.0)), [200.0, 0.0, 400.0, 200.0]);
        assert_eq!(super::fit(224.0, 112.0, (448.0, 448.0)), [0.0, 112.0, 448.0, 224.0]);
    }
}
