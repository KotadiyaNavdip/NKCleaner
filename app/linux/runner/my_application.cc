#include "my_application.h"

#include <flutter_linux/flutter_linux.h>
#include <libayatana-appindicator/app-indicator.h>

#include "flutter/generated_plugin_registrant.h"

struct _MyApplication {
  GtkApplication parent_instance;
  char** dart_entrypoint_arguments;

  // Started at sign-in: only the icon in the top bar shows.
  gboolean in_background;
  GtkWindow* window;
  // To lib/state/background.dart. The other systems have the same methods.
  FlMethodChannel* channel;
  AppIndicator* icon;
  GtkWidget* status_item;
  GtkWidget* scan_item;
};

G_DEFINE_TYPE(MyApplication, my_application, GTK_TYPE_APPLICATION)

// Called when first Flutter frame received.
static void first_frame_cb(MyApplication* self, FlView* view) {
  if (!self->in_background) {
    gtk_widget_show(gtk_widget_get_toplevel(GTK_WIDGET(view)));
  }
}

static gboolean has_icon(MyApplication* self) {
  return self->icon != nullptr &&
         app_indicator_get_status(self->icon) == APP_INDICATOR_STATUS_ACTIVE;
}

static void show_window(MyApplication* self) {
  self->in_background = FALSE;
  gtk_window_present(self->window);
}

// Comes before Flutter's own handler, which would ask to quit.
static gboolean delete_event_cb(MyApplication* self) {
  if (!has_icon(self)) {
    return FALSE;
  }
  gtk_widget_hide(GTK_WIDGET(self->window));
  return TRUE;
}

static void scan_cb(MyApplication* self) {
  fl_method_channel_invoke_method(self->channel, "scan", nullptr, nullptr,
                                  nullptr, nullptr);
}

static GtkWidget* add_item(GtkWidget* menu, const char* label) {
  GtkWidget* item = gtk_menu_item_new_with_label(label);
  gtk_menu_shell_append(GTK_MENU_SHELL(menu), item);
  return item;
}

static void set_icon(MyApplication* self, const gchar* status,
                     gboolean can_scan) {
  if (self->icon == nullptr) {
    self->icon = app_indicator_new("nkcleaner", APPLICATION_ID,
                                   APP_INDICATOR_CATEGORY_APPLICATION_STATUS);
    app_indicator_set_title(self->icon, "NKCleaner");
    GtkWidget* menu = gtk_menu_new();
    g_signal_connect_swapped(add_item(menu, "Open NKCleaner"), "activate",
                             G_CALLBACK(show_window), self);
    self->scan_item = add_item(menu, "Scan now");
    g_signal_connect_swapped(self->scan_item, "activate", G_CALLBACK(scan_cb),
                             self);
    gtk_menu_shell_append(GTK_MENU_SHELL(menu), gtk_separator_menu_item_new());
    self->status_item = add_item(menu, "");
    gtk_widget_set_sensitive(self->status_item, FALSE);
    gtk_menu_shell_append(GTK_MENU_SHELL(menu), gtk_separator_menu_item_new());
    g_signal_connect_swapped(add_item(menu, "Quit NKCleaner"), "activate",
                             G_CALLBACK(g_application_quit), self);
    gtk_widget_show_all(menu);
    app_indicator_set_menu(self->icon, GTK_MENU(menu));
  }
  gtk_menu_item_set_label(GTK_MENU_ITEM(self->status_item), status);
  gtk_widget_set_sensitive(self->scan_item, can_scan);
  app_indicator_set_status(self->icon, APP_INDICATOR_STATUS_ACTIVE);
}

static void notify(MyApplication* self, const gchar* title, const gchar* body) {
  g_autoptr(GNotification) note = g_notification_new(title);
  g_notification_set_body(note, body);
  g_notification_set_default_action(note, "app.results");
  // The same name each time, so that a new one takes the old one's place.
  g_application_send_notification(G_APPLICATION(self), "scan", note);
}

