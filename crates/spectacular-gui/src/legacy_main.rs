//! Temporary pre-debugger software-rendered frontend.

mod file_import;
mod presentation;

use file_import::{load_file, ImportedFile};
use presentation::render_framebuffer;
use rfd::FileDialog;
use softbuffer::{Context, Surface};
use spectacular_control::{
    config::{AppConfig, HostKey},
    host_keyboard::{HostKeyMapper, KeyChange},
    rom::load_48k_rom,
    session::{Command, Reply, Session, SessionError},
};
use spectacular_core::{input_queue::InputError, ula::Framebuffer};
use std::{
    error::Error,
    io,
    num::NonZeroU32,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalSize},
    event::{ElementState, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key as WinitKey, KeyCode, ModifiersState, NamedKey, PhysicalKey},
    window::{Fullscreen, Window, WindowAttributes, WindowId},
};

fn main() -> Result<(), Box<dyn Error>> {
    let config_path = AppConfig::find_config_file()?;
    let config = if let Some(path) = config_path.as_deref() {
        AppConfig::load(path)?
    } else {
        AppConfig::default()
    };
    let rom = load_48k_rom(config_path.as_deref(), None)?;
    let session = Session::spawn(rom)?;
    session.resume()?;

    let event_loop = EventLoop::new()?;
    event_loop.set_control_flow(ControlFlow::Wait);
    let mut app = SpectacularApp::new(session, HostKeyMapper::new(config.keyboard))?;
    event_loop.run_app(&mut app)?;
    if let Some(error) = app.error.take() {
        return Err(io::Error::other(error).into());
    }
    Ok(())
}

struct SpectacularApp {
    session: Option<Session>,
    mapper: HostKeyMapper,
    framebuffer: Arc<Framebuffer>,
    framebuffer_frame_number: u64,
    window: Option<Arc<Window>>,
    _context: Option<Context<Arc<Window>>>,
    surface: Option<Surface<Arc<Window>, Arc<Window>>>,
    preserve_aspect: bool,
    show_border: bool,
    fullscreen: bool,
    modifiers: ModifiersState,
    reported_input_error: Option<InputError>,
    error: Option<String>,
}

impl SpectacularApp {
    fn new(session: Session, mapper: HostKeyMapper) -> Result<Self, SessionError> {
        let snapshot = session.snapshot()?;
        Ok(Self {
            session: Some(session),
            mapper,
            framebuffer: snapshot.framebuffer,
            framebuffer_frame_number: snapshot.frame_number,
            window: None,
            _context: None,
            surface: None,
            preserve_aspect: true,
            show_border: true,
            fullscreen: false,
            modifiers: ModifiersState::default(),
            reported_input_error: None,
            error: None,
        })
    }

    fn fail(&mut self, event_loop: &ActiveEventLoop, error: impl ToString) {
        self.error = Some(error.to_string());
        event_loop.exit();
    }

