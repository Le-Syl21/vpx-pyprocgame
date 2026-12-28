//! The motors of a table (`cvpmMech` in the scripts): PinMAME moves them itself and tells where they are, so a table made
//! for PinMAME expects the same from us. The rules are those of `mech.c` of PinMAME.
use crate::host::Host;
use std::sync::atomic::Ordering;

const STEP: i32 = 60;
const MECHS: usize = 5;

#[derive(Clone, Copy, Default)]
struct Sw {
    number: i32,
    from: i32,
    to: i32,
    pulse: i32,
}

#[derive(Default)]
struct Mech {
    sol: [i32; 2],
    inverted: i32,
    length: i32,
    steps: i32,
    kind: i32,
    acc: i32,
    ret: i32,
    switches: Vec<Sw>,
    speed: i32,
    angle: i32,
    last: i32,
    position: Option<i32>,
}

/// The motors, and the description of the next one, that the script gives number by number.
#[derive(Default)]
pub struct Mechs {
    mechs: [Option<Mech>; MECHS],
    next: std::collections::HashMap<i32, i32>,
    ticks: u64,
}

impl Mechs {
    /// `Controller.Mech(what) = value`
    pub fn set(&mut self, what: i32, value: i32) {
        if what != 0 {
            self.next.insert(what, value);
            return;
        }
        let given = std::mem::take(&mut self.next);
        let get = |k: i32| given.get(&k).copied().unwrap_or(0);
        let Some(slot) = usize::try_from(value - 1).ok().and_then(|n| self.mechs.get_mut(n)) else { return };
        let (sol1, sol2) = (get(1), get(2));
        let switches = (1..20).map(|i| Sw { number: get(i * 10), from: get(i * 10 + 1), to: get(i * 10 + 2), pulse: get(i * 10 + 3) }).take_while(|s| s.number > 0).map(|s| {
            // An older way to say it
            if s.from < 0 { Sw { pulse: -s.from, from: 0, to: s.to - 1, ..s } } else { s }
        });
        let angle = slot.as_ref().map_or_else(|| (get(8)).max(0), |m| m.angle);
        *slot = Some(Mech { sol: [sol1.abs(), sol2.abs()], inverted: (sol1 < 0) as i32 | ((sol2 < 0) as i32) << 1, length: get(3).max(1), steps: get(4), kind: get(5) & 0x1ff, acc: get(6).max(1), ret: get(7).max(1), switches: switches.collect(), angle, ..Mech::default() });
    }
    /// `Controller.GetMech(n)`: the position, or the speed when the number is negative.
    pub fn get(&self, n: i32) -> i32 {
        let Some(Some(m)) = usize::try_from(n.abs() - 1).ok().and_then(|n| self.mechs.get(n)) else { return 0 };
        if n < 0 { m.speed / m.ret } else { m.position.unwrap_or(-1) }
    }
    pub fn any(&self) -> bool {
        self.mechs.iter().any(Option::is_some)
    }
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Moves everything up to this time.
    pub fn run(&mut self, time: f64, host: &Host) {
        let now = (time * 480.0) as u64;
        if self.mechs.iter().all(Option::is_none) || now > self.ticks + 480 {
            self.ticks = now; // Nothing to move, or a long stop
        }
        while self.ticks < now {
            self.ticks += 1;
            for m in self.mechs.iter_mut().flatten() {
                if m.kind & 0x80 != 0 || self.ticks.is_multiple_of(8) {
                    m.turn(host);
                }
            }
        }
    }
}