// The user clicked a notification.
static void results_cb(GSimpleAction* action, GVariant* parameter,
                       gpointer user_data) {
  MyApplication* self = MY_APPLICATION(user_data);
  if (self->window == nullptr) {
    return;
  }
  show_window(self);
  fl_method_channel_invoke_method(self->channel, "results", nullptr, nullptr,
                                  nullptr, nullptr);
}

static const gchar* text_of(FlValue* args, const gchar* key) {
  FlValue* v = fl_value_lookup_string(args, key);
  return v != nullptr && fl_value_get_type(v) == FL_VALUE_TYPE_STRING
             ? fl_value_get_string(v)
             : "";
}

static void method_call_cb(FlMethodChannel* channel, FlMethodCall* call,
                           gpointer user_data) {
  MyApplication* self = MY_APPLICATION(user_data);
  const gchar* method = fl_method_call_get_name(call);
  FlValue* args = fl_method_call_get_args(call);
  g_autoptr(FlValue) result = nullptr;
  if (g_str_equal(method, "setIcon")) {
    FlValue* can_scan = fl_value_lookup_string(args, "canScan");
    set_icon(self, text_of(args, "status"),
             can_scan != nullptr && fl_value_get_bool(can_scan));
  } else if (g_str_equal(method, "removeIcon")) {
    if (self->icon != nullptr) {
      app_indicator_set_status(self->icon, APP_INDICATOR_STATUS_PASSIVE);
    }
  } else if (g_str_equal(method, "startedHidden")) {
    result = fl_value_new_bool(self->in_background);
  } else if (g_str_equal(method, "isVisible")) {
    result =
        fl_value_new_bool(gtk_widget_get_visible(GTK_WIDGET(self->window)));
  } else if (g_str_equal(method, "show")) {
    show_window(self);
  } else if (g_str_equal(method, "notify")) {
    notify(self, text_of(args, "title"), text_of(args, "body"));
  } else {
    fl_method_call_respond_not_implemented(call, nullptr);
    return;
  }
  fl_method_call_respond_success(call, result, nullptr);
}

// Implements GApplication::activate.
static void my_application_activate(GApplication* application) {
  MyApplication* self = MY_APPLICATION(application);

  // The app was started again.
  if (self->window != nullptr) {
    show_window(self);
    return;
  }

  GtkWindow* window =
      GTK_WINDOW(gtk_application_window_new(GTK_APPLICATION(application)));
  self->window = window;
  g_signal_connect_swapped(window, "delete-event", G_CALLBACK(delete_event_cb),
                           self);
  gtk_window_set_default_size(window, 1280, 720);
  // Smallest window the layout fits in.
  gtk_widget_set_size_request(GTK_WIDGET(window), 960, 640);
  // The app is always dark, so its title bar is too, whatever the theme.
  g_object_set(gtk_settings_get_default(), "gtk-application-prefer-dark-theme",
               TRUE, nullptr);

  // If you want to use a header bar, uncomment the following lines.
  // Header bars are commonly used in GNOME based desktop environments and
  // allow additional widgets to be added to the title bar.
  // See https://docs.gtk.org/gtk3/class.HeaderBar.html
  // GtkHeaderBar* header_bar = GTK_HEADER_BAR(gtk_header_bar_new());
  // gtk_widget_show(GTK_WIDGET(header_bar));
  // gtk_header_bar_set_show_close_button(header_bar, TRUE);
  // gtk_window_set_titlebar(window, GTK_WIDGET(header_bar));

  gtk_window_set_title(window, "NKCleaner");

  g_autoptr(FlDartProject) project = fl_dart_project_new();
  fl_dart_project_set_dart_entrypoint_arguments(
      project, self->dart_entrypoint_arguments);

  FlView* view = fl_view_new(project);
  GdkRGBA background_color;
  // Background defaults to black, override it here if necessary, e.g. #00000000
  // for transparent.
  gdk_rgba_parse(&background_color, "#000000");
  fl_view_set_background_color(view, &background_color);
  gtk_widget_show(GTK_WIDGET(view));
  gtk_container_add(GTK_CONTAINER(window), GTK_WIDGET(view));

  // Show the window when Flutter renders.
  // Requires the view to be realized so we can start rendering.
  g_signal_connect_swapped(view, "first-frame", G_CALLBACK(first_frame_cb),
                           self);
  gtk_widget_realize(GTK_WIDGET(view));

  fl_register_plugins(FL_PLUGIN_REGISTRY(view));

  g_autoptr(FlStandardMethodCodec) codec = fl_standard_method_codec_new();
  self->channel = fl_method_channel_new(
      fl_engine_get_binary_messenger(fl_view_get_engine(view)),
      "nkcleaner/desktop", FL_METHOD_CODEC(codec));
  fl_method_channel_set_method_call_handler(self->channel, method_call_cb,
                                            self, nullptr);

  gtk_widget_grab_focus(GTK_WIDGET(view));
}

