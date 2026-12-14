//! Thin safe wrapper over the Windows Performance Data Helper (PDH) API.
//! Uses English counter paths, so it works on localized Windows installs too.

use windows::core::{HSTRING, PCWSTR};
use windows::Win32::System::Performance::*;

const FMT_DOUBLE_NOCAP: PDH_FMT = PDH_FMT(0x0000_0200 | 0x0000_8000);

pub struct PdhQuery {
    query: PDH_HQUERY,
    counters: Vec<PDH_HCOUNTER>,
}

#[derive(Clone, Copy, Debug)]
pub struct CounterId(usize);

impl PdhQuery {
    pub fn new() -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        let status = unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) };
        if status != 0 {
            return None;
        }
        Some(Self { query, counters: Vec::new() })
    }

    /// Add an English counter path, e.g. `\Processor Information(*)\% Processor Performance`.
    pub fn add(&mut self, path: &str) -> Option<CounterId> {
        let mut counter = PDH_HCOUNTER::default();
        let wide = HSTRING::from(path);
        let status = unsafe { PdhAddEnglishCounterW(self.query, &wide, 0, &mut counter) };
        if status != 0 {
            return None;
        }
        self.counters.push(counter);
        Some(CounterId(self.counters.len() - 1))
    }

    pub fn collect(&self) -> bool {
        unsafe { PdhCollectQueryData(self.query) == 0 }
    }

    #[allow(dead_code)]
    pub fn single(&self, id: CounterId) -> Option<f64> {
        let mut value = PDH_FMT_COUNTERVALUE::default();
        let status = unsafe {
            PdhGetFormattedCounterValue(self.counters[id.0], FMT_DOUBLE_NOCAP, None, &mut value)
        };
        if status != 0 || value.CStatus > 1 {
            return None;
        }
        let v = unsafe { value.Anonymous.doubleValue };
        v.is_finite().then_some(v)
    }

    /// Values of all instances of a wildcard counter.
    pub fn array(&self, id: CounterId) -> Vec<(String, f64)> {
        let counter = self.counters[id.0];
        let mut size: u32 = 0;
        let mut count: u32 = 0;
        let status = unsafe {
            PdhGetFormattedCounterArrayW(counter, FMT_DOUBLE_NOCAP, &mut size, &mut count, None)
        };
        if status != PDH_MORE_DATA || size == 0 {
            return Vec::new();
        }
        // Buffer of u64 to keep the item array properly aligned.
        let mut buf: Vec<u64> = vec![0u64; (size as usize).div_ceil(8) + 1];
        let items = buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        let status = unsafe {
            PdhGetFormattedCounterArrayW(counter, FMT_DOUBLE_NOCAP, &mut size, &mut count, Some(items))
        };
        if status != 0 {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count as usize {
            let item = unsafe { &*items.add(i) };
            if item.FmtValue.CStatus > 1 {
                continue;
            }
            let name = unsafe { item.szName.to_string().unwrap_or_default() };
            let v = unsafe { item.FmtValue.Anonymous.doubleValue };
            if v.is_finite() {
                out.push((name, v));
            }
        }
        out
    }
}

impl Drop for PdhQuery {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}