    fn update_frame(&mut self, event_loop: &ActiveEventLoop) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        match session.snapshot() {
            Ok(snapshot) => {
                if snapshot.frame_number != self.framebuffer_frame_number {
                    self.framebuffer_frame_number = snapshot.frame_number;
                    self.framebuffer = snapshot.framebuffer;
                    if let Some(window) = self.window.as_ref() {
                        window.request_redraw();
                    }
                }
                self.update_input_error(snapshot.input_error);
            }
            Err(error) => self.fail(event_loop, error),
        }
    }

    fn update_input_error(&mut self, error: Option<InputError>) {
        if self.reported_input_error == error {
            return;
        }
        self.reported_input_error = error;
        if let Some(error) = error {
            self.report_error(error);
        }
    }

    fn report_error(&mut self, error: impl ToString) {
        let message = error.to_string();
        eprintln!("Spectacular GUI: {message}");
        if let Some(window) = self.window.as_ref() {
            window.set_title(&format!("Spectacular - {message}"));
        }
    }

    fn clear_reported_error(&mut self) {
        self.reported_input_error = None;
        if let Some(window) = self.window.as_ref() {
            window.set_title("Spectacular");
        }
    }

    fn render(&mut self, event_loop: &ActiveEventLoop) {
        let (Some(window), Some(surface)) = (self.window.as_ref(), self.surface.as_mut()) else {
            return;
        };
        let size = window.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return;
        };

        if let Err(error) = surface.resize(width, height) {
            self.fail(event_loop, error);
            return;
        }
        let mut buffer = match surface.buffer_mut() {
            Ok(buffer) => buffer,
            Err(error) => {
                self.fail(event_loop, error);
                return;
            }
        };
        if let Err(error) = render_framebuffer(
            &self.framebuffer,
            &mut buffer[..],
            size.width,
            size.height,
            self.show_border,
            self.preserve_aspect,
        ) {
            self.fail(event_loop, error);
            return;
        }
        if let Err(error) = buffer.present() {
            self.fail(event_loop, error);
        }
    }

    fn handle_key_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        state: ElementState,
        repeat: bool,
        logical_key: &WinitKey,
        physical_key: &PhysicalKey,
    ) {
        if state == ElementState::Pressed && repeat {
            return;
        }

        if let PhysicalKey::Code(code) = physical_key {
            match (state, code) {
                (ElementState::Pressed, KeyCode::F2) => {
                    self.preserve_aspect = !self.preserve_aspect;
                    if let Some(window) = self.window.as_ref() {
                        window.request_redraw();
                    }
                    return;
                }
                (ElementState::Pressed, KeyCode::F3) => {
                    self.show_border = !self.show_border;
                    if let Some(window) = self.window.as_ref() {
                        window.request_redraw();
                    }
                    return;
                }
                (ElementState::Pressed, KeyCode::F11) => {
                    self.toggle_fullscreen();
                    return;
                }
                _ => {}
            }
        }

        let logical_host_key = host_key_from_logical(logical_key);
        let identity = host_key_from_physical(physical_key).or(logical_host_key);
        let Some(identity) = identity else {
            return;
        };
        let physical_host_key = host_key_from_physical(physical_key);

        let changes = match state {
            ElementState::Pressed => self.mapper.key_down_with_identity(
                identity,
                logical_host_key.unwrap_or(identity),
                physical_host_key,
            ),
            ElementState::Released => self.mapper.key_up_with_identity(identity),
        };
        self.send_key_changes(event_loop, changes);
    }

    fn send_key_changes(&mut self, event_loop: &ActiveEventLoop, changes: Vec<KeyChange>) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        for change in changes {
            if let Err(error) = session.key(change.key, change.pressed) {
                self.fail(event_loop, error);
                break;
            }
        }
    }

    fn release_keys(&mut self, event_loop: &ActiveEventLoop) {
        let changes = self.mapper.release_all();
        self.send_key_changes(event_loop, changes);
    }

    fn open_file(&mut self, event_loop: &ActiveEventLoop) {
        let selected = self.window.as_ref().and_then(|window| {
            FileDialog::new()
                .set_title("Open Spectrum file")
                .set_parent(window.as_ref())
                .add_filter("BASIC listings", &["txt"])
                .pick_file()
        });
        let Some(path) = selected else {
            return;
        };

        match load_file(&path) {
            Ok(ImportedFile::Tape(_)) => self
                .report_error("TAP playback controls require the default spectacular-gui frontend"),
            Ok(ImportedFile::Snapshot(snapshot)) => {
                let result = self
                    .session
                    .as_ref()
                    .ok_or(spectacular_control::session::CommandError::WorkerStopped)
                    .and_then(|session| session.command(Command::RestoreSnapshot(snapshot)));
                match result {
                    Ok(Reply::Completed) => {
                        self.clear_reported_error();
                        self.release_keys(event_loop);
                    }
                    Ok(reply) => self.report_error(format!("unexpected snapshot reply: {reply:?}")),
                    Err(error) => self.report_error(error),
                }
            }
            Ok(ImportedFile::BasicListing(listing)) => {
                let result = self
                    .session
                    .as_ref()
                    .ok_or(SessionError::WorkerStopped)
                    .and_then(|session| session.type_text(listing));
                if let Err(error) = result {
                    self.fail(event_loop, error);
                } else {
                    self.clear_reported_error();
                }
            }
            Err(error) => self.report_error(format!("{}: {error}", path.display())),
        }
    }

    fn toggle_fullscreen(&mut self) {
        let Some(window) = self.window.as_ref() else {
            return;
        };
        self.fullscreen = !self.fullscreen;
        window.set_fullscreen(if self.fullscreen {
            Some(Fullscreen::Borderless(window.current_monitor()))
        } else {
            None
        });
    }
}

