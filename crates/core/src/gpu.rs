use std::io;

/// Reads the load of the busiest GPU.
pub struct GpuMeter(source::Gpus);

impl GpuMeter {
    pub fn new() -> io::Result<Self> {
        source::Gpus::new().map(Self)
    }

    /// Percent. `None` when no GPU reports a load.
    pub fn read(&mut self) -> io::Result<Option<f32>> {
        Ok(self.0.read()?.map(|load| load.clamp(0.0, 100.0)))
    }
}

#[cfg(not(windows))]
mod source {
    use std::io;

    pub struct Gpus(sysinfo::Gpus);

    impl Gpus {
        pub fn new() -> io::Result<Self> {
            sysinfo::Gpus::new().map(Self).map_err(io::Error::other)
        }

        pub fn read(&mut self) -> io::Result<Option<f32>> {
            self.0.refresh(true);
            Ok(self.0.iter().filter_map(|g| g.usage()).reduce(f32::max))
        }
    }
}

#[cfg(windows)]
mod source {
    use std::io;
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::System::Performance::{
        PDH_CSTATUS_INVALID_DATA, PDH_CSTATUS_NEW_DATA, PDH_FMT_COUNTERVALUE_ITEM_W,
        PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_INVALID_DATA, PDH_MORE_DATA, PDH_NO_DATA,
        PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
        PdhOpenQueryW,
    };
    use windows_sys::core::w;

    /// An open query over every GPU engine of every process: the counter Task Manager reads.
    /// Windows expands the wildcard again on each read, so new processes count.
    pub struct Gpus {
        query: PDH_HQUERY,
        counter: PDH_HCOUNTER,
        /// The items, then the names they point to. Reused, and `u64` for the items' alignment.
        buffer: Vec<u64>,
    }

    // SAFETY: PDH handles aren't tied to the thread that opened them.
    unsafe impl Send for Gpus {}

    impl Gpus {
        pub fn new() -> io::Result<Self> {
            let mut gpus = Self {
                query: null_mut(),
                counter: null_mut(),
                buffer: Vec::new(),
            };
            let path = w!("\\GPU Engine(*)\\Utilization Percentage");
            // SAFETY: valid out pointers and a static path. Dropping `gpus` closes the query.
            unsafe {
                check(PdhOpenQueryW(null(), 0, &mut gpus.query))?;
                check(PdhAddEnglishCounterW(
                    gpus.query,
                    path,
                    0,
                    &mut gpus.counter,
                ))?;
            }
            Ok(gpus)
        }

        /// `None` on the first read too: a load is a difference between two.
        pub fn read(&mut self) -> io::Result<Option<f32>> {
            // SAFETY: `query` is open for as long as `self` lives.
            let collected = unsafe { PdhCollectQueryData(self.query) };
            if collected == PDH_NO_DATA {
                return Ok(None);
            }
            check(collected)?;
            Ok(super::busiest_engine(self.engines()?))
        }

        fn engines(&mut self) -> io::Result<Vec<(String, f64)>> {
            // Engines come and go, so the room they need may grow between two calls.
            const TRIES: usize = 6;
            for _ in 0..TRIES {
                let mut bytes = (self.buffer.len() * 8) as u32;
                let mut count = 0;
                let items = self
                    .buffer
                    .as_mut_ptr()
                    .cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
                // SAFETY: `items` has room for `bytes`, and PDH writes no more than that.
                let status = unsafe {
                    PdhGetFormattedCounterArrayW(
                        self.counter,
                        PDH_FMT_DOUBLE,
                        &mut bytes,
                        &mut count,
                        if bytes == 0 { null_mut() } else { items },
                    )
                };
                match status {
                    // Windows only says how much it needs when asked without a buffer.
                    PDH_MORE_DATA if self.buffer.is_empty() => {
                        self.buffer = vec![0; (bytes as usize).div_ceil(8)];
                    }
                    PDH_MORE_DATA => self.buffer.clear(),
                    0 if count > 0 && !self.buffer.is_empty() => {
                        // SAFETY: PDH filled `count` items, whose names lie in the same buffer.
                        let items = unsafe { std::slice::from_raw_parts(items, count as usize) };
                        return Ok(items.iter().filter_map(engine).collect());
                    }
                    // Invalid: the first read has no earlier one to compare with.
                    // Windows has two codes for that.
                    0 | PDH_NO_DATA | PDH_INVALID_DATA | PDH_CSTATUS_INVALID_DATA => {
                        return Ok(Vec::new());
                    }
                    failed => return Err(error(failed)),
                }
            }
            Err(error(PDH_MORE_DATA))
        }
    }

    impl Drop for Gpus {
        fn drop(&mut self) {
            if !self.query.is_null() {
                // SAFETY: opened by `new` and closed only here.
                unsafe { PdhCloseQuery(self.query) };
            }
        }
    }

    fn engine(item: &PDH_FMT_COUNTERVALUE_ITEM_W) -> Option<(String, f64)> {
        if item.FmtValue.CStatus > PDH_CSTATUS_NEW_DATA || item.szName.is_null() {
            return None;
        }
        // SAFETY: a valid item has a NUL-terminated name and, as asked for, a double.
        unsafe {
            let mut length = 0;
            while *item.szName.add(length) != 0 {
                length += 1;
            }
            let name = std::slice::from_raw_parts(item.szName, length);
            Some((
                String::from_utf16_lossy(name),
                item.FmtValue.Anonymous.doubleValue,
            ))
        }
    }

    fn check(status: u32) -> io::Result<()> {
        if status == 0 {
            Ok(())
        } else {
            Err(error(status))
        }
    }

    fn error(status: u32) -> io::Error {
        io::Error::other(format!("GPU counter: PDH error 0x{status:X}"))
    }
}

/// As Task Manager counts: an engine's load is the sum over processes, and a GPU is as busy as its
/// busiest engine. Names look like "pid_12_luid_0x0_0xC7F1_phys_0_eng_3_engtype_3D".
#[cfg(any(windows, test))]
fn busiest_engine(loads: Vec<(String, f64)>) -> Option<f32> {
    let mut engines = std::collections::HashMap::<String, f64>::new();
    for (name, load) in loads {
        let engine = name
            .strip_prefix("pid_")
            .and_then(|rest| rest.split_once('_'))
            .map_or(name.as_str(), |(_, engine)| engine);
        *engines.entry(engine.to_owned()).or_default() += load;
    }
    engines
        .into_values()
        .reduce(f64::max)
        .map(|load| load as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processes_add_up_per_engine_and_engines_do_not() {
        let loads = [
            ("pid_1_luid_0x0_0xA_phys_0_eng_0_engtype_3D", 20.0),
            ("pid_2_luid_0x0_0xA_phys_0_eng_0_engtype_3D", 15.0),
            ("pid_2_luid_0x0_0xA_phys_0_eng_1_engtype_Copy", 30.0),
        ];
        let loads = loads.map(|(name, load)| (name.to_owned(), load)).to_vec();
        assert_eq!(busiest_engine(loads), Some(35.0));
        assert_eq!(busiest_engine(Vec::new()), None);
    }

    #[test]
    fn reads_without_failing() {
        let load = GpuMeter::new().unwrap().read().unwrap();
        assert!(load.is_none_or(|load| (0.0..=100.0).contains(&load)));
    }
}
