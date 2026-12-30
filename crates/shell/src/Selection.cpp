#define NOMINMAX
#include <windows.h>
#include <shlobj.h>
#include <shlwapi.h>
#include <exdisp.h>
#include <wrl/client.h>
#include <algorithm>
using namespace Microsoft::WRL;
using namespace std;
void check(HRESULT hr){if(FAILED(hr))throw hr;}
extern "C" int selected_icons(RECT* boxes,int cap) noexcept {
 if(FAILED(CoInitializeEx(nullptr,COINIT_APARTMENTTHREADED)))return -1;
 struct Cleanup{~Cleanup(){CoUninitialize();}} cleanup;
 try{
 ComPtr<IShellWindows> shell;
 check(CoCreateInstance(CLSID_ShellWindows,nullptr,CLSCTX_ALL,IID_PPV_ARGS(&shell)));
 VARIANT loc{},root{};loc.vt=VT_I4;loc.lVal=CSIDL_DESKTOP;
 long handle=0;ComPtr<IDispatch> disp;
 check(shell->FindWindowSW(&loc,&root,SWC_DESKTOP,&handle,SWFO_NEEDDISPATCH,&disp));
 if(!disp)throw E_FAIL;
 ComPtr<IServiceProvider> provider;check(disp.As(&provider));
 ComPtr<IShellBrowser> browser;check(provider->QueryService(SID_STopLevelBrowser,IID_PPV_ARGS(&browser)));
 ComPtr<IShellView> view;check(browser->QueryActiveShellView(&view));
 ComPtr<IFolderView2> fv;check(view.As(&fv));

 POINT origin{},step{};int size=0; HWND window{};check(view->GetWindow(&window));
 if(!ClientToScreen(window,&origin))throw E_FAIL;
 FOLDERVIEWMODE mode;check(fv->GetViewModeAndIconSize(&mode,&size));
 check(fv->GetSpacing(&step));

 int count=0;check(fv->ItemCount(SVGIO_SELECTION,&count));if(!count)return 0;
 ComPtr<IEnumIDList> items;
 check(fv->Items(SVGIO_SELECTION,IID_PPV_ARGS(&items)));
 if(!items)return -1;
 int n=0;
 while(n<cap){
  PITEMID_CHILD id=nullptr;
  if(items->Next(1,&id,nullptr)!=S_OK||!id)break;
  POINT p{};auto hr=fv->GetItemPosition(id,&p);CoTaskMemFree(id);
  if(FAILED(hr))continue;
  p.x+=origin.x;p.y+=origin.y;
  int margin=max(0L,(step.x-size)/2);
  boxes[n++]={p.x-margin,p.y,p.x+size+margin,p.y+max((long)size,step.y-6)};
 }
 return n;
 }catch(...){return -1;}
}