impl ApplicationHandler for SpectacularApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }

        let attributes: WindowAttributes = Window::default_attributes()
            .with_title("Spectacular")
            .with_inner_size(LogicalSize::new(768.0, 650.0));
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                self.fail(event_loop, error);
                return;
            }
        };
        let context = match Context::new(Arc::clone(&window)) {
            Ok(context) => context,
            Err(error) => {
                self.fail(event_loop, error);
                return;
            }
        };
        let surface = match Surface::new(&context, Arc::clone(&window)) {
            Ok(surface) => surface,
            Err(error) => {
                self.fail(event_loop, error);
                return;
            }
        };

        self.window = Some(window);
        self._context = Some(context);
        self.surface = Some(surface);
        if let Some(window) = self.window.as_ref() {
            window.request_redraw();
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        window_id: WindowId,
        event: WindowEvent,
    ) {
        if self
            .window
            .as_ref()
            .is_none_or(|window| window.id() != window_id)
        {
            return;
        }

        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Focused(false) => {
                self.modifiers = ModifiersState::default();
                self.release_keys(event_loop);
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
            }
            WindowEvent::Resized(PhysicalSize { width, height }) => {
                if let (Some(width), Some(height)) =
                    (NonZeroU32::new(width), NonZeroU32::new(height))
                {
                    if let Some(surface) = self.surface.as_mut() {
                        if let Err(error) = surface.resize(width, height) {
                            self.fail(event_loop, error);
                            return;
                        }
                    }
                }
                if let Some(window) = self.window.as_ref() {
                    window.request_redraw();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed
                    && !event.repeat
                    && self.modifiers.control_key()
                    && is_open_shortcut(&event)
                {
                    self.open_file(event_loop);
                } else {
                    self.handle_key_event(
                        event_loop,
                        event.state,
                        event.repeat,
                        &event.logical_key,
                        &event.physical_key,
                    );
                }
            }
            WindowEvent::RedrawRequested => self.render(event_loop),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.update_frame(event_loop);
        event_loop.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(16),
        ));
    }
}

impl Drop for SpectacularApp {
    fn drop(&mut self) {
        if let Some(session) = self.session.take() {
            if let Err(error) = session.shutdown() {
                eprintln!("could not stop emulation session: {error}");
            }
        }
    }
}

fn is_open_shortcut(event: &winit::event::KeyEvent) -> bool {
    matches!(event.physical_key, PhysicalKey::Code(KeyCode::KeyO))
}

fn host_key_from_logical(key: &WinitKey) -> Option<HostKey> {
    match key {
        WinitKey::Character(characters) => {
            let mut chars = characters.chars();
            match (chars.next(), chars.next()) {
                (Some(character), None) if character.is_ascii_graphic() => {
                    Some(HostKey::Character(character))
                }
                _ => None,
            }
        }
        WinitKey::Named(key) => host_key_from_named(key),
        WinitKey::Unidentified(_) | WinitKey::Dead(_) => None,
    }
}

fn host_key_from_named(key: &NamedKey) -> Option<HostKey> {
    Some(match key {
        NamedKey::Backspace => HostKey::Backspace,
        NamedKey::Delete => HostKey::Delete,
        NamedKey::Enter => HostKey::Enter,
        NamedKey::Space => HostKey::Space,
        NamedKey::Escape => HostKey::Escape,
        NamedKey::ArrowLeft => HostKey::ArrowLeft,
        NamedKey::ArrowRight => HostKey::ArrowRight,
        NamedKey::ArrowUp => HostKey::ArrowUp,
        NamedKey::ArrowDown => HostKey::ArrowDown,
        NamedKey::F1 => HostKey::Function(1),
        NamedKey::F2 => HostKey::Function(2),
        NamedKey::F3 => HostKey::Function(3),
        NamedKey::F4 => HostKey::Function(4),
        NamedKey::F5 => HostKey::Function(5),
        NamedKey::F6 => HostKey::Function(6),
        NamedKey::F7 => HostKey::Function(7),
        NamedKey::F8 => HostKey::Function(8),
        NamedKey::F9 => HostKey::Function(9),
        NamedKey::F10 => HostKey::Function(10),
        NamedKey::F11 => HostKey::Function(11),
        NamedKey::F12 => HostKey::Function(12),
        _ => return None,
    })
}

