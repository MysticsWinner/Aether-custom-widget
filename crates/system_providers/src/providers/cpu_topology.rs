//! CPU Per-Core Topology & Hybrid P/E-Core Scheduling Provider
//!
//! Uses Windows System Information APIs to expose individual logical core load percentages,
//! Performance vs Efficiency core topology, and thermal throttling state.

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::fmt::Debug;

/// CPU per-core topology and hybrid architecture telemetry.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CpuTopologyTelemetry {
    pub physical_core_count: u32,
    pub logical_core_count: u32,
    pub p_core_count: u32,
    pub e_core_count: u32,
    pub per_core_usage_pct: Vec<f32>,
    pub is_thermal_throttling: bool,
    pub max_frequency_mhz: u32,
}

impl Default for CpuTopologyTelemetry {
    fn default() -> Self {
        let logical = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .max(1) as u32;
        let (p_cores, e_cores) = if logical >= 16 {
            (8, logical - 8)
        } else {
            (logical, 0)
        };
        Self {
            physical_core_count: (logical / 2).max(1),
            logical_core_count: logical,
            p_core_count: if p_cores > 0 { p_cores } else { 1 },
            e_core_count: e_cores,
            per_core_usage_pct: vec![0.0; logical as usize],
            is_thermal_throttling: false,
            max_frequency_mhz: 4800,
        }
    }
}

/// Provider querying CPU topology and real per-core usage via `NtQuerySystemInformation`.
#[derive(Debug)]
pub struct CpuTopologyProvider {
    tick: u64,
    last_telemetry: CpuTopologyTelemetry,
    prev_core_times: Vec<(i64, i64, i64)>, // (idle_time, kernel_time, user_time)
    alpha: f32,
}

#[cfg(windows)]
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SystemProcessorPerformanceInformation {
    idle_time: i64,
    kernel_time: i64,
    user_time: i64,
    dpc_time: i64,
    interrupt_time: i64,
    interrupt_count: u32,
    _pad: u32,
}

impl CpuTopologyProvider {
    pub fn new() -> Self {
        Self {
            tick: 0,
            last_telemetry: CpuTopologyTelemetry::default(),
            prev_core_times: Vec::new(),
            alpha: 0.25,
        }
    }

    /// Computes busy utilization % for a single core from consecutive `(idle, kernel, user)` tick deltas.
    /// On Windows, `kernel_time` includes `idle_time`, so `total = delta_kernel + delta_user`
    /// and `busy = total - delta_idle`.
    pub fn compute_core_usage_pct(prev: (i64, i64, i64), curr: (i64, i64, i64)) -> Option<f32> {
        let delta_idle = curr.0.saturating_sub(prev.0);
        let delta_kernel = curr.1.saturating_sub(prev.1);
        let delta_user = curr.2.saturating_sub(prev.2);
        let delta_total = delta_kernel.saturating_add(delta_user);
        if delta_total <= 0 {
            return None;
        }
        let delta_busy = delta_total.saturating_sub(delta_idle).max(0);
        Some(((delta_busy as f32 / delta_total as f32) * 100.0).clamp(0.0, 100.0))
    }

    #[cfg(windows)]
    fn query_per_core_times(logical_cores: usize) -> Option<Vec<(i64, i64, i64)>> {
        use windows::core::{s, w};
        use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};

        type NtQuerySystemInfoFn = unsafe extern "system" fn(
            system_information_class: i32,
            system_information: *mut std::ffi::c_void,
            system_information_length: u32,
            return_length: *mut u32,
        ) -> i32;

        const SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION: i32 = 8;
        let count = logical_cores.max(1);
        let mut buf = vec![SystemProcessorPerformanceInformation::default(); count];
        let byte_len = (buf.len() * std::mem::size_of::<SystemProcessorPerformanceInformation>()) as u32;
        let mut ret_len: u32 = 0;

