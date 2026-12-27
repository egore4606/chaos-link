//! Screamers that come with the app, so the button works before the host adds own files.

use chaos_link_core::models::AppSettings;
use chaos_link_core::storage::StoragePaths;
use std::path::Path;

/// Raise together with a new set in [`STARTER`].
const STARTER_VERSION: u32 = 1;

macro_rules! pair {
    ($name:literal) => {
        (
            $name,
            include_bytes!(concat!("../media/screamers/", $name, ".webp")).as_slice(),
            include_bytes!(concat!("../media/screamers/", $name, ".ogg")).as_slice(),
        )
    };
}

/// A picture gets the sound with the same name.
const STARTER: &[(&str, &[u8], &[u8])] = &[
    pair!("freddy"),
    pair!("foxy"),
    pair!("mokryi-kot"),
    pair!("goomba"),
    pair!("bobr"),
    pair!("kotik"),
    pair!("anketa"),
];

/// Copies the files into the default folders once. Existing files stay as they are, and files
/// the host deletes later do not return. Returns whether the settings changed.
pub fn install_starter_screamers(
    paths: &StoragePaths,
    settings: &mut AppSettings,
) -> std::io::Result<bool> {
    if settings.starter_screamers >= STARTER_VERSION {
        return Ok(false);
    }
    let images = paths.default_screamer_images_dir();
    let sounds = paths.default_screamer_sounds_dir();
    std::fs::create_dir_all(&images)?;
    std::fs::create_dir_all(&sounds)?;
    for (name, image, sound) in STARTER {
        write_new(&images.join(format!("{name}.webp")), image)?;
        write_new(&sounds.join(format!("{name}.ogg")), sound)?;
    }
    settings.starter_screamers = STARTER_VERSION;
    Ok(true)
}

fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if path.exists() {
        return Ok(());
    }
    std::fs::write(path, bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copies_once_and_respects_deleted_files() {
        let root = std::env::temp_dir().join(format!("chaos-starter-{}", uuid::Uuid::new_v4()));
        let paths = StoragePaths::new(root.join("config"), root.join("data"));
        let mut settings = AppSettings::default();
        assert!(matches!(
            install_starter_screamers(&paths, &mut settings),
            Ok(true)
        ));
        let images = paths.default_screamer_images_dir();
        let sounds = paths.default_screamer_sounds_dir();
        assert_eq!(
            chaos_link_core::effects::count_screamer_media(&images, &sounds),
            (STARTER.len(), STARTER.len())
        );
        let _ = std::fs::remove_file(images.join(format!("{}.webp", STARTER[0].0)));
        assert!(matches!(
            install_starter_screamers(&paths, &mut settings),
            Ok(false)
        ));
        assert_eq!(
            chaos_link_core::effects::count_screamer_media(&images, &sounds).0,
            STARTER.len() - 1
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
