/// A share of the memory, named as the system's own monitor names it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MemoryPart {
    pub name: &'static str,
    pub bytes: u64,
}

/// Empty when unreadable, and on Linux, which isn't supported yet.
pub fn parts() -> Vec<MemoryPart> {
    let parts = source::parts().unwrap_or_else(|| {
        eprintln!("sysbeat: the parts of the memory are unreadable");
        Vec::new()
    });
    parts
        .into_iter()
        .map(|(name, bytes)| MemoryPart { name, bytes })
        .collect()
}

type Parts = Vec<(&'static str, u64)>;

#[cfg(target_os = "macos")]
mod source {
    use std::sync::OnceLock;

    use super::Parts;

    /// Counted as Activity Monitor does.
    pub fn parts() -> Option<Parts> {
        let stats = statistics()?;
        // SAFETY: takes a known constant and touches no memory.
        let page = u64::try_from(unsafe { libc::sysconf(libc::_SC_PAGESIZE) }).ok()?;
        let bytes = |pages: u32| u64::from(pages) * page;
        let purgeable = stats.purgeable_count;
        Some(vec![
            (
                "App",
                bytes(stats.internal_page_count.saturating_sub(purgeable)),
            ),
            ("Wired", bytes(stats.wire_count)),
            ("Compressed", bytes(stats.compressor_page_count)),
            ("Cached files", bytes(stats.external_page_count + purgeable)),
        ])
    }

    fn statistics() -> Option<libc::vm_statistics64> {
        let mut stats = std::mem::MaybeUninit::<libc::vm_statistics64>::zeroed();
        let mut count = libc::HOST_VM_INFO64_COUNT;
        // SAFETY: `stats` has room for `count` integers, and all zeroes is a valid value of it.
        unsafe {
            let status = libc::host_statistics64(
                host(),
                libc::HOST_VM_INFO64,
                stats.as_mut_ptr().cast(),
                &mut count,
            );
            (status == libc::KERN_SUCCESS).then(|| stats.assume_init())
        }
    }

    /// Asked for once: every call takes another reference to the port.
    #[allow(deprecated)] // libc points to another crate for this one function.
    fn host() -> libc::mach_port_t {
        static HOST: OnceLock<libc::mach_port_t> = OnceLock::new();
        // SAFETY: takes nothing and returns a port.
        *HOST.get_or_init(|| unsafe { libc::mach_host_self() })
    }
}

#[cfg(windows)]
mod source {
    use windows_sys::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};

    use super::Parts;

    pub fn parts() -> Option<Parts> {
        let mut info = PERFORMANCE_INFORMATION::default();
        let size = size_of::<PERFORMANCE_INFORMATION>() as u32;
        // SAFETY: `info` is a valid out pointer of `size` bytes.
        if unsafe { GetPerformanceInfo(&mut info, size) } == 0 {
            return None;
        }
        let bytes = |pages: usize| pages as u64 * info.PageSize as u64;
        let in_use = info.PhysicalTotal.saturating_sub(info.PhysicalAvailable);
        Some(vec![
            ("In use", bytes(in_use)),
            ("Available", bytes(info.PhysicalAvailable)),
            ("Cached", bytes(info.SystemCache)),
            ("Committed", bytes(info.CommitTotal)),
        ])
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
mod source {
    pub fn parts() -> Option<super::Parts> {
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    #[cfg(any(windows, target_os = "macos"))]
    fn the_parts_are_there_and_plausible() {
        let parts = super::parts();
        assert_eq!(parts.len(), 4);
        assert!(parts.iter().all(|p| p.bytes < 1 << 44));
        assert!(parts[0].bytes > 1 << 26, "{parts:?}");
    }
}
