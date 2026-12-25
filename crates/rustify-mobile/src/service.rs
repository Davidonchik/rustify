//! Android: the one app of the process, the thread that keeps its sound going whether or not
//! there is a window, and the two ways across to Java.
//!
//! The activity may be destroyed and made anew while the process plays on. Each time Android
//! runs `android_main` again, which puts a new window on the same [`Rustify`].

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use jni::objects::{JClass, JObject, JValue};
use jni::refs::Global;
use jni::{JavaVM, jni_sig, jni_str};
use rust_glass::context::HostCommand;
use rust_glass::prelude::*;
use rust_glass::{AndroidApp, Waker};

use crate::session::{Command, Status};
use crate::{Rustify, art, platform, saved};

/// `None` only asks the thread to look, after the window changed something.
type Message = Option<Command>;

static APP: OnceLock<(Arc<Mutex<Rustify>>, Sender<Message>)> = OnceLock::new();
/// Wake the windows, the newest last. An activity that is going away may still have its own
/// while the next one already has one.
static WAKERS: Mutex<Vec<Waker>> = Mutex::new(Vec::new());
/// `PlayerService`. Kept from the start, as threads of native code cannot look classes up.
static SERVICE: OnceLock<Global<JClass<'static>>> = OnceLock::new();

/// How often at most it is looked whether something has to be written.
const LOOK_EVERY: Duration = Duration::from_millis(500);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn send(message: Message) {
    if let Some((_, sender)) = APP.get() {
        let _ = sender.send(message);
    }
}

fn wake() {
    // Of a window that is gone, waking does nothing.
    for waker in lock(&WAKERS).iter() {
        waker.wake();
    }
}

/// The body of `android_main`: a window on the app, until the activity goes.
pub(crate) fn run(android: AndroidApp) {
    if SERVICE.get().is_none()
        && let Some(class) = platform::service_class(&android)
    {
        let _ = SERVICE.set(class);
    }
    let phone = Box::new(platform::Phone(android.clone()));
    let mut first = false;
    let (app, _) = APP.get_or_init(|| {
        first = true;
        let shared = platform::shared_storage(&android).unwrap_or_else(|| "/sdcard".into());
        let mut app = Rustify::with_folder(
            shared.join("Music/Rustify"),
            "Music/Rustify".into(),
            Some(Box::new(platform::Phone(android.clone()))),
        );
        if let Some(private) = android.internal_data_path() {
            app.remember_in(&private.join("state.txt"));
            app.init_streaming(private.to_path_buf());
        }
        let app = Arc::new(Mutex::new(app));
        let (sender, receiver) = channel();
        let playing = app.clone();
        std::thread::Builder::new()
            .name("player".into())
            .spawn(move || player(&playing, &receiver))
            .expect("a thread for the player");
        (app, sender)
    });
    if !first && let Some(device) = &mut lock(app).device {
        device.set_access(phone);
    }
    if let Err(e) = rust_glass::run_android(
        android.clone(),
        crate::options(),
        Window(app.clone(), android),
    ) {
        eprintln!("rustify: {e}");
    }
}

/// The window on the app, and the activity it is in: what `rust-glass` draws.
struct Window(Arc<Mutex<Rustify>>, AndroidApp);

impl App for Window {
    fn host_window(&mut self, window: Arc<winit::window::Window>) {
        lock(&self.0).host_window(window);
    }

    fn setup(&mut self, ctx: &mut Context) {
        if let Some(waker) = ctx.waker() {
            let mut wakers = lock(&WAKERS);
            if wakers.len() > 3 {
                wakers.remove(0);
            }
            wakers.push(waker);
        }
        let mut app = lock(&self.0);
        app.window_opened();
        app.setup(ctx);
    }

    fn update(&mut self, ctx: &mut Context, frame: &FrameInfo) {
        lock(&self.0).update(ctx, frame);
        send(None);
    }

    // The event loop has to end with its activity, whose teardown waits for that.
    fn woken(&mut self, ctx: &mut Context) {
        if platform::is_destroyed(&self.1) {
            ctx.host_commands.push(HostCommand::Close);
        }
    }

    fn frame_limit(&self) -> Option<Duration> {
        lock(&self.0).frame_limit()
    }
}

