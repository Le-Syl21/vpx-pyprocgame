//! The plugin API of VPX (plugins/plugins/*.h), limited to what this plugin uses.
//! `tests/layout.cpp` checks the sizes and the offsets against the real headers.
#![allow(non_snake_case, missing_docs)]
use std::ffi::{c_char, c_int, c_uint, c_void};

pub type MsgCallback = unsafe extern "C" fn(msg: c_uint, context: *mut c_void, data: *mut c_void);
pub type TimerCallback = unsafe extern "C" fn(data: *mut c_void);

#[repr(C)]
pub struct MsgPluginAPI {
    pub version: c_int,
    pub GetPluginEndpoint: unsafe extern "C" fn(*const c_char) -> c_uint,
    pub GetEndpointInfo: unsafe extern "C" fn(u32, *mut c_void),
    pub GetMsgID: unsafe extern "C" fn(*const c_char, *const c_char) -> c_uint,
    pub SubscribeMsg: unsafe extern "C" fn(u32, c_uint, MsgCallback, *mut c_void),
    pub UnsubscribeMsg: unsafe extern "C" fn(c_uint, MsgCallback, *mut c_void),
    pub BroadcastMsg: unsafe extern "C" fn(u32, c_uint, *mut c_void),
    pub SendMsg: unsafe extern "C" fn(u32, c_uint, u32, *mut c_void),
    pub ReleaseMsgID: unsafe extern "C" fn(c_uint),
    pub RegisterSetting: unsafe extern "C" fn(u32, *mut MsgSettingDef),
    pub SaveSetting: unsafe extern "C" fn(u32, *mut MsgSettingDef),
    pub RunOnMainThread: unsafe extern "C" fn(u32, f64, TimerCallback, *mut c_void),
    pub FlushPendingCallbacks: unsafe extern "C" fn(u32),
}

pub const SETTING_FOLDER: c_int = 4;

/// A setting that holds a folder.
#[repr(C)]
pub struct MsgSettingDef {
    pub propId: *const c_char,
    pub name: *const c_char,
    pub description: *const c_char,
    pub isUserEditable: c_int,
    pub kind: c_int,
    pub defVal: *const c_char,
    pub Get: extern "C" fn() -> *const c_char,
    pub Set: extern "C" fn(*const c_char),
    /// The union of the header is larger for the other kinds
    pub unused: [usize; 2],
}
// SAFETY: only handed to the host, that uses it on its main thread
unsafe impl Sync for MsgSettingDef {}

/// One element of a page of the menu of VPX (PagedUIPlugin.h).
#[repr(C)]
pub struct PagedUIItemDef {
    pub kind: c_int,
    pub id: *const c_char,
    pub label: *const c_char,
    pub tooltip: *const c_char,
    pub flags: c_uint,
    pub storage: c_int,
    pub context: *mut c_void,
    /// The union of the kinds that hold a value
    pub value: [usize; 6],
}
pub const PAGEDUI_ITEM_MARKDOWN: c_int = 2;

#[repr(C)]
pub struct PagedUIPageInfo {
    pub id: *const c_char,
    pub title: *const c_char,
    pub info: *const c_char,
}

/// A set of pages that a plugin adds to the menu of VPX.
#[repr(C)]
pub struct PagedUISheetDef {
    pub version: c_int,
    pub id: *const c_char,
    pub name: *const c_char,
    pub description: *const c_char,
    pub context: *mut c_void,
    pub GetPageCount: unsafe extern "C" fn(*mut c_void) -> c_uint,
    pub GetPageInfo: unsafe extern "C" fn(*mut c_void, c_uint, *mut PagedUIPageInfo),
    pub GetItemCount: unsafe extern "C" fn(*mut c_void, *const c_char) -> c_uint,
    pub GetItems: unsafe extern "C" fn(*mut c_void, *const c_char, *mut PagedUIItemDef),
    pub BeginEdit: *const c_void,
    pub CommitEdit: *const c_void,
    pub EndEdit: *const c_void,
    pub IsDirty: *const c_void,
    pub isRoot: c_int,
}
#[repr(C)]
pub struct PagedUIPluginAPI {
    pub version: c_int,
    pub RegisterSheet: unsafe extern "C" fn(u32, *const PagedUISheetDef),
    pub UnregisterSheet: unsafe extern "C" fn(u32, *const c_char),
    pub RequestSheetRefresh: unsafe extern "C" fn(u32, *const c_char),
}

