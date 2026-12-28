//! The `pinproc` module pyprocgame expects, without the board: the DMD buffer, the numbers of the
//! switches, lamps and coils, and the driver states. Behaviour of libpinproc / pypinproc (MIT).
use pyo3::{exceptions::PyValueError, prelude::*, types::{PyAny, PyBytes, PyDict, PyString}};
use std::sync::OnceLock;

/// Dots of a frame or a font: low nibble = brightness, high nibble = color or opacity.
#[pyclass(subclass)]
pub struct DMDBuffer { w: i64, h: i64, dots: Vec<u8> }

fn alpha_map() -> &'static [u8] {
    static MAP: OnceLock<Vec<u8>> = OnceLock::new();
    MAP.get_or_init(|| {
        let mut m = vec![0u8; 65536];
        for s in 0..256usize {
            for d in 0..256usize {
                let (sd, sa, dd, da) = ((s & 15) as f32, (s >> 4) as f32, (d & 15) as f32, (d >> 4) as f32);
                let a = (sa + da * ((15.0 - sa) / 15.0)) as u8;
                let dot = if a == 0 { 0 } else {
                    ((sd * (sa / 15.0) + dd * (da / 15.0) * ((15.0 - sa) / 15.0)) / (a as f32 / 15.0)) as u8
                };
                m[s * 256 + d] = (a << 4) | (dot & 15);
            }
        }
        m
    })
}

#[pymethods]
impl DMDBuffer {
    #[new]
    #[pyo3(signature = (width, height, *_args, **_kw))]
    fn new(width: f64, height: f64, _args: &Bound<'_, PyAny>, _kw: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        let (w, h) = ((width as i64).max(0), (height as i64).max(0));
        let size = w.checked_mul(h).filter(|s| *s <= 1 << 26).ok_or_else(|| PyValueError::new_err("The buffer is too large"))?;
        Ok(Self { w, h, dots: vec![0; size as usize] })
    }
    #[pyo3(signature = (*_args, **_kw))]
    fn __init__(&self, _args: &Bound<'_, PyAny>, _kw: Option<&Bound<'_, PyDict>>) {}
    fn clear(&mut self) { self.dots.fill(0) }
    /// `data`: bytes, or a Python 2 string.
    fn set_data(&mut self, data: &Bound<'_, PyAny>) -> PyResult<()> {
        let data: Vec<u8> = match data.cast::<PyString>() {
            Ok(s) => s.to_str()?.chars().map(|c| c as u8).collect(),
            Err(_) => data.extract()?,
        };
        if data.len() != self.dots.len() { return Err(PyValueError::new_err("Buffer length is incorrect")); }
        self.dots.copy_from_slice(&data);
        Ok(())
    }
    /// A Python 2 string.
    fn get_data(&self) -> String { self.dots.iter().map(|d| *d as char).collect() }
    fn get_data_mult(&self) -> String { self.dots.iter().map(|d| ((d & 15) * 16) as char).collect() }
    /// For the plugin: a frame of the framework has its own `width` and `height`, a bare buffer has not.
    fn dot_size(&self) -> (i64, i64) { (self.w, self.h) }
    /// For the plugin: bytes, faster.
    fn dots<'py>(&self, py: Python<'py>) -> Bound<'py, PyBytes> { PyBytes::new(py, &self.dots) }
    fn get_dot(&self, x: i64, y: i64) -> PyResult<u8> { self.at(x, y).map(|i| self.dots[i]) }
    fn set_dot(&mut self, x: i64, y: i64, value: i64) -> PyResult<()> { let i = self.at(x, y)?; self.dots[i] = value as u8; Ok(()) }
    fn fill_rect(&mut self, x: f64, y: f64, width: f64, height: f64, value: i64) {
        let (x, y, r, b) = (x as i64, y as i64, (x as i64).saturating_add(width as i64), (y as i64).saturating_add(height as i64));
        for yy in y.max(0)..b.min(self.h) { for xx in x.max(0)..r.min(self.w) { self.dots[(yy * self.w + xx) as usize] = value as u8; } }
    }
    #[pyo3(signature = (dst, dst_x, dst_y, src_x, src_y, width, height, op = "copy"))]
    #[allow(clippy::too_many_arguments)]
    fn copy_to_rect(slf: &Bound<'_, Self>, dst: &Bound<'_, DMDBuffer>, dst_x: i64, dst_y: i64, src_x: i64, src_y: i64, width: i64, height: i64, op: &str) -> PyResult<()> {
        let src = if slf.is(dst) { None } else { Some(slf.borrow()) };
        let (sw, sh, copy);
        let dots: &[u8] = match &src {
            Some(s) => { sw = s.w; sh = s.h; &s.dots }
            None => { let s = slf.borrow(); sw = s.w; sh = s.h; copy = s.dots.clone(); &copy }
        };
        let mut d = dst.borrow_mut();
        let (dw, dh) = (d.w, d.h);
        let map = alpha_map();
        // Only what is inside of both
        let inside = |src: i64, dst: i64, size: i64, of_src: i64, of_dst: i64| 0.max(src.saturating_neg()).max(dst.saturating_neg())..size.min(of_src.saturating_sub(src)).min(of_dst.saturating_sub(dst));
        for y in inside(src_y, dst_y, height, sh, dh) {
            let (sy, dy) = (src_y + y, dst_y + y);
            for x in inside(src_x, dst_x, width, sw, dw) {
                let (sx, dx) = (src_x + x, dst_x + x);
                let s = dots[(sy * sw + sx) as usize];
                let t = &mut d.dots[(dy * dw + dx) as usize];
                *t = match op {
                    "copy" => s,
                    "add" => (*t as u16 + s as u16).min(15) as u8,
                    "sub" => t.saturating_sub(s),
                    "blacksrc" => if s & 15 != 0 { (*t & 0xf0) | (s & 15) } else { *t },
                    "alpha" => (*t & 0xf0) | (map[s as usize * 256 + (*t | 0xf0) as usize] & 15),
                    "alphaboth" => map[s as usize * 256 + *t as usize],
                    _ => return Err(PyValueError::new_err(format!("Operation type '{op}' not recognized."))),
                };
            }
        }
        Ok(())
    }
}
impl DMDBuffer {
    fn at(&self, x: i64, y: i64) -> PyResult<usize> {
        if x < 0 || y < 0 || x >= self.w || y >= self.h { return Err(PyValueError::new_err("X or Y are out of range")); }
        Ok((y * self.w + x) as usize)
    }
}

