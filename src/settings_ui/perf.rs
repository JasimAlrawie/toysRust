//! What ToysRust itself costs. It is sampled once a second, and only while this page is painted.
use super::*;
use std::collections::VecDeque;
use windows::Win32::System::{ProcessStatus::*, Threading::*};

const EVERY_MS: f64 = 1000.;
/// Samples kept: one minute.
const KEPT: usize = 60;

#[derive(Clone, Copy, Default)]
pub struct Usage {
    /// Processor time used since the start, in units of 100 ns.
    pub cpu: u64,
    /// Seconds since the process started.
    pub age: u64,
    pub private: usize,
    pub working: usize,
    pub handles: u32,
}

pub fn usage(pid: u32) -> Option<Usage> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut created, mut exited, mut kernel, mut user) = Default::default();
        let mut memory = PROCESS_MEMORY_COUNTERS_EX::default();
        let mut handles = 0;
        let ok = GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user).is_ok()
            && GetProcessMemoryInfo(process, &mut memory as *mut _ as *mut _, size_of_val(&memory) as u32).is_ok()
            && GetProcessHandleCount(process, &mut handles).is_ok();
        let _ = CloseHandle(process);
        let ticks = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
        // File times count from 1601.
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() + 11_644_473_600;
        ok.then(|| Usage {
            cpu: ticks(kernel) + ticks(user),
            age: now.saturating_sub(ticks(created) / 10_000_000),
            private: memory.PrivateUsage,
            working: memory.WorkingSetSize,
            handles,
        })
    }
}

/// Share of the whole machine used between two samples.
pub fn percent(cpu_before: u64, cpu_after: u64, ms: f64, processors: usize) -> f32 {
    (cpu_after.saturating_sub(cpu_before) as f64 / 10_000. / ms.max(1.) / processors.max(1) as f64 * 100.) as f32
}

fn megabytes(bytes: usize) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.)
}

#[derive(Default)]
pub struct Monitor {
    pub now: Option<Usage>,
    pub window: Option<Usage>,
    /// Processor share and private memory in MB of the resident process.
    history: VecDeque<(f32, f32)>,
    cpu: f32,
    at: f64,
}

impl Monitor {
    pub fn record(&mut self, at: f64, resident: Option<Usage>) {
        let Some(u) = resident else { return *self = Self { at, ..Default::default() } };
        // After a pause, such as another page, the old samples no longer join with the new ones.
        if at - self.at > 3. * EVERY_MS {
            (self.now, self.history) = (None, VecDeque::new());
        }
        if let Some(last) = self.now {
            self.cpu = percent(last.cpu, u.cpu, at - self.at, std::thread::available_parallelism().map_or(1, |n| n.get()));
            self.history.push_back((self.cpu, u.private as f32 / 1_048_576.));
            if self.history.len() > KEPT {
                self.history.pop_front();
            }
        }
        (self.now, self.at) = (Some(u), at);
    }

