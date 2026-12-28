//! The page of the plugin in the in-game menu of VPX (F12): where to find the games, the documentation and the people.
use common::api::*;
use std::ffi::{CStr, c_char, c_uint, c_void};
use std::ptr::null;

const ID: &CStr = c"help";
const NAME: &CStr = c"Help and links";
const TEXT: &CStr = c"## Put a game next to a table\n\
A folder named pyprocgame, next to the table, holds the P-ROC game. Its display and its sounds then replace those of PinMAME for this table.\n\
\n\
  * [What to download for each game](https://github.com/Le-Syl21/vpx-pyprocgame/blob/main/docs/GAMES.md)\n\
  * Films of the games: [le-syl21.github.io/vpx-pyprocgame](https://le-syl21.github.io/vpx-pyprocgame/)\n\
  * [Write or change a game, in Python 3](https://github.com/Le-Syl21/vpx-pyprocgame#write-or-change-a-game)\n\
\n\
## A question, a problem\n\
  * Discord: [discord.gg/tjYBHHgaWV](https://discord.gg/tjYBHHgaWV)\n\
  * GitHub: [github.com/Le-Syl21/vpx-pyprocgame](https://github.com/Le-Syl21/vpx-pyprocgame)\n";

unsafe extern "C" fn one_page(_: *mut c_void) -> c_uint {
    1
}
unsafe extern "C" fn page(_: *mut c_void, _: c_uint, info: *mut PagedUIPageInfo) {
    // SAFETY: a structure of VPX, to fill
    unsafe { info.write(PagedUIPageInfo { id: ID.as_ptr(), title: NAME.as_ptr(), info: null() }) }
}
/// A single text: the size of an item then does not matter, should it change in a next version of VPX.
unsafe extern "C" fn one_item(_: *mut c_void, _: *const c_char) -> c_uint {
    1
}
unsafe extern "C" fn item(_: *mut c_void, _: *const c_char, item: *mut PagedUIItemDef) {
    // SAFETY: a structure of VPX, already empty, whose first members are filled
    unsafe {
        (&raw mut (*item).kind).write(PAGEDUI_ITEM_MARKDOWN);
        (&raw mut (*item).id).write(c"links".as_ptr());
        (&raw mut (*item).label).write(TEXT.as_ptr());
    }
}

/// Adds the page. A VPX without this menu does not answer: there is no page then.
pub fn open(ui: *const PagedUIPluginAPI, plugin: u32) {
    // SAFETY: the table of functions of VPX, or null; VPX copies the definition
    unsafe {
        let Some(ui) = ui.as_ref().filter(|u| u.version == 1) else { return };
        (ui.RegisterSheet)(
            plugin,
            &PagedUISheetDef {
                version: 1,
                id: ID.as_ptr(),
                name: NAME.as_ptr(),
                description: c"Games to download, films, Discord".as_ptr(),
                context: std::ptr::null_mut(),
                GetPageCount: one_page,
                GetPageInfo: page,
                GetItemCount: one_item,
                GetItems: item,
                BeginEdit: null(),
                CommitEdit: null(),
                EndEdit: null(),
                IsDirty: null(),
                isRoot: 0,
            },
        );
    }
}

pub fn close(ui: *const PagedUIPluginAPI, plugin: u32) {
    // SAFETY: the table of functions of VPX, or null
    unsafe {
        if let Some(ui) = ui.as_ref().filter(|u| u.version == 1) {
            (ui.UnregisterSheet)(plugin, ID.as_ptr());
        }
    }
}