fn host_key_from_physical(key: &PhysicalKey) -> Option<HostKey> {
    let PhysicalKey::Code(code) = key else {
        return None;
    };
    Some(match code {
        KeyCode::KeyA => HostKey::Character('A'),
        KeyCode::KeyB => HostKey::Character('B'),
        KeyCode::KeyC => HostKey::Character('C'),
        KeyCode::KeyD => HostKey::Character('D'),
        KeyCode::KeyE => HostKey::Character('E'),
        KeyCode::KeyF => HostKey::Character('F'),
        KeyCode::KeyG => HostKey::Character('G'),
        KeyCode::KeyH => HostKey::Character('H'),
        KeyCode::KeyI => HostKey::Character('I'),
        KeyCode::KeyJ => HostKey::Character('J'),
        KeyCode::KeyK => HostKey::Character('K'),
        KeyCode::KeyL => HostKey::Character('L'),
        KeyCode::KeyM => HostKey::Character('M'),
        KeyCode::KeyN => HostKey::Character('N'),
        KeyCode::KeyO => HostKey::Character('O'),
        KeyCode::KeyP => HostKey::Character('P'),
        KeyCode::KeyQ => HostKey::Character('Q'),
        KeyCode::KeyR => HostKey::Character('R'),
        KeyCode::KeyS => HostKey::Character('S'),
        KeyCode::KeyT => HostKey::Character('T'),
        KeyCode::KeyU => HostKey::Character('U'),
        KeyCode::KeyV => HostKey::Character('V'),
        KeyCode::KeyW => HostKey::Character('W'),
        KeyCode::KeyX => HostKey::Character('X'),
        KeyCode::KeyY => HostKey::Character('Y'),
        KeyCode::KeyZ => HostKey::Character('Z'),
        KeyCode::Digit0 => HostKey::Character('0'),
        KeyCode::Digit1 => HostKey::Character('1'),
        KeyCode::Digit2 => HostKey::Character('2'),
        KeyCode::Digit3 => HostKey::Character('3'),
        KeyCode::Digit4 => HostKey::Character('4'),
        KeyCode::Digit5 => HostKey::Character('5'),
        KeyCode::Digit6 => HostKey::Character('6'),
        KeyCode::Digit7 => HostKey::Character('7'),
        KeyCode::Digit8 => HostKey::Character('8'),
        KeyCode::Digit9 => HostKey::Character('9'),
        KeyCode::Backspace => HostKey::Backspace,
        KeyCode::Delete => HostKey::Delete,
        KeyCode::Enter | KeyCode::NumpadEnter => HostKey::Enter,
        KeyCode::Space => HostKey::Space,
        KeyCode::Escape => HostKey::Escape,
        KeyCode::ArrowLeft => HostKey::ArrowLeft,
        KeyCode::ArrowRight => HostKey::ArrowRight,
        KeyCode::ArrowUp => HostKey::ArrowUp,
        KeyCode::ArrowDown => HostKey::ArrowDown,
        KeyCode::F1 => HostKey::Function(1),
        KeyCode::F2 => HostKey::Function(2),
        KeyCode::F3 => HostKey::Function(3),
        KeyCode::F4 => HostKey::Function(4),
        KeyCode::F5 => HostKey::Function(5),
        KeyCode::F6 => HostKey::Function(6),
        KeyCode::F7 => HostKey::Function(7),
        KeyCode::F8 => HostKey::Function(8),
        KeyCode::F9 => HostKey::Function(9),
        KeyCode::F10 => HostKey::Function(10),
        KeyCode::F11 => HostKey::Function(11),
        KeyCode::F12 => HostKey::Function(12),
        KeyCode::Quote => HostKey::Character('\''),
        KeyCode::Comma => HostKey::Character(','),
        KeyCode::Period => HostKey::Character('.'),
        KeyCode::Semicolon => HostKey::Character(';'),
        KeyCode::Slash => HostKey::Character('/'),
        KeyCode::Minus => HostKey::Character('-'),
        KeyCode::Equal => HostKey::Character('='),
        KeyCode::BracketLeft => HostKey::Character('['),
        KeyCode::BracketRight => HostKey::Character(']'),
        KeyCode::Backslash => HostKey::Character('\\'),
        KeyCode::Backquote => HostKey::Character('`'),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn physical_letters_and_digits_map_for_positional_input() {
        assert_eq!(
            host_key_from_physical(&PhysicalKey::Code(KeyCode::KeyQ)),
            Some(HostKey::Character('Q'))
        );
        assert_eq!(
            host_key_from_physical(&PhysicalKey::Code(KeyCode::Digit7)),
            Some(HostKey::Character('7'))
        );
    }

    #[test]
    fn named_keys_and_symbols_map_for_symbolic_input() {
        assert_eq!(
            host_key_from_named(&NamedKey::ArrowRight),
            Some(HostKey::ArrowRight)
        );
        assert_eq!(
            host_key_from_logical(&WinitKey::Character("\"".into())),
            Some(HostKey::Character('"'))
        );
        assert_eq!(
            host_key_from_logical(&WinitKey::Character(",".into())),
            Some(HostKey::Character(','))
        );
    }
}
