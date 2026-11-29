pub const FONTS: [(&str, &[u8]); 10] = [
    (
        "FiraSans-Regular.ttf",
        include_bytes!("../../res/FiraSans-Regular.ttf"),
    ),
    (
        "FiraSans-Bold.ttf",
        include_bytes!("../../res/FiraSans-Bold.ttf"),
    ),
    (
        "FiraSansCondensed-Regular.ttf",
        include_bytes!("../../res/FiraSansCondensed-Regular.ttf"),
    ),
    (
        "FiraSansCondensed-Bold.ttf",
        include_bytes!("../../res/FiraSansCondensed-Bold.ttf"),
    ),
    (
        "AlegreyaSC-Regular.ttf",
        include_bytes!("../../res/AlegreyaSC-Regular.ttf"),
    ),
    (
        "AlegreyaSC-Bold.ttf",
        include_bytes!("../../res/AlegreyaSC-Bold.ttf"),
    ),
    (
        "NotoMono-Regular.ttf",
        include_bytes!("../../res/NotoMono-Regular.ttf"),
    ),
    (
        "MaterialSymbolsRounded-Regular.ttf",
        include_bytes!("../../res/MaterialSymbolsRounded-Regular.ttf"),
    ),
    (
        "Inter-Regular.ttf",
        include_bytes!("../../res/Inter-Regular.ttf"),
    ),
    (
        "Inter-Bold.ttf",
        include_bytes!("../../res/Inter-Bold.ttf"),
    ),
];

pub fn image(name: &str) -> Option<&'static [u8]> {
    match name {
        "prelaunch-bg.png" => Some(include_bytes!("../../res/prelaunch-bg.png")),
        "logo.png" => Some(include_bytes!("../../res/logo.png")),
        "icon.png" => Some(include_bytes!("../../res/icon.png")),
        _ => None,
    }
}
