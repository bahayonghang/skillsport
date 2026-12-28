//! GPUI exposes a finished Scene to the platform immediately before Present.
//! Keep the native Windows implementation (including IME, UIA and DWM); only
//! decorate its atlas and the single draw call. Never acquire a desktop DC.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use futures_channel::oneshot::Receiver;
use gpui::*;
use raw_window_handle::{DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle};
use smallvec::SmallVec;

use super::{Atlas, Source, SOURCES};

pub(crate) fn application() -> Application {
    let native = gpui_kit::platform::current_platform(false);
    Application::with_platform(Rc::new(Desktop { native }))
}

struct Desktop {
    native: Rc<dyn Platform>,
}

struct Surface {
    native: Box<dyn PlatformWindow>,
    source: Rc<Source>,
}

macro_rules! forward {
    ($($name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)?;)*) => {$(
        fn $name(&self, $($arg: $ty),*) $(-> $ret)? {
            self.native.$name($($arg),*)
        }
    )*};
}

impl Platform for Desktop {
    fn open_window(
        &self,
        handle: AnyWindowHandle,
        options: WindowParams,
    ) -> Result<Box<dyn PlatformWindow>> {
        let native = self.native.open_window(handle, options)?;
        let atlas = Atlas::new(native.sprite_atlas());
        let source = Rc::new(Source::new(handle.window_id(), atlas, self.text_system()));
        SOURCES
            .with_borrow_mut(|sources| sources.insert(handle.window_id(), Rc::downgrade(&source)));
        Ok(Box::new(Surface { native, source }))
    }

    forward! {
        platform_info() -> PlatformInfo;
        background_executor() -> BackgroundExecutor;
        foreground_executor() -> ForegroundExecutor;
        text_system() -> Arc<dyn PlatformTextSystem>;
        run(start: Box<dyn FnOnce()>);
        quit();
        set_initial_windowing(request: WindowingRequest);
        request_windowing(request: WindowingRequest) -> Task<Result<()>>;
        graphical_environment() -> Option<GraphicalEnvironment>;
        restart(binary: Option<PathBuf>, args: Vec<OsString>);
        activate(ignore: bool);
        hide();
        hide_other_apps();
        unhide_other_apps();
        displays() -> Vec<Rc<dyn PlatformDisplay>>;
        primary_display() -> Option<Rc<dyn PlatformDisplay>>;
        on_displays_changed(callback: Box<dyn FnMut()>);
        active_window() -> Option<AnyWindowHandle>;
        window_appearance() -> WindowAppearance;
        open_url(url: &str);
        on_open_urls(callback: Box<dyn FnMut(Vec<String>)>);
        register_url_scheme(url: &str) -> Task<Result<()>>;
        prompt_for_paths(options: PathPromptOptions) -> Receiver<Result<Option<Vec<PathBuf>>>>;
        prompt_for_new_path(directory: &Path, suggested: Option<&str>) -> Receiver<Result<Option<PathBuf>>>;
        can_select_mixed_files_and_dirs() -> bool;
        reveal_path(path: &Path);
        open_with_system(path: &Path);
        on_quit(callback: Box<dyn FnMut() -> bool>);
        on_reopen(callback: Box<dyn FnMut()>);
        on_system_sleep(callback: Box<dyn FnMut()>);
        on_system_wake(callback: Box<dyn FnMut()>);
        set_menus(menus: Vec<Menu>, keymap: &Keymap);
        get_menus() -> Option<Vec<OwnedMenu>>;
        set_dock_menu(menu: Vec<MenuItem>, keymap: &Keymap);
        perform_dock_menu_action(action: usize);
        update_jump_list(menus: Vec<MenuItem>, entries: Vec<SmallVec<[PathBuf; 2]>>) -> Task<Vec<SmallVec<[PathBuf; 2]>>>;
        on_app_menu_action(callback: Box<dyn FnMut(&dyn Action)>);
        on_will_open_app_menu(callback: Box<dyn FnMut()>);
        on_validate_app_menu_command(callback: Box<dyn FnMut(&dyn Action) -> bool>);
        thermal_state() -> ThermalState;
        on_thermal_state_change(callback: Box<dyn FnMut()>);
        prevent_idle_sleep(reason: &str) -> Task<Result<ActivityGuard>>;
        power_mode() -> PowerMode;
        on_power_mode_change(callback: Box<dyn FnMut()>);
        set_app_identity(identifier: &str, name: &str);
        show_system_notification(notification: SystemNotification);
        dismiss_system_notification(tag: &str) -> Task<()>;
        on_system_notification_response(callback: Box<dyn FnMut(SystemNotificationResponse)>);
        app_path() -> Result<PathBuf>;
        path_for_auxiliary_executable(name: &str) -> Result<PathBuf>;
        set_cursor_style(style: CursorStyle);
        hide_cursor_until_mouse_moves();
        is_cursor_visible() -> bool;
        should_auto_hide_scrollbars() -> bool;
        read_from_clipboard() -> Option<ClipboardItem>;
        write_to_clipboard(item: ClipboardItem);
        write_credentials(url: &str, username: &str, password: &[u8]) -> Task<Result<()>>;
        read_credentials(url: &str) -> Task<Result<Option<(String, Vec<u8>)>>>;
        delete_credentials(url: &str) -> Task<Result<()>>;
        keyboard_layout() -> Box<dyn PlatformKeyboardLayout>;
        keyboard_mapper() -> Rc<dyn PlatformKeyboardMapper>;
        on_keyboard_layout_change(callback: Box<dyn FnMut()>);
    }
}

