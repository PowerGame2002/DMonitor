//! Mainboard / system: ACPI thermal zones and (on ASUS laptops) the ATK ACPI
//! interface for fan speeds and CPU/GPU temperatures.

use super::pdh::{CounterId, PdhQuery};
use super::{win, Provider};
use crate::model::*;
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::IO::DeviceIoControl;

// ---------------------------------------------------------------- ASUS ATK ----

const ATK_IOCTL: u32 = 0x0022_240C;
const DSTS: u32 = 0x5354_5344;

struct Atk {
    handle: HANDLE,
}

impl Atk {
    fn open() -> Option<Self> {
        let path = win::wide(r"\\.\ATKACPI");
        let handle = unsafe {
            CreateFileW(
                &path,
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            )
        }
        .ok()?;
        if handle.is_invalid() {
            return None;
        }
        Some(Self { handle })
    }

    /// Calls the DSTS (device status) ACPI method. Returns the raw status minus the presence bit.
    fn device_get(&self, device_id: u32) -> Option<i32> {
        let mut input = [0u8; 16];
        input[0..4].copy_from_slice(&DSTS.to_le_bytes());
        input[4..8].copy_from_slice(&8u32.to_le_bytes());
        input[8..12].copy_from_slice(&device_id.to_le_bytes());
        let mut output = [0u8; 16];
        let mut ret = 0u32;
        unsafe {
            DeviceIoControl(
                self.handle,
                ATK_IOCTL,
                Some(input.as_ptr() as *const _),
                input.len() as u32,
                Some(output.as_mut_ptr() as *mut _),
                output.len() as u32,
                Some(&mut ret),
                None,
            )
            .ok()?;
        }
        let status = i32::from_le_bytes(output[0..4].try_into().unwrap());
        Some(status - 65536)
    }
}

impl Drop for Atk {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

#[derive(Clone, Copy)]
enum AtkKind {
    Fan,
    Temp,
}

const ATK_SENSORS: &[(u32, &str, &str, AtkKind)] = &[
    (0x0012_0094, "atk_cpu", "CPU", AtkKind::Temp),
    (0x0012_0093, "atk_pch", "PCH", AtkKind::Temp),
    (0x0012_0097, "atk_gpu", "GPU", AtkKind::Temp),
    (0x0011_0013, "atk_cpu_fan", "CPU", AtkKind::Fan),
    (0x0011_0014, "atk_gpu_fan", "GPU", AtkKind::Fan),
    (0x0011_0031, "atk_mid_fan", "Mid", AtkKind::Fan),
];

fn atk_value(raw: i32, kind: AtkKind) -> Option<f64> {
    match kind {
        AtkKind::Temp => (raw > 0 && raw < 150).then_some(raw as f64),
        AtkKind::Fan => {
            let mut v = raw;
            if v < 0 {
                v += 65536;
                if v <= 0 || v > 100 {
                    return None;
                }
            }
            (v >= 0 && v < 400).then_some(v as f64 * 100.0)
        }
    }
}

// --------------------------------------------------------------- Provider ----

pub struct SystemProvider {
    name: String,
    q: Option<PdhQuery>,
    tz_hp: Option<CounterId>,
    tz: Option<CounterId>,
    atk: Option<Atk>,
    atk_present: Vec<usize>,
}

impl SystemProvider {
    pub fn new() -> Self {
        let bios = r"HARDWARE\DESCRIPTION\System\BIOS";
        let manu = win::reg_string(bios, "BaseBoardManufacturer")
            .or_else(|| win::reg_string(bios, "SystemManufacturer"))
            .unwrap_or_default();
        let product = win::reg_string(bios, "BaseBoardProduct")
            .or_else(|| win::reg_string(bios, "SystemProductName"))
            .unwrap_or_default();
        let mut name = format!("{} {}", manu, product).trim().to_string();
        if name.is_empty() {
            name = "Mainboard".to_string();
        }
        let mut q = PdhQuery::new();
        let (mut tz_hp, mut tz) = (None, None);
        if let Some(q) = q.as_mut() {
            tz_hp = q.add(r"\Thermal Zone Information(*)\High Precision Temperature");
            tz = q.add(r"\Thermal Zone Information(*)\Temperature");
            q.collect();
        }
        let atk = Atk::open();
        let mut atk_present = Vec::new();
        if let Some(a) = atk.as_ref() {
            for (i, (id, _, _, kind)) in ATK_SENSORS.iter().enumerate() {
                if let Some(raw) = a.device_get(*id) {
                    // Fans may legitimately read 0 when idle; presence = method answered sanely.
                    let plausible = match kind {
                        AtkKind::Temp => atk_value(raw, *kind).is_some(),
                        AtkKind::Fan => raw >= 0 || atk_value(raw, *kind).is_some(),
                    };
                    if plausible {
                        atk_present.push(i);
                    }
                }
            }
        }
        Self { name, q, tz_hp, tz, atk, atk_present }
    }
}

impl Provider for SystemProvider {
    fn update(&mut self, out: &mut Vec<Hardware>) {
        let mut hw = Hardware::new("mainboard", self.name.clone(), HardwareKind::Mainboard);
        if let Some(q) = self.q.as_ref() {
            q.collect();
            let mut zones: Vec<(String, f64)> = self
                .tz_hp
                .map(|c| q.array(c))
                .unwrap_or_default()
                .into_iter()
                .map(|(n, v)| (n, v / 10.0 - 273.15))
                .collect();
            if zones.is_empty() {
                zones = self
                    .tz
                    .map(|c| q.array(c))
                    .unwrap_or_default()
                    .into_iter()
                    .map(|(n, v)| (n, v - 273.15))
                    .collect();
            }
            zones.sort_by(|a, b| a.0.cmp(&b.0));
            for (name, c) in zones {
                if c > -50.0 && c < 200.0 {
                    let key = format!("tz_{}", name.replace(['\\', '.'], "_"));
                    hw.add(SensorKind::Temperature, &key, name, Unit::Celsius, Some(c));
                }
            }
        }
        // The EC's CPU temperature is attached to the CPU device (merged by id).
        let mut cpu = Hardware::new("cpu", "", HardwareKind::Cpu);
        if let Some(atk) = self.atk.as_ref() {
            for &i in &self.atk_present {
                let (id, key, name, kind) = ATK_SENSORS[i];
                let v = atk.device_get(id).and_then(|raw| atk_value(raw, kind));
                match kind {
                    AtkKind::Temp if key == "atk_cpu" => {
                        // With PawnIO the CPU device shows real per-core / package readings instead.
                        if !super::pawnio::msr_active() {
                            cpu.add(SensorKind::Temperature, key, "CPU Package (EC)", Unit::Celsius, v);
                        }
                        hw.add(SensorKind::Temperature, key, name, Unit::Celsius, v);
                    }
                    AtkKind::Temp if key == "atk_pch" => {
                        let label = if super::pawnio::is_intel_cpu() { "Intel PCH" } else { "PCH" };
                        hw.add(SensorKind::Temperature, key, label, Unit::Celsius, v);
                    }
                    AtkKind::Temp => {
                        hw.add(SensorKind::Temperature, key, name, Unit::Celsius, v);
                    }
                    AtkKind::Fan => {
                        hw.add(SensorKind::Fan, key, name, Unit::Rpm, Some(v.unwrap_or(0.0)));
                    }
                }
            }
        }
        if !hw.groups.is_empty() {
            out.push(hw);
        }
        if !cpu.groups.is_empty() {
            out.push(cpu);
        }
    }
}
