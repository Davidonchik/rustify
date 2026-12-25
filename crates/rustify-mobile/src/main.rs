//! The phone interface in a window, to try it without a phone.
//! `rustify-mobile-preview 360 740` opens it at another size. With a folder, it plays the
//! files in it instead of showing made-up music.

fn main() -> Result<(), String> {
    let mut options = rustify_mobile::options();
    let (mut size, mut folder) = (Vec::new(), None);
    for arg in std::env::args_os().skip(1) {
        match arg.to_str().and_then(|a| a.parse::<f32>().ok()) {
            Some(n) => size.push(n),
            None => folder = Some(std::path::PathBuf::from(arg)),
        }
    }
    if let [w, h] = size[..] {
        options.size = (w, h);
    }
    let app = match folder {
        Some(folder) => {
            let folder = std::path::absolute(&folder).map_err(|e| e.to_string())?;
            let label = folder.display().to_string();
            rustify_mobile::Rustify::with_folder(folder, label, None)
        }
        None => rustify_mobile::Rustify::new(),
    };
    rust_glass::run(options, app)
}
