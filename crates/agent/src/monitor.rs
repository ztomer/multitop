//! The sampling loop's state: what one tick needs to remember from the last.

use crate::consts::AGENT_VERSION;
use crate::conv::unsigned;
use crate::hwmon::Temps;
use crate::proc::{self, CpuStat, NetTotals, ProcSampler};
use crate::render::{Chrome, Snapshot};
use crate::sys_temps::CpuTemps;

pub struct Monitor {
    prev_cpu: CpuStat,
    /// This tick's CPU times, swapped with `prev_cpu` at the end of the tick
    /// so both core lists keep their capacity.
    cpu: CpuStat,
    sensors: CpuTemps,
    /// This tick's temperatures, a map kept between ticks.
    temps: Temps,
    prev_net: NetTotals,
    sampler: ProcSampler,
    /// The frame, kept and refilled every tick rather than built afresh.
    ///
    /// Its lists -- cores, rows, every process name the filter searches -- are
    /// buffers whose capacity stays between ticks, so a warm tick allocates
    /// nothing in proportion to the process table, and they grow only when
    /// the host runs more than they have held before. A fresh frame per tick
    /// rebuilt the name list at the size of the table every two seconds, and
    /// the static agent's allocator kept the churn.
    snap: Snapshot,
}

impl Monitor {
    /// Read the baselines every rate calculation is a delta against, so the
    /// first `tick` produces real numbers rather than a frame of zeroes.
    #[must_use]
    pub fn new(host: String) -> Self {
        let mut sampler = ProcSampler::new();
        sampler.prime();
        Self {
            prev_cpu: proc::get_cpu_stat(),
            cpu: CpuStat::default(),
            sensors: CpuTemps::find(),
            temps: Temps::default(),
            prev_net: proc::get_net(),
            sampler,
            snap: Snapshot {
                host,
                agent_version: AGENT_VERSION.to_string(),
                ..Snapshot::default()
            },
        }
    }

    #[must_use]
    pub fn host(&self) -> &str {
        &self.snap.host
    }

    /// Sample everything once and return the frame to draw.
    pub fn tick(
        &mut self,
        interval: f64,
        cols: usize,
        lines: usize,
        sort_by: crate::SortBy,
    ) -> &Snapshot {
        proc::get_cpu_stat_into(&mut self.cpu);
        let net = proc::get_net();

        self.sensors.read(&mut self.temps);
        let (cpu, temps) = (&self.cpu, &self.temps);
        let prev_cpu = &self.prev_cpu;
        let snap = &mut self.snap;
        snap.cores.clear();
        snap.cores.extend(cpu.cores.iter().map(|(idx, curr)| {
            // A core with no earlier sample keeps its place, not measured.
            let cp = prev_cpu.core(*idx).and_then(|prev| curr.pct_since(&prev));
            (*idx, cp, temps.core(*idx))
        }));
        snap.cpu_temp = temps.package;

        let rate = |curr: u64, prev: u64| {
            if interval > 0.0 {
                unsigned(curr.saturating_sub(prev)) / interval
            } else {
                0.0
            }
        };
        snap.cpu_pct = cpu.aggregate.pct_since(&prev_cpu.aggregate);
        snap.cpu_mhz = crate::cpufreq::get_cpu_mhz();
        snap.temp_unit = crate::render::TempUnit::default();
        snap.mem = proc::get_memory();
        snap.disk = proc::get_disk();
        snap.rx_rate = rate(net.rx, self.prev_net.rx);
        snap.tx_rate = rate(net.tx, self.prev_net.tx);

        // Everything except the process list is known now, so the panel can
        // ask for exactly as many processes as it has room to draw.
        snap.procs.clear();
        let budget = Chrome::of(snap, cols, lines).proc_budget(lines);
        self.sampler
            .top_into(interval, budget, sort_by, &mut snap.procs);
        self.sampler.fill_names(&mut snap.proc_names);

        std::mem::swap(&mut self.prev_cpu, &mut self.cpu);
        self.prev_net = net;

        #[cfg(all(target_os = "linux", target_env = "gnu"))]
        unsafe {
            libc::malloc_trim(0);
        }

        &self.snap
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::ANSI;
    use crate::proc::{Proc, Usage};
    use crate::render::{bar_len_for, render};

    fn snapshot(cores: usize, procs: usize) -> Snapshot {
        Snapshot {
            host: "h".into(),
            cores: (0..cores).map(|i| (i, Some(10.0), None)).collect(),
            mem: Usage {
                total: 1 << 31,
                used: 1 << 30,
                pct: Some(50.0),
            },
            disk: Usage {
                total: 1 << 40,
                used: 1 << 38,
                pct: Some(80.0),
            },
            rx_rate: 100_000.0,
            tx_rate: 100_000.0,
            procs: (0..u32::try_from(procs).unwrap_or(u32::MAX))
                .map(|i| Proc {
                    pid: i,
                    name: "p".into(),
                    cpu: 1.0,
                    mem: 1000,
                })
                .collect(),
            ..Default::default()
        }
    }

    /// The budget a tick uses must produce a frame the panel can hold.
    #[test]
    fn tick_budget_produces_a_frame_that_fits() {
        for cols in [40usize, 72, 100, 200] {
            for lines in [4usize, 8, 12, 24, 50] {
                for cores in [1usize, 4, 16] {
                    let chrome = Chrome::of(&snapshot(cores, 0), cols, lines);
                    let budget = chrome.proc_budget(lines);
                    let s = snapshot(cores, budget);
                    let height = Chrome::of(&s, cols, lines).height()
                        + Chrome::of(&s, cols, lines).table_height(s.procs.len());
                    // Below the irreducible chrome height nothing fits; the
                    // budget must at least not add to the overflow.
                    let limit = lines.max(chrome.height());
                    assert!(
                        height <= limit,
                        "cols={cols} lines={lines} cores={cores}: {height} > {limit}"
                    );
                    assert_eq!(
                        height,
                        render(
                            &s,
                            cols,
                            lines,
                            bar_len_for(cols),
                            &crate::palette_view::PaletteView::for_theme(&ANSI)
                        )
                        .len()
                    );
                }
            }
        }
    }
}