impl Mech {
    fn turn(&mut self, host: &Host) {
        let on = |n: i32| usize::try_from(n).ok().and_then(|n| host.coils.get(n)).is_some_and(|c| c.load(Ordering::Relaxed) != 0) as i32;
        let direction = if self.kind & 0x70 == 0x60 {
            // Four coils in turn
            let sol = (0..4).fold(0, |s, i| s << 1 | (on(self.sol[0] + i) ^ self.inverted & 1));
            let mut d = 0;
            if sol != 0 {
                if self.last == sol >> 1 | (sol & 1) << 3 {
                    d = 1;
                } else if self.last == sol << 1 & 15 | (sol & 8) >> 3 {
                    d = -1;
                }
                self.last = sol;
            }
            d
        } else {
            let sol = (on(self.sol[0]) + if self.sol[1] != 0 { 2 * on(self.sol[1]) } else { 0 }) ^ self.inverted;
            let d = if self.kind & 0x40 != 0 {
                (sol != self.last) as i32
            } else if self.kind & 0x20 != 0 {
                (sol == 1) as i32 - (sol == 2) as i32
            } else {
                (sol == 1) as i32 - (sol == 3) as i32
            };
            self.last = sol;
            d
        };
        let top = self.acc * self.ret;
        self.speed = match direction {
            0 => self.speed - self.speed.signum(),
            d if d < 0 => (self.speed - (self.speed > 0) as i32 - self.ret).max(-top),
            _ => (self.speed + (self.speed < 0) as i32 + self.ret).min(top),
        };
        if self.speed == 0 && self.position.is_some() {
            return;
        }
        let end = self.length * STEP;
        let mut angle = self.angle + self.speed * STEP / self.acc / self.ret;
        if self.kind & 2 != 0 {
            angle = if angle >= end { (self.length - 1) * STEP } else { angle.max(0) };
        } else {
            let turn = if self.kind & 4 != 0 { 2 * end } else { end };
            angle = if angle >= turn { angle - turn } else if angle < 0 { angle + turn } else { angle };
        }
        self.angle = angle;
        let at = if self.kind & 1 != 0 {
            (f64::from(end) * (1.0 - (f64::from(angle) * std::f64::consts::PI / f64::from(end)).cos()) / 2.0) as i32
        } else if angle >= end {
            2 * end - angle
        } else {
            angle
        };
        let position = at * self.steps / self.length / STEP;
        self.position = Some(position);
        let mut at = if self.kind & 0x100 != 0 { at / STEP } else { position };
        let mut closed: Vec<(i32, bool)> = vec![];
        for s in &self.switches {
            if s.pulse > 0 {
                at %= s.pulse;
            }
            let on = (s.from..=s.to).contains(&at);
            match closed.iter_mut().find(|c| c.0 == s.number) {
                Some(c) => c.1 |= on,
                None => closed.push((s.number, on)),
            }
        }
        for (n, on) in closed {
            host.set_switch(n as usize, on);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::host::HOST;

    /// A motor that goes to one end and stops there, like the train of Cactus Canyon.
    #[test]
    fn goes_and_stops() {
        let _one = crate::host::one_at_a_time();
        let mut m = Mechs::default();
        for (k, v) in [(1, 20), (2, 21), (3, 60), (4, 100), (5, 0x22), (10, 70), (11, 0), (12, 0), (13, 0), (20, 71), (21, 90), (22, 100), (23, 0), (0, 1)] {
            m.set(k, v);
        }
        HOST.reset();
        m.run(0.1, &HOST);
        assert_eq!((m.get(1), HOST.switch(70), HOST.switch(71)), (0, true, false));
        HOST.coils[20].store(1, Ordering::Relaxed);
        m.run(0.6, &HOST);
        assert!((40..=60).contains(&m.get(1)) && m.get(-1) == 1 && !HOST.switch(70), "{}", m.get(1));
        m.run(1.5, &HOST);
        assert!(m.get(1) >= 98 && HOST.switch(71));
        HOST.coils[20].store(0, Ordering::Relaxed);
        HOST.coils[21].store(1, Ordering::Relaxed);
        m.run(2.4, &HOST);
        m.run(3.3, &HOST);
        assert!(m.get(1) == 0 && HOST.switch(70) && !HOST.switch(71));
        HOST.coils[21].store(0, Ordering::Relaxed);
        HOST.clear_switches();
    }
}
