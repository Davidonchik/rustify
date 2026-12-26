use winit::event_loop::ActiveEventLoop;

// Android: arboard has no backend there, so there is no clipboard (copy and paste stay off).
#[cfg(target_os = "android")]
pub(crate) enum Clipboard {}

#[cfg(target_os = "android")]
impl Clipboard {
    pub fn new(_el: &ActiveEventLoop) -> Option<Self> {
        None
    }

    pub fn set_text(&mut self, _text: String) {
        match *self {}
    }

    pub fn text(&mut self) -> Option<String> {
        match *self {}
    }
}

#[cfg(not(target_os = "android"))]
pub(crate) enum Clipboard {
    System(arboard::Clipboard),
    #[cfg(target_os = "linux")]
    Wayland(smithay_clipboard::Clipboard),
}

#[cfg(not(target_os = "android"))]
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
        arboard::Clipboard::new().ok().map(Self::System)
    }

    pub fn set_text(&mut self, text: String) {
        match self {
            Self::System(c) => {
                let _ = c.set_text(text);
            }
            #[cfg(target_os = "linux")]
            Self::Wayland(c) => c.store(text),
        }
    }

    pub fn text(&mut self) -> Option<String> {
        match self {
            Self::System(c) => c.get_text().ok(),
            #[cfg(target_os = "linux")]
            Self::Wayland(c) => c.load().ok(),
        }
    }
}