pub const WPC_ALPHA: i64 = 2;
pub const WPC: i64 = 3;
pub const WPC95: i64 = 4;

pub const WHITESTAR: i64 = 5;
pub const SAM: i64 = 6;

/// Number of a switch ("S11", "SD1", "SF2"), lamp ("L11"), coil ("C01", "FLRM") or GI string ("G01") on the board.
pub fn decode_number(machine: i64, name: &str) -> i64 {
    let s: Vec<u8> = name.trim().bytes().map(|b| b.to_ascii_uppercase()).collect();
    let digit = |i: usize| s.get(i).map_or(0, |b| i64::from(*b) - 48);
    let plain = || name.trim().parse().unwrap_or(0);
    let x = match s.len() {
        3 => digit(1) * 10 + digit(2),
        4 => digit(2) * 10 + digit(3),
        _ => return plain(),
    };
    match (machine, s[0], s[1]) {
        (WPC_ALPHA..=WPC95, b'F', side) => {
            let base = match (side, s[2]) {
                (b'L', b'R') => 32,
                (b'L', _) => 34,
                (_, b'R') => 36,
                _ => 38,
            };
            base + (s.get(3) != Some(&b'M')) as i64
        }
        (WPC_ALPHA..=WPC95, b'L', _) => 80 + 8 * (x / 10 - 1) + (x % 10 - 1),
        (WPC_ALPHA..=WPC95, b'C', _) => match x {
            ..=28 => x + 39,
            29..=36 => x + 3,
            37..=44 if machine == WPC95 => x + 31,
            37..=44 => x + 107,
            _ => x + 108,
        },
        (WPC_ALPHA..=WPC95, b'G', _) => x + 71,
        (WPC_ALPHA..=WPC95, b'S', b'D') => 8 + digit(2) - 1,
        (WPC_ALPHA..=WPC95, b'S', b'F') => digit(2) - 1,
        (WPC_ALPHA..=WPC95, b'S', _) => 32 + 16 * (x / 10 - 1) + (x % 10 - 1),
        (WHITESTAR | SAM, b'L', _) => 80 + 16 * (7 - (x - 1) % 8) + (x - 1) / 8,
        (WHITESTAR | SAM, b'C', _) => x + 31,
        (WHITESTAR | SAM, b'S', b'D') => if s.len() == 3 { digit(2) + 7 } else { x + 7 },
        (SAM, b'S', _) if (x - 1) % 16 >= 8 => 32 + x - 1,
        (SAM, b'S', _) => 32 + 8 * ((x - 1) / 8) + 7 - (x - 1) % 8,
        (WHITESTAR, b'S', _) => 32 + 16 * ((x - 1) / 8) + 7 - (x - 1) % 8,
        _ => plain(),
    }
}