/// Carries out commands, moves from song to song, keeps the system informed and writes down
/// what is to be remembered. Sleeps while nothing plays.
fn player(app: &Mutex<Rustify>, messages: &Receiver<Message>) {
    let mut told = (Status::default(), Instant::now());
    let mut wait = None;
    let mut looked = Instant::now();
    loop {
        let first = match wait {
            Some(time) => match messages.recv_timeout(time) {
                Ok(message) => message,
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match messages.recv() {
                Ok(message) => message,
                Err(_) => return,
            },
        };
        let (status, write, commanded) = {
            let mut app = lock(app);
            let mut commanded = false;
            for command in std::iter::once(first).chain(messages.try_iter()).flatten() {
                app.command(command);
                commanded = true;
            }
            app.sync_sound();
            wait = if app.deck.is_opening() {
                Some(Duration::from_millis(30))
            } else {
                app.playback.playing.then_some(Duration::from_millis(200))
            };
            // Frames poke this thread many times a second: what is to be saved is not
            // gathered that often.
            let since = looked.elapsed();
            let write = if since >= LOOK_EVERY {
                looked = Instant::now();
                app.save_due(looked)
            } else {
                wait = wait.or(Some(LOOK_EVERY - since));
                None
            };
            (app.status(), write, commanded)
        };
        // Files and Java outside the lock, so that the window never waits for them.
        if let Some((file, text)) = write
            && let Err(e) = saved::write(&file, &text)
        {
            eprintln!("rustify: cannot save: {e}");
        }
        let news = told.0.differs(&status, told.1.elapsed());
        if news {
            show(
                &status,
                (status.track != told.0.track).then(|| status.track.clone()),
            );
            told = (status, Instant::now());
        }
        if news || commanded {
            wake();
        }
    }
}

/// Hands `status` to `PlayerService`. `changed` is the file of a new song, whose cover goes
/// along; otherwise the service keeps the one it has.
fn show(status: &Status, changed: Option<Option<PathBuf>>) {
    let Some(class) = SERVICE.get() else {
        return;
    };
    let cover = changed.flatten().map(|path| {
        if let Some(jpeg) = &status.online_cover {
            art::from_jpeg(jpeg)
                .map(|p| p.cover().to_vec())
                .unwrap_or_else(|| art::artwork(&path, status.cover))
        } else {
            art::artwork(&path, status.cover)
        }
    });
    let done = JavaVM::singleton().and_then(|vm| {
        vm.attach_current_thread(|env| -> jni::errors::Result<()> {
            let title = match status.track {
                Some(_) => env.new_string(&status.title)?.into(),
                None => JObject::null(),
            };
            let artist = env.new_string(&status.artist)?;
            let album = env.new_string(&status.album)?;
            let cover = match &cover {
                Some(rgba) => env.byte_array_from_slice(rgba)?.into(),
                None => JObject::null(),
            };
            env.call_static_method(
                class,
                jni_str!("update"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;JJZZ[B)V"),
                &[
                    JValue::Object(&title),
                    JValue::Object(&artist),
                    JValue::Object(&album),
                    JValue::Long(status.duration_ms as i64),
                    JValue::Long(status.position_ms as i64),
                    JValue::Bool(status.playing),
                    JValue::Bool(status.interrupted),
                    JValue::Object(&cover),
                ],
            )?;
            Ok(())
        })
    });
    if let Err(e) = done {
        eprintln!("rustify: cannot show the player: {e}");
    }
}

/// `PlayerService.nativeCommand`. Only queues, so that the Java main thread never waits.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_bourdon94m_rustify_mobile_PlayerService_nativeCommand(
    _env: *mut std::ffi::c_void,
    _class: *mut std::ffi::c_void,
    code: i32,
    argument: i64,
) {
    if let Some(command) = Command::from_code(code, argument) {
        send(Some(command));
    }
}

/// `MainActivity.nativeDestroyed`, called on the Java main thread before the activity is torn
/// down. That teardown waits for `android_main` to return.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_bourdon94m_rustify_mobile_MainActivity_nativeDestroyed(
    _env: *mut std::ffi::c_void,
    _class: *mut std::ffi::c_void,
) {
    wake();
}