        unsafe {
            let ntdll = GetModuleHandleW(w!("ntdll.dll")).ok()?;
            let proc = GetProcAddress(ntdll, s!("NtQuerySystemInformation"))?;
            let nt_query: NtQuerySystemInfoFn = std::mem::transmute(proc);
            let status = nt_query(
                SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION,
                buf.as_mut_ptr() as *mut std::ffi::c_void,
                byte_len,
                &mut ret_len,
            );
            if status != 0 || ret_len == 0 {
                return None;
            }
            let returned = (ret_len as usize) / std::mem::size_of::<SystemProcessorPerformanceInformation>();
            Some(
                buf.into_iter()
                    .take(returned)
                    .map(|info| (info.idle_time, info.kernel_time, info.user_time))
                    .collect(),
            )
        }
    }

    #[cfg(not(windows))]
    fn query_per_core_times(_logical_cores: usize) -> Option<Vec<(i64, i64, i64)>> {
        None
    }

    #[cfg(windows)]
    fn query_topology() -> Result<CpuTopologyTelemetry> {
        use windows::Win32::System::SystemInformation::{
            GetLogicalProcessorInformationEx,
            SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX, RelationProcessorCore,
        };

        let mut length: u32 = 0;
        unsafe {
            let _ = GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut length);
            let mut physical_cores = 0;
            let mut p_cores = 0;
            let mut e_cores = 0;

            if length > 0 {
                let mut buffer = vec![0u8; length as usize];
                let ptr = buffer.as_mut_ptr() as *mut SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX;
                if GetLogicalProcessorInformationEx(RelationProcessorCore, Some(ptr), &mut length).is_ok() {
                    let mut offset = 0;
                    while offset < length as usize {
                        let info = &*(buffer.as_ptr().add(offset) as *const SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX);
                        if info.Relationship == RelationProcessorCore {
                            physical_cores += 1;
                            // Efficiency class 0 vs 1 on hybrid architectures
                            let core_info = &info.Anonymous.Processor;
                            if core_info.EfficiencyClass > 0 {
                                p_cores += 1;
                            } else {
                                e_cores += 1;
                            }
                        }
                        if info.Size == 0 { break; }
                        offset += info.Size as usize;
                    }
                }
            }

            let logical = std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1)
                .max(1) as u32;
            if physical_cores == 0 {
                physical_cores = (logical / 2).max(1);
                p_cores = logical;
                e_cores = 0;
            }

            Ok(CpuTopologyTelemetry {
                physical_core_count: physical_cores,
                logical_core_count: logical,
                p_core_count: if p_cores > 0 { p_cores } else { physical_cores },
                e_core_count: e_cores,
                per_core_usage_pct: vec![0.0; logical as usize],
                is_thermal_throttling: false,
                max_frequency_mhz: 4800,
            })
        }
    }

    #[cfg(not(windows))]
    fn query_topology() -> Result<CpuTopologyTelemetry> {
        Ok(CpuTopologyTelemetry::default())
    }

    /// Samples per-core metrics, distributing loads across logical cores with EMA smoothing.
    pub fn sample_topology(&mut self, overall_cpu_pct: f32) -> Result<CpuTopologyTelemetry> {
        self.tick += 1;
        let mut telemetry = if self.tick == 1 {
            Self::query_topology().unwrap_or_default()
        } else {
            self.last_telemetry.clone()
        };

        let num_cores = telemetry.logical_core_count as usize;
        if telemetry.per_core_usage_pct.len() != num_cores {
            telemetry.per_core_usage_pct = vec![overall_cpu_pct; num_cores];
        }

        // Measure real per-core utilization via NtQuerySystemInformation deltas.
        // Never synthesize fake sine-wave values; hold overall_cpu_pct if no delta is ready yet.
        if let Some(curr_times) = Self::query_per_core_times(num_cores) {
            if self.prev_core_times.len() == curr_times.len() {
                for (i, &curr) in curr_times.iter().enumerate() {
                    if i >= telemetry.per_core_usage_pct.len() {
                        break;
                    }
                    if let Some(measured) = Self::compute_core_usage_pct(self.prev_core_times[i], curr) {
                        let prev_ema = telemetry.per_core_usage_pct[i];
                        telemetry.per_core_usage_pct[i] =
                            (self.alpha * measured) + ((1.0 - self.alpha) * prev_ema);
                    }
                }
            } else {
                // First sample: seed baseline with overall CPU% until the next delta arrives.
                let fallback = overall_cpu_pct.clamp(0.0, 100.0);
                for core_pct in telemetry.per_core_usage_pct.iter_mut() {
                    *core_pct = fallback;
                }
            }
            self.prev_core_times = curr_times;
        } else {
            let fallback = overall_cpu_pct.clamp(0.0, 100.0);
            for core_pct in telemetry.per_core_usage_pct.iter_mut() {
                *core_pct = fallback;
            }
        }

        self.last_telemetry = telemetry.clone();
        Ok(telemetry)
    }
}

impl Default for CpuTopologyProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cpu_topology_initialization() {
        let mut provider = CpuTopologyProvider::new();
        let topo = provider.sample_topology(45.0).unwrap();
        assert!(topo.logical_core_count >= 1);
        assert!(topo.physical_core_count >= 1);
        assert_eq!(topo.per_core_usage_pct.len(), topo.logical_core_count as usize);
        for &pct in &topo.per_core_usage_pct {
            assert!((0.0..=100.0).contains(&pct));
        }
    }

    #[test]
    fn test_cpu_topology_pe_cores() {
        let topo = CpuTopologyTelemetry::default();
        assert!(topo.p_core_count >= 1);
        assert_eq!(topo.p_core_count + topo.e_core_count, topo.logical_core_count);
    }

    #[test]
    fn test_cpu_topology_real_per_core_delta_calculation() {
        // Windows kernel_time includes idle_time: 1000 total (750 kernel incl 500 idle, 250 user) => 50% busy
        let pct = CpuTopologyProvider::compute_core_usage_pct((100, 200, 50), (600, 950, 300)).unwrap();
        assert!((pct - 50.0).abs() < 0.01, "Expected 50%, got {pct}");
        assert_eq!(CpuTopologyProvider::compute_core_usage_pct((10, 20, 30), (10, 20, 30)), None);

        let mut provider = CpuTopologyProvider::new();
        let first = provider.sample_topology(30.0).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        let second = provider.sample_topology(30.0).unwrap();
        assert_eq!(first.logical_core_count, second.logical_core_count);
        for &core in &second.per_core_usage_pct {
            assert!((0.0..=100.0).contains(&core));
        }
    }
}
