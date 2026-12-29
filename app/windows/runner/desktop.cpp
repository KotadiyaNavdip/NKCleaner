#include "desktop.h"

#include <flutter/standard_method_codec.h>
#include <windowsx.h>

#include <utility>

#include "resource.h"

namespace {

constexpr UINT kIconMessage = WM_APP + 1;

enum MenuItem : UINT { kOpen = 1, kScan, kQuit };

std::wstring Wide(const std::string& text) {
  int length = static_cast<int>(text.size());
  int size = MultiByteToWideChar(CP_UTF8, 0, text.data(), length, nullptr, 0);
  std::wstring wide(size, L'\0');
  MultiByteToWideChar(CP_UTF8, 0, text.data(), length, wide.data(), size);
  return wide;
}

const flutter::EncodableValue* Find(const flutter::EncodableValue* arguments,
                                    const char* key) {
  const auto* map = std::get_if<flutter::EncodableMap>(arguments);
  if (!map) return nullptr;
  auto it = map->find(flutter::EncodableValue(key));
  return it == map->end() ? nullptr : &it->second;
}

std::wstring TextOf(const flutter::EncodableValue* arguments,
                    const char* key) {
  const auto* text = std::get_if<std::string>(Find(arguments, key));
  return text ? Wide(*text) : std::wstring();
}

template <size_t N>
void Copy(wchar_t (&to)[N], const std::wstring& from) {
  lstrcpynW(to, from.c_str(), static_cast<int>(N));
}

}  // namespace

Desktop::Desktop(HWND window, flutter::BinaryMessenger* messenger,
                 bool started_hidden)
    : window_(window),
      started_hidden_(started_hidden),
      channel_(std::make_unique<flutter::MethodChannel<Value>>(
          messenger, "nkcleaner/desktop",
          &flutter::StandardMethodCodec::GetInstance())),
      taskbar_created_(RegisterWindowMessageW(L"TaskbarCreated")) {
  channel_->SetMethodCallHandler(
      [this](const Call& call, std::unique_ptr<Result> result) {
        HandleCall(call, std::move(result));
      });
}

Desktop::~Desktop() {
  RemoveIcon();
}

void Desktop::HandleCall(const Call& call, std::unique_ptr<Result> result) {
  const std::string& method = call.method_name();
  const Value* arguments = call.arguments();
  if (method == "setIcon") {
    const bool* can_scan = std::get_if<bool>(Find(arguments, "canScan"));
    SetIcon(TextOf(arguments, "status"), can_scan && *can_scan);
    result->Success();
  } else if (method == "removeIcon") {
    RemoveIcon();
    result->Success();
  } else if (method == "startedHidden") {
    result->Success(Value(started_hidden_));
  } else if (method == "isVisible") {
    result->Success(Value(IsWindowVisible(window_) != FALSE));
  } else if (method == "show") {
    ShowApp();
    result->Success();
  } else if (method == "notify") {
    Notify(TextOf(arguments, "title"), TextOf(arguments, "body"));
    result->Success();
  } else {
    result->NotImplemented();
  }
}

void Desktop::SetIcon(const std::wstring& status, bool can_scan) {
  status_ = status;
  can_scan_ = can_scan;
  if (!has_icon_) {
    icon_ = {};
    icon_.cbSize = sizeof(icon_);
    icon_.hWnd = window_;
    icon_.uID = 1;
    icon_.uCallbackMessage = kIconMessage;
    icon_.hIcon = static_cast<HICON>(LoadImageW(
        GetModuleHandleW(nullptr), MAKEINTRESOURCEW(IDI_APP_ICON), IMAGE_ICON,
        GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON),
        LR_SHARED));
  }
  Copy(icon_.szTip, L"NKCleaner\n" + status);
  if (has_icon_) {
    icon_.uFlags = NIF_TIP | NIF_SHOWTIP;
    Shell_NotifyIconW(NIM_MODIFY, &icon_);
  } else {
    has_icon_ = true;
    AddIcon();
  }
}

void Desktop::AddIcon() {
  icon_.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
  Shell_NotifyIconW(NIM_ADD, &icon_);
  icon_.uVersion = NOTIFYICON_VERSION_4;
  Shell_NotifyIconW(NIM_SETVERSION, &icon_);
}

void Desktop::RemoveIcon() {
  if (has_icon_) Shell_NotifyIconW(NIM_DELETE, &icon_);
  has_icon_ = false;
}

void Desktop::Notify(const std::wstring& title, const std::wstring& body) {
  if (!has_icon_) return;
  icon_.uFlags = NIF_INFO;
  icon_.dwInfoFlags = NIIF_USER;
  Copy(icon_.szInfoTitle, title);
  Copy(icon_.szInfo, body);
  Shell_NotifyIconW(NIM_MODIFY, &icon_);
}

void Desktop::ShowApp() {
  ShowWindow(window_, IsIconic(window_) ? SW_RESTORE : SW_SHOW);
  SetForegroundWindow(window_);
}

void Desktop::Quit() {
  // Without the icon, closing the window ends the app.
  RemoveIcon();
  PostMessageW(window_, WM_CLOSE, 0, 0);
}

void Desktop::ShowMenu(POINT at) {
  HMENU menu = CreatePopupMenu();
  if (!menu) return;
  AppendMenuW(menu, MF_STRING, kOpen, L"Open NKCleaner");
  AppendMenuW(menu, MF_STRING | (can_scan_ ? MF_ENABLED : MF_GRAYED), kScan,
              L"Scan now");
  AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
  AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, status_.c_str());
  AppendMenuW(menu, MF_SEPARATOR, 0, nullptr);
  AppendMenuW(menu, MF_STRING, kQuit, L"Quit NKCleaner");
  SetMenuDefaultItem(menu, kOpen, FALSE);

  // Without both of these, the menu stays open after a click elsewhere.
  SetForegroundWindow(window_);
  UINT chosen = TrackPopupMenu(
      menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, at.x, at.y, 0,
      window_, nullptr);
  PostMessageW(window_, WM_NULL, 0, 0);
  DestroyMenu(menu);

  switch (chosen) {
    case kOpen:
      ShowApp();
      break;
    case kScan:
      channel_->InvokeMethod("scan", nullptr);
      break;
    case kQuit:
      Quit();
      break;
  }
}

std::optional<LRESULT> Desktop::HandleMessage(UINT message, WPARAM wparam,
                                              LPARAM lparam) {
  if (message == taskbar_created_ && has_icon_) {
    AddIcon();
    return std::nullopt;
  }
  switch (message) {
    case WM_CLOSE:
      if (!has_icon_) break;
      ShowWindow(window_, SW_HIDE);
      return 0;

    // An installer asks the app to end, so that it can replace its files.
    case WM_ENDSESSION:
      if (!wparam || !(lparam & ENDSESSION_CLOSEAPP)) break;
      Quit();
      return 0;

    case kIconMessage:
      switch (LOWORD(lparam)) {
        case NIN_SELECT:
        case NIN_KEYSELECT:
          ShowApp();
          break;
        case NIN_BALLOONUSERCLICK:
          ShowApp();
          channel_->InvokeMethod("results", nullptr);
          break;
        case WM_CONTEXTMENU:
          ShowMenu({GET_X_LPARAM(wparam), GET_Y_LPARAM(wparam)});
          break;
      }
      return 0;
  }
  return std::nullopt;
}