#[repr(C)]
pub struct LoggingPluginAPI {
    pub version: c_int,
    pub Log: unsafe extern "C" fn(*const c_char, *const c_char, c_int, c_uint, *const c_char),
}

#[repr(C)]
pub struct VPXInfo {
    pub path: *const c_char,
    pub prefPath: *const c_char,
}
#[repr(C)]
pub struct VPXTableInfo {
    pub path: *const c_char,
    pub tableWidth: f32,
    pub tableHeight: f32,
}
/// The first functions of the table; the next ones are not used.
#[repr(C)]
pub struct VPXPluginAPI {
    pub version: c_int,
    pub GetVpxInfo: unsafe extern "C" fn(*mut VPXInfo),
    pub GetTableInfo: unsafe extern "C" fn(*mut VPXTableInfo),
    /// Messages, views, inputs, time, encoded pictures
    _others: [*const c_void; 9],
    pub UpdateTexture: unsafe extern "C" fn(*mut *mut c_void, c_int, c_int, c_int, *const c_void),
    pub GetTextureInfo: *const c_void,
    pub DeleteTexture: unsafe extern "C" fn(*mut c_void),
}
pub const TEXTURE_BW32F: c_int = 0;
pub const TEXTURE_SRGB8: c_int = 1;
pub const WINDOW_SCORE: c_int = 2;
pub const STYLE_PLASMA: c_int = 1;
pub const STYLE_SMOOTHED: c_int = 8;
pub const STYLE_COLORIZED: c_int = 10;

