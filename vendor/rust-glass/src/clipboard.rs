use winit::event_loop::ActiveEventLoop;

pub(crate) enum Clipboard {
    #[cfg(not(target_os = "android"))]
    System(arboard::Clipboard),
    /// Android's own needs JNI. This one is private to the process.
    #[cfg(target_os = "android")]
    Local(Option<String>),
    #[cfg(target_os = "linux")]
    Wayland(smithay_clipboard::Clipboard),
}

impl Clipboard {
    pub fn new(el: &ActiveEventLoop) -> Option<Self> {
        #[cfg(target_os = "linux")]
        {
            use winit::raw_window_handle::{HasDisplayHandle, RawDisplayHandle};
            if let Ok(RawDisplayHandle::Wayland(h)) = el.display_handle().map(|h| h.as_raw()) {
                return Some(Self::Wayland(unsafe { smithay_clipboard::Clipboard::new(h.display.as_ptr()) }));
            }
        }
        let _ = el;
        #[cfg(not(target_os = "android"))]
        return arboard::Clipboard::new().ok().map(Self::System);
        #[cfg(target_os = "android")]
        Some(Self::Local(None))
    }

    pub fn set_text(&mut self, text: String) {
        match self {
            #[cfg(not(target_os = "android"))]
            Self::System(c) => {
                let _ = c.set_text(text);
            }
            #[cfg(target_os = "android")]
            Self::Local(c) => *c = Some(text),
            #[cfg(target_os = "linux")]
            Self::Wayland(c) => c.store(text),
        }
    }

    pub fn text(&mut self) -> Option<String> {
        match self {
            #[cfg(not(target_os = "android"))]
            Self::System(c) => c.get_text().ok(),
            #[cfg(target_os = "android")]
            Self::Local(c) => c.clone(),
            #[cfg(target_os = "linux")]
            Self::Wayland(c) => c.load().ok(),
        }
    }
}