fn machine(t: &Bound<'_, PyAny>) -> PyResult<i64> {
    if let Ok(n) = t.extract::<i64>() { return Ok(n); }
    Ok(match t.extract::<String>()?.as_str() {
        "wpc" => WPC, "wpcAlphanumeric" => WPC_ALPHA, "wpc95" => WPC95, "sternWhitestar" => 5, "sternSAM" => 6, "pdb" => 7, "custom" => 1,
        o => return Err(PyValueError::new_err(format!("Unknown machine type: {o}"))),
    })
}

fn state<'py>(d: &Bound<'py, PyDict>, set: &[(&str, i64)]) -> PyResult<Bound<'py, PyDict>> {
    let r = d.copy()?;
    for (k, v) in [("state", 1), ("timeslots", 0), ("waitForFirstTimeSlot", 0), ("outputDriveTime", 0), ("patterOnTime", 0), ("patterOffTime", 0), ("patterEnable", 0), ("futureEnable", 0)] { r.set_item(k, v)?; }
    for (k, v) in set { r.set_item(*k, *v)?; }
    Ok(r)
}

#[pymodule]
pub mod pinproc {
    use super::*;
    #[pymodule_export]
    use super::DMDBuffer;

    #[pyfunction] fn decode(machine_type: &Bound<'_, PyAny>, number: &str) -> PyResult<i64> { Ok(decode_number(machine(machine_type)?, number)) }
    #[pyfunction] fn normalize_machine_type(machine_type: &Bound<'_, PyAny>) -> PyResult<i64> { machine(machine_type) }
    #[pyfunction] fn driver_state_disable<'py>(s: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyDict>> { state(s, &[("state", 0)]) }
    #[pyfunction] fn driver_state_pulse<'py>(s: &Bound<'py, PyDict>, milliseconds: i64) -> PyResult<Bound<'py, PyDict>> { state(s, &[("outputDriveTime", milliseconds)]) }
    #[pyfunction] fn driver_state_schedule<'py>(s: &Bound<'py, PyDict>, schedule: i64, seconds: i64, now: bool) -> PyResult<Bound<'py, PyDict>> {
        state(s, &[("timeslots", schedule), ("waitForFirstTimeSlot", !now as i64), ("outputDriveTime", seconds)])
    }
    #[pyfunction] fn driver_state_patter<'py>(s: &Bound<'py, PyDict>, on: i64, off: i64, original_on: i64, now: bool) -> PyResult<Bound<'py, PyDict>> {
        state(s, &[("patterOnTime", on), ("patterOffTime", off), ("patterEnable", 1), ("outputDriveTime", original_on), ("waitForFirstTimeSlot", !now as i64)])
    }
    fn aux<'py>(py: Python<'py>, active: bool, command: i64, set: &[(&str, i64)]) -> PyResult<Bound<'py, PyDict>> {
        let d = PyDict::new(py);
        for k in ["delayTime", "jumpAddr", "data", "extraData", "enables", "muxEnables"] { d.set_item(k, 0)?; }
        d.set_item("active", active)?;
        d.set_item("command", command)?;
        for (k, v) in set { d.set_item(*k, *v)?; }
        Ok(d)
    }
    // Commands of the auxiliary bus, where the displays with segments are: 0 = output, 1 = delay, 2 = jump
    #[pyfunction] fn aux_command_output_custom<'py>(py: Python<'py>, data: i64, extra_data: i64, enables: i64, mux_enables: i64, delay_time: f64) -> PyResult<Bound<'py, PyDict>> {
        aux(py, true, 0, &[("data", data & 255), ("extraData", extra_data & 255), ("enables", enables), ("muxEnables", mux_enables), ("delayTime", delay_time as i64)])
    }
    #[pyfunction] fn aux_command_output_primary<'py>(py: Python<'py>, data: i64, extra_data: i64, delay_time: f64) -> PyResult<Bound<'py, PyDict>> { aux_command_output_custom(py, data, extra_data, 8, 0, delay_time) }
    #[pyfunction] fn aux_command_output_secondary<'py>(py: Python<'py>, data: i64, extra_data: i64, delay_time: f64) -> PyResult<Bound<'py, PyDict>> { aux_command_output_custom(py, data, extra_data, 11, 0, delay_time) }
    #[pyfunction] fn aux_command_delay(py: Python<'_>, delay_time: f64) -> PyResult<Bound<'_, PyDict>> { aux(py, true, 1, &[("delayTime", delay_time as i64)]) }
    #[pyfunction] fn aux_command_jump(py: Python<'_>, address: i64) -> PyResult<Bound<'_, PyDict>> { aux(py, true, 2, &[("jumpAddr", address)]) }
    #[pyfunction] fn aux_command_disable(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> { aux(py, false, 0, &[]) }
    #[pyfunction] fn driver_state_future_pulse<'py>(s: &Bound<'py, PyDict>, milliseconds: i64, future_time: i64) -> PyResult<Bound<'py, PyDict>> { state(s, &[("outputDriveTime", milliseconds), ("timeslots", future_time), ("futureEnable", 1)]) }
    #[pyfunction] fn driver_state_pulsed_patter<'py>(s: &Bound<'py, PyDict>, on: i64, off: i64, pulse_time: i64, now: bool) -> PyResult<Bound<'py, PyDict>> {
        state(s, &[("state", 0), ("patterOnTime", on), ("patterOffTime", off), ("patterEnable", 1), ("outputDriveTime", pulse_time), ("waitForFirstTimeSlot", !now as i64)])
    }

    #[pymodule_init]
    fn init(m: &Bound<'_, PyModule>) -> PyResult<()> {
        for (k, v) in [("EventTypeSwitchClosedDebounced", 1), ("EventTypeSwitchOpenDebounced", 2), ("EventTypeSwitchClosedNondebounced", 3), ("EventTypeSwitchOpenNondebounced", 4),
            ("EventTypeDMDFrameDisplayed", 5), ("EventTypeBurstSwitchOpen", 6), ("EventTypeBurstSwitchClosed", 7), ("EventTypeAccelerometerX", 8), ("EventTypeAccelerometerY", 9), ("EventTypeAccelerometerZ", 10), ("EventTypeAccelerometerIRQ", 11),
            ("MachineTypeInvalid", 0), ("MachineTypeCustom", 1), ("MachineTypeWPCAlphanumeric", 2), ("MachineTypeWPC", 3), ("MachineTypeWPC95", 4),
            ("MachineTypeSternWhitestar", 5), ("MachineTypeSternSAM", 6), ("MachineTypePDB", 7), ("SwitchCount", 255), ("SwitchNeverDebounceFirst", 192), ("SwitchNeverDebounceLast", 255), ("DriverCount", 256)] { m.add(k, v)?; }
        m.add("PinPROC", m.py().None())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn wpc_numbers() {
        for (n, v) in [("S11", 32), ("S18", 39), ("S88", 151), ("SD1", 8), ("SF2", 1), ("L11", 80), ("L88", 143), ("C01", 40), ("C28", 67), ("C37", 68), ("G01", 72), ("FLRM", 32), ("FLRH", 33), ("FLLH", 35), ("FURH", 37), ("FULM", 38)] {
            assert_eq!(decode_number(WPC95, n), v, "{n}");
        }
        for (m, n, v) in [(SAM, "S01", 39), (SAM, "S09", 40), (SAM, "SD12", 19), (SAM, "L01", 192), (WHITESTAR, "S09", 55), (SAM, "C05", 36), (1, "L05", 0), (7, "12", 12)] {
            assert_eq!(decode_number(m, n), v, "{m} {n}");
        }
    }
}
