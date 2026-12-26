use std::env;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=windows-font-changer.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let icon_path = out_dir.join("windows-font-changer.ico");
    write_desktop_icon(&icon_path);

    winresource::WindowsResource::new()
        .set_icon(icon_path.to_str().expect("icon path"))
        .set("ProductName", "Windows Font Changer")
        .set("FileDescription", "Change Windows system fonts")
        .set("OriginalFilename", "Windows Font Changer.exe")
        .compile()
        .expect("failed to embed windows-font-changer.ico");
}

/// The installed `rc.exe` keeps only a 16×16 frame from a PNG-compressed icon,
/// so Explorer has nothing to show at desktop sizes. Expand the source into
/// uncompressed bitmap frames at the sizes Windows actually requests.
fn write_desktop_icon(path: &std::path::Path) {
    let source = image::load_from_memory_with_format(
        include_bytes!("windows-font-changer.ico"),
        image::ImageFormat::Ico,
    )
    .expect("windows-font-changer.ico")
    .into_rgba8();

    let sizes = [16u32, 24, 32, 40, 48, 64, 96, 128, 256];
    let frames: Vec<Vec<u8>> = sizes
        .iter()
        .map(|&size| {
            let image = if source.width() == size && source.height() == size {
                source.clone()
            } else {
                image::imageops::resize(
                    &source,
                    size,
                    size,
                    image::imageops::FilterType::Lanczos3,
                )
            };
            encode_dib(&image)
        })
        .collect();

    let mut file = File::create(path).expect("create icon");
    file.write_all(&pack_ico(&frames)).expect("write icon");
}

fn encode_dib(image: &image::RgbaImage) -> Vec<u8> {
    let width = image.width();
    let height = image.height();
    let mut dib = Vec::with_capacity(40 + (width * height * 4) as usize);

    dib.extend_from_slice(&40u32.to_le_bytes());
    dib.extend_from_slice(&(width as i32).to_le_bytes());
    dib.extend_from_slice(&((height as i32) * 2).to_le_bytes());
    dib.extend_from_slice(&1u16.to_le_bytes());
    dib.extend_from_slice(&32u16.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&(width * height * 4).to_le_bytes());
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0i32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());
    dib.extend_from_slice(&0u32.to_le_bytes());

    for y in (0..height).rev() {
        for x in 0..width {
            let pixel = image.get_pixel(x, y);
            dib.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }

    let mask_stride = ((width + 31) / 32) * 4;
    dib.extend(std::iter::repeat(0u8).take((mask_stride * height) as usize));
    dib
}

fn pack_ico(frames: &[Vec<u8>]) -> Vec<u8> {
    let count = frames.len() as u16;
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&0u16.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&count.to_le_bytes());

    let mut offset = 6 + 16 * frames.len() as u32;
    for frame in frames {
        let (width, height) = dib_size(frame);
        bytes.push(if width >= 256 { 0 } else { width as u8 });
        bytes.push(if height >= 256 { 0 } else { height as u8 });
        bytes.push(0);
        bytes.push(0);
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&32u16.to_le_bytes());
        bytes.extend_from_slice(&(frame.len() as u32).to_le_bytes());
        bytes.extend_from_slice(&offset.to_le_bytes());
        offset += frame.len() as u32;
    }
    for frame in frames {
        bytes.extend_from_slice(frame);
    }
    bytes
}

fn dib_size(frame: &[u8]) -> (u32, u32) {
    let width = i32::from_le_bytes(frame[4..8].try_into().unwrap()) as u32;
    let height = i32::from_le_bytes(frame[8..12].try_into().unwrap()) as u32 / 2;
    (width, height)
}