#[repr(C)]
pub struct VPXRenderContext2D {
    pub window: c_int,
    pub srcWidth: f32,
    pub srcHeight: f32,
    pub is2D: c_int,
    pub outWidth: f32,
    pub outHeight: f32,
    pub DrawImage: *const c_void,
    /// Style; glass: texture, tint, roughness, area, ambient; display: texture, tint, brightness, alpha, padding; rectangle
    #[rustfmt::skip]
    #[allow(clippy::type_complexity)]
    pub DrawDisplay: unsafe extern "C" fn(*mut VPXRenderContext2D, c_int,
        *mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32, f32, f32,
        *mut c_void, f32, f32, f32, f32, f32, f32, f32, f32, f32,
        f32, f32, f32, f32),
    pub DrawSegDisplay: *const c_void,
    pub rendererData: *mut c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AncillaryRendererDef {
    pub id: *const c_char,
    pub name: *const c_char,
    pub description: *const c_char,
    pub context: *mut c_void,
    pub Render: Option<unsafe extern "C" fn(*mut VPXRenderContext2D, *mut c_void) -> c_int>,
}
// SAFETY: strings that are never freed
unsafe impl Sync for AncillaryRendererDef {}
#[repr(C)]
pub struct GetAncillaryRendererMsg {
    pub window: c_int,
    pub maxEntryCount: c_uint,
    pub count: c_uint,
    pub entries: *mut AncillaryRendererDef,
}

// ---- Script objects

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ScriptTypeNameDef {
    pub name: *const c_char,
    pub id: c_uint,
}
#[repr(C)]
pub struct ScriptArrayDef {
    pub name: ScriptTypeNameDef,
    pub kind: ScriptTypeNameDef,
    pub nDimensions: c_uint,
    pub lowerBounds: [c_int; 10],
}
/// Followed by one length per dimension, then the data.
#[repr(C)]
pub struct ScriptArray {
    pub Release: unsafe extern "C" fn(*mut ScriptArray),
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ScriptString {
    pub Release: unsafe extern "C" fn(*mut ScriptString),
    pub string: *mut c_char,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub union ScriptVariant {
    pub vBool: c_char,
    pub vInt: c_int,
    pub vDouble: f64,
    pub vString: ScriptString,
    pub vArray: *mut ScriptArray,
    pub vObject: *mut c_void,
}
pub const MAX_ARGS: usize = 16;
pub type Call = unsafe extern "C" fn(me: *mut c_void, member: c_int, args: *mut ScriptVariant, ret: *mut ScriptVariant);
#[repr(C)]
#[derive(Clone, Copy)]
pub struct ScriptClassMemberDef {
    pub name: ScriptTypeNameDef,
    pub kind: ScriptTypeNameDef,
    pub nArgs: c_uint,
    pub callArgType: [ScriptTypeNameDef; MAX_ARGS],
    pub Call: Call,
}
/// Followed by `nMembers` members.
#[repr(C)]
pub struct ScriptClassDef {
    pub name: ScriptTypeNameDef,
    pub CreateObject: Option<unsafe extern "C" fn() -> *mut c_void>,
    pub nMembers: c_uint,
    pub members: [ScriptClassMemberDef; 0],
}
#[repr(C)]
pub struct ScriptablePluginAPI {
    pub version: c_int,
    pub RegisterScriptClass: unsafe extern "C" fn(*mut ScriptClassDef),
    pub RegisterScriptTypeAlias: unsafe extern "C" fn(*const c_char, *const c_char),
    pub RegisterScriptArrayType: unsafe extern "C" fn(*mut ScriptArrayDef),
    pub SubmitTypeLibrary: unsafe extern "C" fn(c_uint),
    pub UnregisterScriptClass: unsafe extern "C" fn(*mut ScriptClassDef),
    pub UnregisterScriptTypeAlias: unsafe extern "C" fn(*const c_char),
    pub UnregisterScriptArrayType: unsafe extern "C" fn(*mut ScriptArrayDef),
    pub OnError: unsafe extern "C" fn(c_uint, *const c_char),
    pub SetCOMObjectOverride: unsafe extern "C" fn(*const c_char, *const ScriptClassDef),
    pub GetClassDef: unsafe extern "C" fn(*const c_char) -> *mut ScriptClassDef,
}

// ---- Controller: displays and sound

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct CtlResId {
    pub endpointId: u32,
    pub resId: u32,
}
impl CtlResId {
    pub const NONE: Self = Self { endpointId: 0, resId: 0 };
}

/// What the lists of controllers, displays and sounds look like.
#[repr(C)]
pub struct GetListMsg<T> {
    pub maxEntryCount: c_uint,
    pub count: c_uint,
    pub entries: *mut T,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ControllerDef {
    pub endpointId: u32,
    pub gameId: *const c_char,
}

pub const STATE_UINT8: c_int = 1;
pub const STATE_FLOAT: c_int = 9;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StateDef {
    pub name: *const c_char,
    pub desc: *const c_char,
    pub mappingId: u32,
    pub dataFormat: c_int,
    /// 0: custom, 1: switch, 2: brightness
    pub semanticType: c_int,
    pub callContext: *mut c_void,
    pub GetState: Option<unsafe extern "C" fn(*mut c_void, *mut c_void)>,
    pub SetState: Option<unsafe extern "C" fn(*mut c_void, *const c_void)>,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct StateSrcId {
    pub id: CtlResId,
    pub name: *const c_char,
    pub desc: *const c_char,
    pub nStates: c_uint,
    pub stateDefs: *const StateDef,
}

pub const DISPLAY_LUM32F: c_uint = 1;
pub const DISPLAY_SRGB888: c_uint = 2;
pub const HARDWARE_NEON_PLASMA: u32 = 0x0001_0000;
pub const HARDWARE_RGB_LED: u32 = 0x0003_0000;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DisplayFrame {
    pub frameId: c_uint,
    pub frame: *const c_void,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DisplaySrcId {
    pub id: CtlResId,
    pub overrideId: CtlResId,
    pub width: c_uint,
    pub height: c_uint,
    pub hardware: u32,
    pub callContext: *mut c_void,
    pub frameFormat: c_uint,
    pub GetRenderFrame: Option<unsafe extern "C" fn(*mut c_void) -> DisplayFrame>,
    pub identifyFormat: c_uint,
    pub GetIdentifyFrame: Option<unsafe extern "C" fn(*mut c_void) -> DisplayFrame>,
}

pub const SEG_14_DOT_COMMA: c_int = 7;
pub const SEG_NEON_PLASMA: u32 = 0x0001_0000;
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SegDisplayFrame {
    pub frameId: c_uint,
    pub frame: *const f32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SegSrcId {
    pub id: CtlResId,
    pub groupId: CtlResId,
    pub hardware: u32,
    pub nElements: c_uint,
    pub elementType: [c_int; 32],
    pub callContext: *mut c_void,
    pub GetState: Option<unsafe extern "C" fn(*mut c_void) -> SegDisplayFrame>,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct AudioSrcId {
    pub id: CtlResId,
    pub overrideId: CtlResId,
    pub name: *const c_char,
    pub desc: *const c_char,
    pub target: c_uint,
}
#[repr(C)]
pub struct GetAudioOutputMsg {
    pub target: c_uint,
    pub sampleRate: c_uint,
}
pub const STEREO: c_uint = 1;
pub const SAMPLE_FLOAT: c_uint = 1;
#[repr(C)]
pub struct AudioUpdateMsg {
    pub sourceId: CtlResId,
    pub streamId: CtlResId,
    pub channelFormat: c_uint,
    pub sampleFormat: c_uint,
    pub sampleRate: f64,
    pub volume: f32,
    pub bufferSize: c_uint,
    pub buffer: *mut u8,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::mem::{offset_of as o, size_of};

    /// Same output as tests/layout.cpp, compiled with the headers of VPX.
    #[test]
    fn layout() {
        let rows: Vec<(&str, usize, Vec<usize>)> = vec![
            ("MsgPluginAPI", size_of::<MsgPluginAPI>(), vec![o!(MsgPluginAPI, GetMsgID), o!(MsgPluginAPI, ReleaseMsgID), o!(MsgPluginAPI, RegisterSetting), o!(MsgPluginAPI, RunOnMainThread), o!(MsgPluginAPI, FlushPendingCallbacks)]),
            ("MsgSettingDef", size_of::<MsgSettingDef>(), vec![o!(MsgSettingDef, kind), o!(MsgSettingDef, defVal), o!(MsgSettingDef, Set)]),
            ("PagedUIItemDef", size_of::<PagedUIItemDef>(), vec![o!(PagedUIItemDef, id), o!(PagedUIItemDef, label), o!(PagedUIItemDef, context), o!(PagedUIItemDef, value), PAGEDUI_ITEM_MARKDOWN as usize]),
            ("PagedUIPageInfo", size_of::<PagedUIPageInfo>(), vec![o!(PagedUIPageInfo, title), o!(PagedUIPageInfo, info)]),
            ("PagedUISheetDef", size_of::<PagedUISheetDef>(), vec![o!(PagedUISheetDef, context), o!(PagedUISheetDef, GetPageCount), o!(PagedUISheetDef, GetItems), o!(PagedUISheetDef, BeginEdit), o!(PagedUISheetDef, isRoot)]),
            ("PagedUIPluginAPI", size_of::<PagedUIPluginAPI>(), vec![o!(PagedUIPluginAPI, RegisterSheet), o!(PagedUIPluginAPI, UnregisterSheet)]),
            ("VPXPluginAPI", 0, vec![o!(VPXPluginAPI, GetVpxInfo), o!(VPXPluginAPI, GetTableInfo), o!(VPXPluginAPI, UpdateTexture), o!(VPXPluginAPI, DeleteTexture)]),
            ("VPXRenderContext2D", size_of::<VPXRenderContext2D>(), vec![o!(VPXRenderContext2D, outWidth), o!(VPXRenderContext2D, DrawDisplay), STYLE_PLASMA as usize, STYLE_SMOOTHED as usize, STYLE_COLORIZED as usize]),
            ("AncillaryRendererDef", size_of::<AncillaryRendererDef>(), vec![o!(AncillaryRendererDef, Render)]),
            ("GetAncillaryRendererMsg", size_of::<GetAncillaryRendererMsg>(), vec![o!(GetAncillaryRendererMsg, count), o!(GetAncillaryRendererMsg, entries), WINDOW_SCORE as usize, TEXTURE_BW32F as usize, TEXTURE_SRGB8 as usize]),
            ("ScriptArrayDef", size_of::<ScriptArrayDef>(), vec![o!(ScriptArrayDef, kind), o!(ScriptArrayDef, nDimensions), o!(ScriptArrayDef, lowerBounds)]),
            ("ScriptVariant", size_of::<ScriptVariant>(), vec![]),
            ("ScriptClassMemberDef", size_of::<ScriptClassMemberDef>(), vec![o!(ScriptClassMemberDef, nArgs), o!(ScriptClassMemberDef, callArgType), o!(ScriptClassMemberDef, Call)]),
            ("ScriptClassDef", size_of::<ScriptClassDef>(), vec![o!(ScriptClassDef, CreateObject), o!(ScriptClassDef, nMembers), o!(ScriptClassDef, members)]),
            ("ScriptablePluginAPI", size_of::<ScriptablePluginAPI>(), vec![o!(ScriptablePluginAPI, SubmitTypeLibrary), o!(ScriptablePluginAPI, SetCOMObjectOverride)]),
            ("ControllerDef", size_of::<ControllerDef>(), vec![o!(ControllerDef, gameId)]),
            ("GetDisplaySrcMsg", size_of::<GetListMsg<DisplaySrcId>>(), vec![o!(GetListMsg<DisplaySrcId>, count), o!(GetListMsg<DisplaySrcId>, entries)]),
            ("DisplaySrcId", size_of::<DisplaySrcId>(), vec![o!(DisplaySrcId, width), o!(DisplaySrcId, hardware), o!(DisplaySrcId, callContext), o!(DisplaySrcId, GetRenderFrame), o!(DisplaySrcId, GetIdentifyFrame)]),
            ("StateDef", size_of::<StateDef>(), vec![o!(StateDef, mappingId), o!(StateDef, dataFormat), o!(StateDef, callContext), o!(StateDef, GetState), STATE_FLOAT as usize]),
            ("StateSrcId", size_of::<StateSrcId>(), vec![o!(StateSrcId, name), o!(StateSrcId, nStates), o!(StateSrcId, stateDefs)]),
            ("SegSrcId", size_of::<SegSrcId>(), vec![o!(SegSrcId, groupId), o!(SegSrcId, nElements), o!(SegSrcId, elementType), o!(SegSrcId, callContext), o!(SegSrcId, GetState), SEG_14_DOT_COMMA as usize]),
            ("AudioSrcId", size_of::<AudioSrcId>(), vec![o!(AudioSrcId, name), o!(AudioSrcId, target)]),
            ("AudioUpdateMsg", size_of::<AudioUpdateMsg>(), vec![o!(AudioUpdateMsg, channelFormat), o!(AudioUpdateMsg, sampleRate), o!(AudioUpdateMsg, volume), o!(AudioUpdateMsg, buffer)]),
        ];
        let text: String = rows.iter().map(|(n, s, f)| format!("{n} {s}{}\n", f.iter().map(|v| format!(" {v}")).collect::<String>())).collect();
        assert_eq!(text, include_str!("../../tests/layout.txt"));
    }
}