// Implements GApplication::local_command_line.
static gboolean my_application_local_command_line(GApplication* application,
                                                  gchar*** arguments,
                                                  int* exit_status) {
  MyApplication* self = MY_APPLICATION(application);
  // Strip out the first argument as it is the binary name.
  self->dart_entrypoint_arguments = g_strdupv(*arguments + 1);
  self->in_background = g_strv_contains(self->dart_entrypoint_arguments,
                                        "--background");

  g_autoptr(GError) error = nullptr;
  if (!g_application_register(application, nullptr, &error)) {
    g_warning("Failed to register: %s", error->message);
    *exit_status = 1;
    return TRUE;
  }

  // Signing in should not open the window of a copy that already runs.
  if (!self->in_background || !g_application_get_is_remote(application)) {
    g_application_activate(application);
  }
  *exit_status = 0;

  return TRUE;
}

// Implements GApplication::startup.
static void my_application_startup(GApplication* application) {
  G_APPLICATION_CLASS(my_application_parent_class)->startup(application);

  g_autoptr(GSimpleAction) results = g_simple_action_new("results", nullptr);
  g_signal_connect(results, "activate", G_CALLBACK(results_cb), application);
  g_action_map_add_action(G_ACTION_MAP(application), G_ACTION(results));
}

// Implements GApplication::shutdown.
static void my_application_shutdown(GApplication* application) {
  // MyApplication* self = MY_APPLICATION(object);

  // Perform any actions required at application shutdown.

  G_APPLICATION_CLASS(my_application_parent_class)->shutdown(application);
}

// Implements GObject::dispose.
static void my_application_dispose(GObject* object) {
  MyApplication* self = MY_APPLICATION(object);
  g_clear_pointer(&self->dart_entrypoint_arguments, g_strfreev);
  g_clear_object(&self->channel);
  g_clear_object(&self->icon);
  G_OBJECT_CLASS(my_application_parent_class)->dispose(object);
}

static void my_application_class_init(MyApplicationClass* klass) {
  G_APPLICATION_CLASS(klass)->activate = my_application_activate;
  G_APPLICATION_CLASS(klass)->local_command_line =
      my_application_local_command_line;
  G_APPLICATION_CLASS(klass)->startup = my_application_startup;
  G_APPLICATION_CLASS(klass)->shutdown = my_application_shutdown;
  G_OBJECT_CLASS(klass)->dispose = my_application_dispose;
}

static void my_application_init(MyApplication* self) {}

MyApplication* my_application_new() {
  // Set the program name to the application ID, which helps various systems
  // like GTK and desktop environments map this running application to its
  // corresponding .desktop file. This ensures better integration by allowing
  // the application to be recognized beyond its binary name.
  g_set_prgname(APPLICATION_ID);

  // Starting the app again shows the window of the one that runs. Not so for a
  // build under development, which can run next to the installed app.
#ifdef NDEBUG
  // No flags. The name for that is not the same in all versions of GLib.
  GApplicationFlags flags = static_cast<GApplicationFlags>(0);
#else
  GApplicationFlags flags = G_APPLICATION_NON_UNIQUE;
#endif
  return MY_APPLICATION(g_object_new(my_application_get_type(),
                                     "application-id", APPLICATION_ID, "flags",
                                     flags, nullptr));
}
