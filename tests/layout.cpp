// Checks src/api.rs against the headers of VPX: prints "name size offsets..." for each struct
#include <cstdarg>
#include <cstddef>
#include <cstdio>
#include <string>
#include "MsgPlugin.h"
#include "ControllerPlugin.h"
#include "ScriptablePlugin.h"
#include "LoggingPlugin.h"
#include "VPXPlugin.h"
#include "PagedUIPlugin.h"
#define O(s, f) offsetof(s, f)
template <class... A> void show(const char* n, size_t size, A... a) { printf("%s %zu", n, size); (printf(" %zu", (size_t)a), ...); printf("\n"); }
int main() {
   show("MsgPluginAPI", sizeof(MsgPluginAPI), O(MsgPluginAPI, GetMsgID), O(MsgPluginAPI, ReleaseMsgID), O(MsgPluginAPI, RegisterSetting), O(MsgPluginAPI, RunOnMainThread), O(MsgPluginAPI, FlushPendingCallbacks));
   show("MsgSettingDef", sizeof(MsgSettingDef), O(MsgSettingDef, type), O(MsgSettingDef, folderDef), O(MsgSettingDef, folderDef.Set));
   show("PagedUIItemDef", sizeof(PagedUIItemDef), O(PagedUIItemDef, id), O(PagedUIItemDef, label), O(PagedUIItemDef, context), O(PagedUIItemDef, floatProp), PAGEDUI_ITEM_MARKDOWN);
   show("PagedUIPageInfo", sizeof(PagedUIPageInfo), O(PagedUIPageInfo, title), O(PagedUIPageInfo, info));
   show("PagedUISheetDef", sizeof(PagedUISheetDef), O(PagedUISheetDef, context), O(PagedUISheetDef, GetPageCount), O(PagedUISheetDef, GetItems), O(PagedUISheetDef, BeginEdit), O(PagedUISheetDef, isRoot));
   show("PagedUIPluginAPI", sizeof(PagedUIPluginAPI), O(PagedUIPluginAPI, RegisterSheet), O(PagedUIPluginAPI, UnregisterSheet));
   show("VPXPluginAPI", 0, O(VPXPluginAPI, GetVpxInfo), O(VPXPluginAPI, GetTableInfo), O(VPXPluginAPI, UpdateTexture), O(VPXPluginAPI, DeleteTexture));
   show("VPXRenderContext2D", sizeof(VPXRenderContext2D), O(VPXRenderContext2D, outWidth), O(VPXRenderContext2D, DrawDisplay), VPXDMDStyle_Plasma, VPXDMDStyle_Smoothed, VPXDMDStyle_Colorized);
   show("AncillaryRendererDef", sizeof(AncillaryRendererDef), O(AncillaryRendererDef, Render));
   show("GetAncillaryRendererMsg", sizeof(GetAncillaryRendererMsg), O(GetAncillaryRendererMsg, count), O(GetAncillaryRendererMsg, entries), VPXWINDOW_ScoreView, VPXTEXFMT_BW32F, VPXTEXFMT_sRGB8);
   show("ScriptArrayDef", sizeof(ScriptArrayDef), O(ScriptArrayDef, type), O(ScriptArrayDef, nDimensions), O(ScriptArrayDef, lowerBounds));
   show("ScriptVariant", sizeof(ScriptVariant));
   show("ScriptClassMemberDef", sizeof(ScriptClassMemberDef), O(ScriptClassMemberDef, nArgs), O(ScriptClassMemberDef, callArgType), O(ScriptClassMemberDef, Call));
   show("ScriptClassDef", sizeof(ScriptClassDef), O(ScriptClassDef, CreateObject), O(ScriptClassDef, nMembers), O(ScriptClassDef, members));
   show("ScriptablePluginAPI", sizeof(ScriptablePluginAPI), O(ScriptablePluginAPI, SubmitTypeLibrary), O(ScriptablePluginAPI, SetCOMObjectOverride));
   show("ControllerDef", sizeof(ControllerDef), O(ControllerDef, gameId));
   show("GetDisplaySrcMsg", sizeof(GetDisplaySrcMsg), O(GetDisplaySrcMsg, count), O(GetDisplaySrcMsg, entries));
   show("DisplaySrcId", sizeof(DisplaySrcId), O(DisplaySrcId, width), O(DisplaySrcId, hardware), O(DisplaySrcId, callContext), O(DisplaySrcId, GetRenderFrame), O(DisplaySrcId, GetIdentifyFrame));
   show("StateDef", sizeof(StateDef), O(StateDef, mappingId), O(StateDef, dataFormat), O(StateDef, callContext), O(StateDef, GetState), CTLPI_STATE_FORMAT_FLOAT);
   show("StateSrcId", sizeof(StateSrcId), O(StateSrcId, name), O(StateSrcId, nStates), O(StateSrcId, stateDefs));
   show("SegSrcId", sizeof(SegSrcId), O(SegSrcId, groupId), O(SegSrcId, nElements), O(SegSrcId, elementType), O(SegSrcId, callContext), O(SegSrcId, GetState), CTLPI_SEG_LAYOUT_14DC);
   show("AudioSrcId", sizeof(AudioSrcId), O(AudioSrcId, name), O(AudioSrcId, target));
   show("AudioUpdateMsg", sizeof(AudioUpdateMsg), O(AudioUpdateMsg, channelFormat), O(AudioUpdateMsg, sampleRate), O(AudioUpdateMsg, volume), O(AudioUpdateMsg, buffer));
}
