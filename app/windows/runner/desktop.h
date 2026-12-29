#ifndef RUNNER_DESKTOP_H_
#define RUNNER_DESKTOP_H_

#include <flutter/binary_messenger.h>
#include <flutter/encodable_value.h>
#include <flutter/method_channel.h>

#include <windows.h>

#include <shellapi.h>

#include <memory>
#include <optional>
#include <string>

// The icon in the notification area, the window and notifications, for
// lib/state/background.dart. The other systems have the same methods.
//
// The icon belongs to the app's own window: Flutter counts every other window
// when it decides whether closing one ends the app.
class Desktop {
 public:
  Desktop(HWND window, flutter::BinaryMessenger* messenger,
          bool started_hidden);
  ~Desktop();

  // Handles a message of the window. Without a value, it is for others.
  std::optional<LRESULT> HandleMessage(UINT message, WPARAM wparam,
                                       LPARAM lparam);

 private:
  using Value = flutter::EncodableValue;
  using Call = flutter::MethodCall<Value>;
  using Result = flutter::MethodResult<Value>;

  void HandleCall(const Call& call, std::unique_ptr<Result> result);
  void SetIcon(const std::wstring& status, bool can_scan);
  void AddIcon();
  void RemoveIcon();
  void Notify(const std::wstring& title, const std::wstring& body);
  void ShowMenu(POINT at);
  void ShowApp();
  void Quit();

  HWND window_;
  bool started_hidden_;
  std::unique_ptr<flutter::MethodChannel<Value>> channel_;

  NOTIFYICONDATAW icon_ = {};
  bool has_icon_ = false;
  std::wstring status_;
  bool can_scan_ = false;
  // Sent to all windows when the taskbar starts again, without its icons.
  UINT taskbar_created_;
};

#endif  // RUNNER_DESKTOP_H_
