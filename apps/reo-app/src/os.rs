//! The Windows versions reo runs on: 10 22H2 and 11.

/// The Windows version, as the kernel reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub build: u32,
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{} build {}", self.major, self.minor, self.build)
    }
}

/// Windows 10 22H2's build. Windows 11 builds are higher (22000 and up).
const WINDOWS_10_22H2: u32 = 19045;

/// `Err` with why reo won't run on `version`.
pub fn check(version: Version) -> Result<(), String> {
    if version.major > 10 || (version.major == 10 && version.build >= WINDOWS_10_22H2) {
        Ok(())
    } else {
        Err(format!(
            "reo needs Windows 10 22H2 (build {WINDOWS_10_22H2}) or Windows 11; this is \
             Windows {version}"
        ))
    }
}

/// The Windows this runs on. `RtlGetVersion`, unlike `GetVersionEx`, reports
/// the real version whatever the exe's manifest declares.
#[cfg(windows)]
pub fn current() -> Version {
    use windows::Wdk::System::SystemServices::RtlGetVersion;
    use windows::Win32::System::SystemInformation::OSVERSIONINFOW;

    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
        ..Default::default()
    };
    // SAFETY: fills a local structure whose size field is set; it always
    // succeeds.
    let _ = unsafe { RtlGetVersion(&mut info) };
    Version {
        major: info.dwMajorVersion,
        minor: info.dwMinorVersion,
        build: info.dwBuildNumber,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn windows(major: u32, minor: u32, build: u32) -> Version {
        Version {
            major,
            minor,
            build,
        }
    }

    #[test]
    fn windows_10_22h2_and_windows_11_are_supported() {
        assert_eq!(check(windows(10, 0, 19045)), Ok(()));
        assert_eq!(check(windows(10, 0, 22000)), Ok(()));
        assert_eq!(check(windows(10, 0, 26300)), Ok(()));
    }

    #[test]
    fn a_later_major_version_is_supported_whatever_its_build() {
        assert_eq!(check(windows(11, 0, 100)), Ok(()));
    }

    #[test]
    fn older_windows_10_and_older_windows_are_refused_with_the_reason() {
        assert_eq!(
            check(windows(10, 0, 19044)),
            Err(
                "reo needs Windows 10 22H2 (build 19045) or Windows 11; this is Windows \
                 10.0 build 19044"
                    .to_owned()
            )
        );
        assert!(check(windows(6, 3, 9600)).is_err());
        assert!(check(windows(6, 1, 30000)).is_err());
    }
}
