use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

/// refid: 155
pub fn move_to_trash(path: &Path) -> Result<(), String> {
    if !available() {
        return Err(NOT_INSTALLED.into());
    }
    // refid: 156
    let output = Command::new("gio").arg("trash").arg(path).env("LC_ALL", "C.UTF-8").output();
    match output {
        Ok(output) if output.status.success() => Ok(()),
        Ok(output) => Err(reason(&String::from_utf8_lossy(&output.stderr))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Err("gio is not installed".into()),
        Err(error) => Err(error.to_string()),
    }
}

pub const NOT_INSTALLED: &str = "Thunar is not installed";

pub fn available() -> bool {
    thunar_installed(std::env::var_os("PATH").as_deref())
}

fn thunar_installed(path: Option<&OsStr>) -> bool {
    let Some(path) = path else { return false };
    std::env::split_paths(path).any(|folder| {
        ["thunar", "Thunar"].iter().any(|name| {
            std::fs::metadata(folder.join(name)).is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0)
        })
    })
}

/// refid: 157
fn reason(errors: &str) -> String {
    let line = errors.lines().find(|line| !line.trim().is_empty()).unwrap_or("gio failed").trim();
    line.rsplit(": ").next().unwrap_or(line).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reason_is_the_last_part_of_the_gio_message() {
        assert_eq!(
            reason("gio: file:///tmp/a%20b.png: Trashing on system internal mounts is not supported\n"),
            "Trashing on system internal mounts is not supported"
        );
        assert_eq!(
            reason("gio: file:///home/u/a.png: Error trashing file /home/u/a.png: No such file or directory\n"),
            "No such file or directory"
        );
        assert_eq!(reason(""), "gio failed");
    }

    #[test]
    fn thunar_is_found_only_as_an_executable_file_in_the_path() {
        let base = std::env::temp_dir().join(format!("pixelview-trash-test-{}", std::process::id()));
        let (with, without) = (base.join("with"), base.join("without"));
        std::fs::create_dir_all(&with).unwrap();
        std::fs::create_dir_all(&without).unwrap();
        std::fs::write(with.join("thunar"), "").unwrap();
        std::fs::write(without.join("thunar"), "").unwrap();
        std::fs::set_permissions(with.join("thunar"), std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::set_permissions(without.join("thunar"), std::fs::Permissions::from_mode(0o644)).unwrap();

        let joined = std::env::join_paths([&without, &with]).unwrap();
        assert!(thunar_installed(Some(&joined)));
        assert!(!thunar_installed(Some(without.as_os_str())));
        assert!(!thunar_installed(Some(OsStr::new(""))));
        assert!(!thunar_installed(None));
        std::fs::remove_dir_all(&base).unwrap();
    }
}