    fn sample(&mut self, ui: &mut Ui, host: HWND) {
        if self.at == 0. || ui.now >= self.at + EVERY_MS {
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(host, Some(&mut pid)) };
            self.record(ui.now, (pid != 0).then(|| usage(pid)).flatten());
            self.window = usage(std::process::id());
        }
        ui.wake_at(self.at + EVERY_MS);
    }

    /// Returns where the page ends.
    pub fn page(&mut self, ui: &mut Ui, host: HWND, x: f32, mut y: f32, w: f32) -> f32 {
        self.sample(ui, host);
        let Some(u) = self.now else {
            return y + ui.info(x, y, w, Tone::Info, tr("The resident part of ToysRust is not running.", "La parte residente de ToysRust no se está ejecutando."));
        };
        let age = format!("{}:{:02}:{:02}", u.age / 3600, u.age / 60 % 60, u.age % 60);
        let tiles = [
            (tr("Processor", "Procesador"), format!("{:.1} %", self.cpu)),
            (tr("Private memory", "Memoria privada"), megabytes(u.private)),
            (tr("Working set", "Espacio de trabajo"), megabytes(u.working)),
            (tr("Handles", "Identificadores"), u.handles.to_string()),
            (tr("Running for", "En marcha"), age),
        ];
        let across = ((w / 136.) as usize).clamp(2, tiles.len());
        let tw = (w - 4. * (across - 1) as f32) / across as f32;
        for (i, (label, value)) in tiles.iter().enumerate() {
            let r = rect(x + (i % across) as f32 * (tw + 4.), y + (i / across) as f32 * 72., tw, 68.);
            ui.card(r);
            ui.say(label, CAPTION, r.x + 14., r.y + 20., tw - 20., ui.th.ink2);
            ui.say(value, TITLE, r.x + 14., r.y + 46., tw - 20., ui.th.ink);
        }
        y += tiles.len().div_ceil(across) as f32 * 72. + 8.;
        let cpu: Vec<f32> = self.history.iter().map(|s| s.0).collect();
        let memory: Vec<f32> = self.history.iter().map(|s| s.1).collect();
        // Rounded up, so the scale does not move with every sample.
        let top = |v: &[f32], step: f32| (v.iter().fold(0f32, |a, b| a.max(*b)) * 1.2 / step).ceil().max(1.) * step;
        let (cpu_top, memory_top) = (top(&cpu, 1.), top(&memory, 10.));
        chart(ui, rect(x, y, w, 140.), tr("Processor, last minute", "Procesador, último minuto"), &format!("{cpu_top} %"), &cpu, cpu_top, ui.th.accent);
        y += 144.;
        chart(ui, rect(x, y, w, 140.), tr("Private memory, last minute", "Memoria privada, último minuto"), &format!("{memory_top} MB"), &memory, memory_top, Argb::rgb(0x9D8CFF));
        y += 152.;
        if let Some(own) = self.window {
            let text = format!("{} {}. {}", tr("This window adds", "Esta ventana añade"), megabytes(own.private), tr("All of it is released when you close it.", "Todo se libera al cerrarla."));
            y += ui.paragraph(&text, CAPTION, x, y, w, ui.th.ink2);
        }
        y
    }
}

fn chart(ui: &mut Ui, r: Rect, title: &str, scale: &str, values: &[f32], top: f32, color: Argb) {
    ui.card(r);
    ui.say(title, CAPTION, r.x + 14., r.y + 18., r.w - 90., ui.th.ink2);
    let sw = ui.measure(scale, CAPTION);
    ui.say(scale, CAPTION, r.right() - 14. - sw, r.y + 18., sw + 1., ui.th.ink3);
    let plot = rect(r.x + 14., r.y + 32., r.w - 28., r.h - 44.);
    for i in 0..=4 {
        ui.fill(rect(plot.x, plot.y + plot.h * i as f32 / 4., plot.w, 1.), 0., ui.th.line);
    }
    // The newest sample is at the right edge.
    let step = plot.w / (KEPT - 1) as f32;
    let at = |i: usize| (plot.right() - (values.len() - 1 - i) as f32 * step, plot.bottom() - (values[i] / top).clamp(0., 1.) * plot.h);
    for i in 1..values.len() {
        let (a, b) = (at(i - 1), at(i));
        let n = (step / 2.).ceil();
        for k in 0..n as usize {
            let t = (k as f32 + 0.5) / n;
            let y = a.1 + (b.1 - a.1) * t;
            ui.fill(rect(a.0 + k as f32 * step / n, y, step / n, plot.bottom() - y), 0., color.alpha(0.14));
        }
        ui.line(a, b, color, 1.5);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processor_share_and_history() {
        // Half a second of one processor out of four, in a second.
        assert_eq!(percent(0, 5_000_000, 1000., 4), 12.5);
        let mut m = Monitor::default();
        for i in 0..100 {
            m.record(1000. * i as f64, Some(Usage { cpu: i * 1000, private: 1_048_576, ..Default::default() }));
        }
        assert_eq!((m.history.len(), m.history[0].1), (KEPT, 1.));
        m.record(200_000., Some(Usage::default()));
        assert!(m.history.is_empty(), "a long pause starts again");
        assert!(usage(std::process::id()).is_some_and(|u| u.private > 0 && u.working > 0 && u.handles > 0));
    }
}