impl HasWindowHandle for Surface {
    fn window_handle(
        &self,
    ) -> std::result::Result<raw_window_handle::WindowHandle<'_>, HandleError> {
        self.native.window_handle()
    }
}

impl HasDisplayHandle for Surface {
    fn display_handle(&self) -> std::result::Result<DisplayHandle<'_>, HandleError> {
        self.native.display_handle()
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        self.source.revoke();
        self.source.probe.take();
    }
}

impl PlatformWindow for Surface {
    fn draw(&self, scene: &Scene) {
        self.native.draw(scene);
        self.source.finish_submission();
        if self.source.request.borrow().is_some() {
            self.source.presented(
                scene,
                self.native.visibility().is_visible(),
                self.native.scale_factor(),
            );
        }
        self.source.publish();
    }

    fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.source.atlas.clone()
    }

    fn resize(&mut self, size: Size<Pixels>) {
        self.native.resize(size);
    }

    fn set_input_handler(&mut self, input: PlatformInputHandler) {
        self.native.set_input_handler(input);
    }

    fn take_input_handler(&mut self) -> Option<PlatformInputHandler> {
        self.native.take_input_handler()
    }

    fn set_title(&mut self, title: &str) {
        self.native.set_title(title);
    }

    forward! {
        bounds() -> Bounds<Pixels>;
        is_maximized() -> bool;
        window_bounds() -> WindowBounds;
        content_size() -> Size<Pixels>;
        scale_factor() -> f32;
        appearance() -> WindowAppearance;
        display() -> Option<Rc<dyn PlatformDisplay>>;
        mouse_position() -> Point<Pixels>;
        modifiers() -> Modifiers;
        capslock() -> Capslock;
        prompt(level: PromptLevel, msg: &str, detail: Option<&str>, answers: &[PromptButton]) -> Option<Receiver<usize>>;
        activate();
        request_attention();
        is_active() -> bool;
        visibility() -> WindowVisibility;
        is_hovered() -> bool;
        background_appearance() -> WindowBackgroundAppearance;
        set_background_appearance(appearance: WindowBackgroundAppearance);
        minimize();
        zoom();
        toggle_fullscreen();
        is_fullscreen() -> bool;
        frame_waker() -> Option<Rc<dyn Fn()>>;
        schedule_frame();
        on_request_frame(callback: Box<dyn FnMut(RequestFrameOptions)>);
        on_input(callback: Box<dyn FnMut(PlatformInput) -> DispatchEventResult>);
        on_active_status_change(callback: Box<dyn FnMut(bool)>);
        on_visibility_change(callback: Box<dyn FnMut(WindowVisibility)>);
        on_hover_status_change(callback: Box<dyn FnMut(bool)>);
        on_resize(callback: Box<dyn FnMut(Size<Pixels>, f32)>);
        on_moved(callback: Box<dyn FnMut()>);
        on_display_changed(callback: Box<dyn FnMut()>);
        on_should_close(callback: Box<dyn FnMut() -> bool>);
        on_hit_test_window_control(callback: Box<dyn FnMut() -> Option<WindowControlArea>>);
        on_close(callback: Box<dyn FnOnce()>);
        on_appearance_changed(callback: Box<dyn FnMut()>);
        is_subpixel_rendering_supported() -> bool;
        get_raw_handle() -> windows::Win32::Foundation::HWND;
        gpu_specs() -> Option<GpuSpecs>;
        update_ime_position(bounds: Bounds<Pixels>);
        play_system_bell();
        a11y_init(callbacks: A11yCallbacks);
        a11y_tree_update(update: accesskit::TreeUpdate);
        a11y_update_window_bounds();
    }
}
